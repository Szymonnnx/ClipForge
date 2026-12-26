mod audio;
mod backend;
mod display;
pub use display::ACTIVE;
mod ipc;
mod performance;
pub use performance::last_report;
pub(crate) mod sound;

use crate::{
    config::{Config, Paths},
    games, library,
};
pub use backend::{AUTOMATIC, ActiveInfo, AudioDevice, Capabilities, Source};
use backend::{CaptureMode, Session};
use iced::futures::channel::mpsc as events;
use sound::Cue;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum Detection {
    Checking,
    Ready(Capabilities),
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayState {
    Off,
    Starting(ActiveInfo),
    Running(ActiveInfo),
    Stopping,
}

impl ReplayState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "Replay waiting",
            Self::Starting(_) => "Starting replay…",
            Self::Running(_) => "Replay active",
            Self::Stopping => "Stopping replay…",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LongState {
    Off,
    Starting,
    Running,
    Stopping,
}

impl LongState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Ready",
            Self::Starting => "Starting recording…",
            Self::Running => "Recording",
            Self::Stopping => "Saving recording…",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Notice(crate::hud::Notice),
    Detection(Detection),
    State(ReplayState),
    LongState(LongState, Option<String>),
    LongSaved(Result<PathBuf, String>),
    Saving,
    Saved(Result<PathBuf, String>),
    Error(String),
    OpenWindow,
    Quit,
}

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Start,
    LongToggle,
    LegacyToggle,
    Save,
    Stop,
    Status,
    Open,
    Quit,
}

impl Action {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "start" => Some(Self::Start),
            "long-toggle" => Some(Self::LongToggle),
            "toggle" => Some(Self::LegacyToggle),
            "save" => Some(Self::Save),
            "stop" => Some(Self::Stop),
            "status" => Some(Self::Status),
            "open" => Some(Self::Open),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::LongToggle => "long-toggle",
            Self::LegacyToggle => "toggle",
            Self::Save => "save",
            Self::Stop => "stop",
            Self::Status => "status",
            Self::Open => "open",
            Self::Quit => "quit",
        }
    }
}

enum Job {
    Probe,
    Configure(Box<Config>),
    GameChanged,
    LongFinished(u64, Result<PathBuf, String>),
    Action(Action),
    External(Action, mpsc::SyncSender<Result<String, String>>, Instant),
    SaveFinished(Result<PathBuf, String>),
    Shutdown,
}

pub struct Recorder {
    jobs: mpsc::Sender<Job>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    listener: Option<JoinHandle<()>>,
    runtime: ipc::Runtime,
}

impl Recorder {
    pub fn new(
        paths: Paths,
        config: Config,
        games: games::Shared,
    ) -> Result<(Self, events::UnboundedReceiver<Event>), String> {
        let (runtime, listener) = ipc::Runtime::open(&paths.runtime)?;
        let (jobs, receiver) = mpsc::channel();
        let (events, stream) = events::unbounded();
        let shutdown = Arc::new(AtomicBool::new(false));
        let backend_socket = runtime.backend.clone();
        let worker_jobs = jobs.clone();
        let worker_shutdown = shutdown.clone();
        let worker = thread::Builder::new()
            .name("mangoclips-recorder".into())
            .spawn(move || {
                Worker {
                    paths,
                    config,
                    socket: backend_socket,
                    jobs: worker_jobs,
                    events,
                    shutdown: worker_shutdown,
                    capabilities: None,
                    session: None,
                    saving: false,
                    games,
                    game: None,
                    game_since: Instant::now(),
                    replay_blocked: false,
                    long_requested: false,
                    serial: 0,
                    replay_state: ReplayState::Off,
                    long_state: LongState::Off,
                }
                .run(receiver);
            })
            .map_err(|error| error.to_string())?;
        let listener_jobs = jobs.clone();
        let listener_shutdown = shutdown.clone();
        let listener = match thread::Builder::new()
            .name("mangoclips-control".into())
            .spawn(move || {
                ipc::listen(listener, listener_jobs, &listener_shutdown);
            }) {
            Ok(listener) => listener,
            Err(error) => {
                shutdown.store(true, Ordering::Release);
                let _ = jobs.send(Job::Shutdown);
                let _ = worker.join();
                return Err(error.to_string());
            }
        };
        let recorder = Self {
            jobs,
            shutdown,
            worker: Some(worker),
            listener: Some(listener),
            runtime,
        };
        recorder.probe()?;
        Ok((recorder, stream))
    }

    pub fn probe(&self) -> Result<(), String> {
        self.send(Job::Probe)
    }

    pub fn configure(&self, config: Config) -> Result<(), String> {
        self.send(Job::Configure(Box::new(config)))
    }

    pub fn game_changed(&self) {
        let _ = self.send(Job::GameChanged);
    }

    pub fn action(&self, action: Action) -> Result<(), String> {
        self.send(Job::Action(action))
    }

    fn send(&self, job: Job) -> Result<(), String> {
        self.jobs
            .send(job)
            .map_err(|_| "Recorder controller is unavailable.".into())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.jobs.send(Job::Shutdown);
        // Wake a listener that is waiting in accept().
        let _ = UnixStream::connect(&self.runtime.control);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

pub fn cli(paths: &Paths, action: Action) -> Result<String, String> {
    ipc::send_cli(&paths.runtime, action)
}

pub fn doctor() -> Result<Capabilities, String> {
    backend::probe(&AtomicBool::new(false))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting(Instant),
    Running,
    Finishing,
    Finished,
    Stopping(Instant),
}

struct Capture {
    replay_game: Option<String>,
    session: Session,
    mode: CaptureMode,
    phase: Phase,
    serial: u64,
    long_game: Option<games::Game>,
    performance: performance::Performance,
}

struct Worker {
    paths: Paths,
    config: Config,
    socket: PathBuf,
    jobs: mpsc::Sender<Job>,
    events: events::UnboundedSender<Event>,
    shutdown: Arc<AtomicBool>,
    capabilities: Option<Capabilities>,
    session: Option<Capture>,
    saving: bool,
    games: games::Shared,
    game: Option<games::Game>,
    game_since: Instant,
    replay_blocked: bool,
    long_requested: bool,
    serial: u64,
    replay_state: ReplayState,
    long_state: LongState,
}

fn replay_limit(elapsed: Duration, configured: u64) -> Result<Option<u64>, String> {
    let seconds = elapsed.as_secs();
    if seconds == 0 {
        return Err("Wait for the first second of gameplay before saving.".into());
    }
    Ok((seconds < configured).then_some(seconds))
}

fn target_mode(game: bool, automatic: bool, blocked: bool, long: bool) -> Option<CaptureMode> {
    if long {
        Some(CaptureMode::Long)
    } else if game && automatic && !blocked {
        Some(CaptureMode::Replay)
    } else {
        None
    }
}

impl Worker {
    fn emit(&self, event: Event) {
        let _ = self.events.unbounded_send(event);
    }

    fn cue(&self, cue: Cue) {
        if self.config.preferences.recording_sounds {
            sound::play(
                cue,
                self.config.preferences.custom_sounds[cue as usize].clone(),
            );
        }
    }

    fn update_game(&mut self) {
        let game = self
            .games
            .read()
            .ok()
            .and_then(|state| state.primary().cloned());
        if self.game.as_ref().map(|g| &g.id) != game.as_ref().map(|g| &g.id) {
            self.game_since = Instant::now();
            self.replay_blocked = false;
        }
        self.game = game;
    }

    fn replay_allowed(&self) -> bool {
        self.game.is_some() && self.config.preferences.auto_replay && !self.replay_blocked
    }

    fn publish_state(&mut self) {
        let replay = if self.replay_allowed() {
            match self.session.as_ref() {
                Some(capture) => match capture.phase {
                    Phase::Starting(_) => ReplayState::Starting(capture.session.info.clone()),
                    Phase::Running => ReplayState::Running(capture.session.info.clone()),
                    Phase::Finishing | Phase::Finished | Phase::Stopping(_) => {
                        ReplayState::Stopping
                    }
                },
                None => ReplayState::Off,
            }
        } else {
            ReplayState::Off
        };
        let long = match self
            .session
            .as_ref()
            .filter(|capture| capture.mode == CaptureMode::Long)
        {
            Some(capture) => match capture.phase {
                Phase::Starting(_) => LongState::Starting,
                Phase::Running => LongState::Running,
                Phase::Finishing | Phase::Finished | Phase::Stopping(_) => LongState::Stopping,
            },
            None if self.long_requested => LongState::Starting,
            None => LongState::Off,
        };
        if replay != self.replay_state {
            self.replay_state = replay.clone();
            self.emit(Event::State(replay));
        }
        if long != self.long_state {
            self.long_state = long;
            self.emit(Event::LongState(
                long,
                self.session
                    .as_ref()
                    .filter(|c| c.mode == CaptureMode::Long)
                    .map(|c| c.session.info.source.clone()),
            ));
        }
    }

    fn run(mut self, receiver: mpsc::Receiver<Job>) {
        while !self.shutdown.load(Ordering::Acquire) {
            let job = if let Some(capture) = &self.session {
                let interval = if capture.phase == Phase::Running {
                    Duration::from_millis(500)
                } else {
                    Duration::from_millis(100)
                };
                match receiver.recv_timeout(interval) {
                    Ok(job) => Some(job),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match receiver.recv() {
                    Ok(job) => Some(job),
                    Err(_) => break,
                }
            };
            // A game change wakes the worker. A process health timeout needs no snapshot.
            if job.is_some() {
                self.update_game();
            }
            match job {
                Some(Job::Shutdown) => break,
                Some(Job::Probe) => self.probe(),
                Some(Job::Configure(config)) => {
                    self.config = *config;
                    self.replay_blocked = false;
                }
                Some(Job::GameChanged) | None => {}
                Some(Job::Action(action)) => {
                    if let Err(error) = self.action(action) {
                        self.action_error(action, error);
                    }
                }
                Some(Job::External(action, reply, deadline)) => {
                    if Instant::now() < deadline {
                        let result = self.action(action);
                        if let Err(error) = &result {
                            self.action_error(action, error.clone());
                        }
                        let _ = reply.send(result);
                    }
                }
                Some(Job::SaveFinished(result)) => {
                    self.saving = false;
                    if result.is_ok() {
                        self.cue(Cue::ClipSaved);
                    }
                    self.emit(Event::Saved(result));
                }
                Some(Job::LongFinished(serial, result)) => self.long_finished(serial, result),
            }
            self.monitor();
            self.reconcile();
            self.publish_state();
        }
        // A stop already in progress may be writing the regular recording's trailer.
        if self
            .session
            .as_ref()
            .is_some_and(|capture| capture.phase == Phase::Finishing)
        {
            let deadline = Instant::now() + Duration::from_secs(10);
            while let Ok(job) =
                receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                if let Job::LongFinished(serial, result) = job {
                    self.long_finished(serial, result);
                    break;
                }
                if Instant::now() >= deadline {
                    break;
                }
            }
        }
        if let Some(capture) = self.session.take() {
            if capture.mode == CaptureMode::Long
                && capture.phase == Phase::Running
                && let Ok(path) = ipc::stop_long(
                    &self.socket,
                    &capture.session.info.output,
                    Duration::from_secs(10),
                )
                && let Some(game) = &capture.long_game
            {
                let _ = library::assign_game(&self.paths.data, &path, Some(game));
            }
            capture.performance.report(&self.paths.cache);
        }
    }

    fn probe(&mut self) {
        if self.session.is_some() {
            self.emit(Event::Error(
                "Wait until recording has stopped before checking devices.".into(),
            ));
            return;
        }
        self.emit(Event::Detection(Detection::Checking));
        match backend::probe(&self.shutdown) {
            Ok(capabilities) => {
                self.capabilities = Some(capabilities.clone());
                self.replay_blocked = false;
                self.emit(Event::Detection(Detection::Ready(capabilities)));
            }
            Err(error) => {
                self.capabilities = None;
                self.emit(Event::Detection(Detection::Unavailable(error)));
            }
        }
    }

    fn action_error(&self, action: Action, error: String) {
        if matches!(action, Action::LongToggle) {
            self.emit(Event::LongSaved(Err(error)));
        } else {
            self.emit(Event::Error(error));
        }
    }

    fn action(&mut self, action: Action) -> Result<String, String> {
        match action {
            Action::Start => {
                if self.game.is_none() || !self.config.preferences.auto_replay {
                    return Err(
                        "Instant Replay starts automatically while a game is detected.".into(),
                    );
                }
                self.replay_blocked = false;
                Ok("Automatic replay requested.".into())
            }
            Action::LegacyToggle => Err(
                "Instant Replay is automatic. Assign the long-toggle command to Ctrl+F8.".into(),
            ),
            Action::LongToggle => {
                if self.session.as_ref().is_some_and(|capture| {
                    capture.mode == CaptureMode::Long
                        && matches!(
                            capture.phase,
                            Phase::Finishing | Phase::Finished | Phase::Stopping(_)
                        )
                }) {
                    return Err("Wait until the long recording has been saved.".into());
                }
                if self.long_requested {
                    self.long_requested = false;
                    Ok("Stopping long recording.".into())
                } else {
                    let caps = self
                        .capabilities
                        .as_ref()
                        .ok_or("Recording devices are not ready.")?;
                    caps.validate_recording(&backend::recording_for_mode(
                        &self.config.recording,
                        CaptureMode::Long,
                    ))?;
                    self.long_requested = true;
                    Ok("Starting long recording with microphone and system audio.".into())
                }
            }
            Action::Stop => {
                self.long_requested = false;
                self.replay_blocked = true;
                Ok("Stopping capture.".into())
            }
            Action::Save => self.save(),
            Action::Open => {
                self.emit(Event::OpenWindow);
                Ok("Opening MangoClips".into())
            }
            Action::Quit => {
                self.emit(Event::Quit);
                Ok("Closing MangoClips".into())
            }
            Action::Status => Ok(format!(
                "{} · Long recording: {}",
                self.replay_state.label(),
                self.long_state.label()
            )),
        }
    }

    fn reconcile(&mut self) {
        if self.shutdown.load(Ordering::Acquire) {
            return;
        }
        let target = target_mode(
            self.game.is_some(),
            self.config.preferences.auto_replay,
            self.replay_blocked,
            self.long_requested,
        );
        if let Some(capture) = &self.session {
            if capture.phase == Phase::Finished {
                if !self.saving {
                    self.interrupt();
                }
                return;
            }
            // Preserve a running buffer on preference edits. Switch profiles
            // only when changing games and never interrupt long recordings.
            let switch_profile = if capture.mode == CaptureMode::Replay
                && capture.replay_game.as_deref() != self.game.as_ref().map(|g| g.id.as_str())
            {
                let wanted = self
                    .config
                    .replay_profile(self.game.as_ref().map(|g| g.id.as_str()));
                let active = &capture.session.info.recording;
                wanted.seconds != active.replay_seconds || wanted.fps != active.fps
            } else {
                false
            };
            if (target == Some(capture.mode) && !switch_profile)
                || matches!(capture.phase, Phase::Stopping(_) | Phase::Finishing)
            {
                return;
            }
            if capture.mode == CaptureMode::Long && capture.phase == Phase::Running {
                if let Err(error) = self.finish_long() {
                    self.emit(Event::LongSaved(Err(error)));
                    self.interrupt();
                }
            } else if !self.saving {
                self.interrupt();
            }
            return;
        }
        if self.saving || self.capabilities.is_none() {
            return;
        }
        if let Some(mode) = target
            && let Err(error) = self.start(mode)
        {
            match mode {
                CaptureMode::Replay => self.replay_blocked = true,
                CaptureMode::Long => self.long_requested = false,
            }
            if mode == CaptureMode::Long {
                self.emit(Event::LongSaved(Err(error)));
            } else {
                self.emit(Event::Error(error));
            }
        }
    }

    fn start(&mut self, mode: CaptureMode) -> Result<(), String> {
        let caps = self
            .capabilities
            .as_ref()
            .ok_or("GPU Screen Recorder is not ready.")?;
        ipc::remove_stale_socket(&self.socket)?;
        let replay_game = self.game.as_ref().map(|g| g.id.clone());
        let mut settings = self.config.clone();
        if mode == CaptureMode::Replay {
            let profile = settings.replay_profile(replay_game.as_deref());
            settings.recording.replay_seconds = profile.seconds;
            settings.recording.fps = profile.fps;
        }
        let session = Session::spawn(&settings, caps, &self.paths, &self.socket, mode)?;
        let performance =
            performance::Performance::new(session.child.id(), caps.vendor == "nvidia");
        self.serial += 1;
        self.session = Some(Capture {
            replay_game,
            session,
            mode,
            phase: Phase::Starting(Instant::now() + Duration::from_secs(90)),
            serial: self.serial,
            long_game: None,
            performance,
        });
        Ok(())
    }

    fn interrupt(&mut self) {
        let Some(capture) = self.session.as_mut() else {
            return;
        };
        if matches!(capture.phase, Phase::Stopping(_)) {
            return;
        }
        let error = capture.session.interrupt().err();
        capture.phase = Phase::Stopping(Instant::now() + Duration::from_secs(6));
        if let Some(error) = error {
            self.emit(Event::Error(format!("Cannot stop recorder: {error}")));
        }
    }

    fn finish_long(&mut self) -> Result<(), String> {
        let capture = self.session.as_mut().ok_or("No active recording.")?;
        let socket = self.socket.clone();
        let output = capture.session.info.output.clone();
        let serial = capture.serial;
        let game = capture.long_game.clone();
        let data = self.paths.data.clone();
        let jobs = self.jobs.clone();
        let events = self.events.clone();
        let display = capture.session.info.source.clone();
        let notifications = self.config.preferences.notifications;
        thread::Builder::new()
            .name("mangoclips-long-save".into())
            .spawn(move || {
                let result = ipc::stop_long(&socket, &output, Duration::from_secs(90));
                if let (Ok(path), Some(game)) = (&result, &game)
                    && let Err(error) = library::assign_game(&data, path, Some(game))
                {
                    tracing::warn!(%error, "Long recording game assignment failed");
                }
                let _ = jobs.send(Job::LongFinished(serial, result.clone()));
                if notifications && let Ok(path) = result {
                    let _ = events.unbounded_send(Event::Notice(crate::hud::Notice {
                        path,
                        game: game.map(|g| g.name),
                        display,
                        long: true,
                    }));
                }
            })
            .map_err(|error| error.to_string())?;
        capture.phase = Phase::Finishing;
        Ok(())
    }

    fn long_finished(&mut self, serial: u64, result: Result<PathBuf, String>) {
        if result.is_ok() {
            self.cue(Cue::LongStop);
        }
        self.emit(Event::LongSaved(result));
        if let Some(capture) = self
            .session
            .as_mut()
            .filter(|capture| capture.serial == serial)
        {
            capture.phase = Phase::Finished;
            if !self.saving {
                self.interrupt();
            }
        }
    }

    fn save(&mut self) -> Result<String, String> {
        if !self.replay_allowed() {
            return Err("Instant Replay is available while playing a detected game.".into());
        }
        let capture = self
            .session
            .as_ref()
            .filter(|capture| capture.phase == Phase::Running)
            .ok_or("Instant Replay is starting. Try again in a moment.")?;
        if self.saving {
            return Err("A clip is already being saved.".into());
        }
        let socket = self.socket.clone();
        let output = capture.session.info.output.clone();
        let jobs = self.jobs.clone();
        let events = self.events.clone();
        let display = capture.session.info.source.clone();
        let notifications = self.config.preferences.notifications;
        let game = self.game.clone();
        let data = self.paths.data.clone();
        // A combined long session may have started on the desktop. Restrict its replay
        // to the current detected game, and do the same when switching games.
        let seconds = replay_limit(
            self.game_since.elapsed(),
            u64::from(capture.session.info.recording.replay_seconds),
        )?;
        thread::Builder::new()
            .name("mangoclips-save".into())
            .spawn(move || {
                let result = ipc::save_replay(&socket, &output, seconds);
                if let (Ok(path), Some(game)) = (&result, &game)
                    && let Err(error) = library::assign_game(&data, path, Some(game))
                {
                    tracing::warn!(%error, "Could not assign game to clip");
                }
                let _ = jobs.send(Job::SaveFinished(result.clone()));
                if notifications && let Ok(path) = result {
                    let _ = events.unbounded_send(Event::Notice(crate::hud::Notice {
                        path,
                        game: game.map(|g| g.name),
                        display,
                        long: false,
                    }));
                }
            })
            .map_err(|error| format!("Cannot start replay save: {error}"))?;
        self.saving = true;
        self.emit(Event::Saving);
        Ok("Saving clip…".into())
    }

    fn monitor(&mut self) {
        let Some(capture) = self.session.as_mut() else {
            return;
        };
        capture.performance.sample(capture.session.child.id());
        match capture.session.child.try_wait() {
            Ok(Some(status)) => {
                let expected = matches!(capture.phase, Phase::Stopping(_));
                let mode = capture.mode;
                let error = (!expected).then(|| {
                    format!(
                        "Recorder exited ({status}): {}",
                        capture.session.diagnostic()
                    )
                });
                capture.performance.report(&self.paths.cache);
                self.session.take();
                if !expected {
                    if mode == CaptureMode::Long {
                        self.long_requested = false;
                    } else {
                        self.replay_blocked = true;
                    }
                    if let Some(error) = error {
                        self.emit(Event::Error(error));
                    }
                }
                return;
            }
            Err(error) => {
                if capture.mode == CaptureMode::Long {
                    self.long_requested = false;
                } else {
                    self.replay_blocked = true;
                }
                self.session.take();
                self.emit(Event::Error(format!("Cannot monitor recorder: {error}")));
                return;
            }
            Ok(None) => {}
        }
        match capture.phase {
            Phase::Starting(deadline) => {
                if UnixStream::connect(&self.socket).is_ok() {
                    let cfg = capture.session.info.recording.clone();
                    if cfg.system_audio || cfg.microphone {
                        let pid = capture.session.child.id();
                        let events = self.events.clone();
                        let _=thread::Builder::new().name("mangoclips-levels".into()).spawn(move||{
                            if !audio::apply(pid,&cfg) && ((cfg.system_audio && cfg.system_volume!=100)||(cfg.microphone && cfg.mic_volume!=100)){
                                let _=events.unbounded_send(Event::Error("Capture volume unavailable. Check pactl and PipeWire-Pulse. Device levels may be used.".into()));
                            }
                        });
                    }
                    if capture.mode == CaptureMode::Long {
                        if !self.long_requested {
                            self.interrupt();
                            return;
                        }
                        match ipc::start_long(&self.socket) {
                            Ok(()) => {
                                capture.phase = Phase::Running;
                                capture.long_game = self.game.clone();
                                self.cue(Cue::LongStart);
                            }
                            Err(error) => {
                                self.long_requested = false;
                                self.emit(Event::Error(format!(
                                    "Cannot start long recording: {error}"
                                )));
                                self.interrupt();
                            }
                        }
                    } else {
                        capture.phase = Phase::Running;
                        self.cue(Cue::ReplayStart);
                    }
                } else if Instant::now() >= deadline {
                    if capture.mode == CaptureMode::Long {
                        self.long_requested = false;
                    } else {
                        self.replay_blocked = true;
                    }
                    self.emit(Event::Error(format!(
                        "Recorder did not start: {}",
                        self.session
                            .as_ref()
                            .map(|c| c.session.diagnostic())
                            .unwrap_or_default()
                    )));
                    self.interrupt();
                }
            }
            Phase::Stopping(deadline) if Instant::now() >= deadline => {
                let _ = capture.session.child.kill();
                let _ = capture.session.child.wait();
                capture.performance.report(&self.paths.cache);
                self.session.take();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
pub fn demo_devices() -> Detection {
    Detection::Ready(backend::parse_info(
        "test".into(),
        "section=gpu_info\nvendor|nvidia\nsection=video_codecs\nh264\nsection=capture_options\nDP-1|1920x1080",
    ))
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    #[test]
    fn replay_window_excludes_desktop_and_does_not_reset_after_save() {
        assert!(replay_limit(Duration::from_millis(950), 60).is_err());
        assert_eq!(replay_limit(Duration::from_secs(5), 60), Ok(Some(5)));
        for seconds in [60, 65] {
            assert_eq!(replay_limit(Duration::from_secs(seconds), 60), Ok(None));
        }
    }

    #[test]
    fn long_capture_survives_game_exit_and_returns_to_auto_when_stopped() {
        let modes = [
            (false, false),
            (true, false),
            (true, true),
            (false, true),
            (true, true),
            (true, false),
            (false, false),
        ]
        .map(|(game, long)| target_mode(game, true, false, long));
        use CaptureMode::*;
        assert_eq!(
            modes,
            [
                None,
                Some(Replay),
                Some(Long),
                Some(Long),
                Some(Long),
                Some(Replay),
                None
            ]
        );
    }

    #[test]
    fn automatic_replay_is_game_only_and_long_is_explicit() {
        assert_eq!(target_mode(false, true, false, false), None);
        assert_eq!(
            target_mode(true, true, false, false),
            Some(CaptureMode::Replay)
        );
        assert_eq!(target_mode(true, true, true, false), None);
        assert_eq!(target_mode(true, false, false, false), None);
        assert_eq!(
            target_mode(false, true, false, true),
            Some(CaptureMode::Long)
        );
        assert_eq!(
            target_mode(true, true, false, true),
            Some(CaptureMode::Long)
        );
    }
}
