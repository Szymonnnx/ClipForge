//! Optional, speaker-dependent voice trigger. The worker only sends state changes
//! and match events to the UI. Raw PCM never leaves this process or its audio pipe.
mod detect;

use crate::{config::Sensitivity, message::Message};
use detect::{Detector, REPEATS, SAMPLES};
pub use detect::{Phrase, valid};
use iced::{Task, futures::channel::mpsc};
use std::{
    io::Read,
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Train,
    Test,
    Game,
}

#[derive(Debug, Clone)]
pub enum Event {
    Ready,
    Level(u8),
    Sample(usize),
    Trained(Vec<Phrase>),
    Tested(bool),
    Trigger,
    Failed(String),
}

struct Worker {
    stop: Arc<AtomicBool>,
    mode: Mode,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub struct State {
    worker: Option<Worker>,
    serial: u64,
    pub status: Option<String>,
    pub ready: bool,
    pub levels: [u8; 32],
    pub failed: bool,
}

impl State {
    #[cfg(test)]
    pub(crate) fn demo_training(&mut self) {
        self.worker = Some(Worker {
            mode: Mode::Train,
            stop: Arc::new(AtomicBool::new(false)),
        });
        self.ready = true;
    }
    pub fn mode(&self) -> Option<Mode> {
        self.worker.as_ref().map(|w| w.mode)
    }

    pub fn manual(&self) -> bool {
        matches!(self.mode(), Some(Mode::Train | Mode::Test))
    }

    pub fn stop(&mut self) {
        self.worker.take();
        self.serial += 1;
        self.ready = false;
        self.levels.fill(0);
    }

    pub fn accepts(&self, id: u64) -> bool {
        self.worker.is_some() && self.serial == id
    }

    pub fn start(
        &mut self,
        mode: Mode,
        device: &str,
        profile: &[Phrase],
        sensitivity: Sensitivity,
    ) -> Task<Message> {
        self.stop();
        self.failed = false;
        let id = self.serial;
        let device = device.to_owned();
        let profile = profile.to_vec();
        let (tx, rx) = mpsc::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let worker = thread::Builder::new()
            .name("mangoclips-voice".into())
            .spawn(move || {
                if let Err(e) = capture(mode, &device, &profile, sensitivity, &flag, &tx) {
                    let _ = tx.unbounded_send(Event::Failed(e));
                }
            });
        if let Err(e) = worker {
            self.status = Some(format!("Voice control unavailable. {e}"));
            self.failed = true;
            return Task::none();
        }
        self.worker = Some(Worker { stop, mode });
        self.status = Some("Opening microphone…".into());
        Task::run(rx, move |event| Message::VoiceEvent(id, event))
    }
}

fn source_name(device: &str) -> Result<&str, String> {
    if device == "default_input" {
        return Ok("@DEFAULT_SOURCE@");
    }
    let id = device.strip_prefix("device:").unwrap_or("");
    if id.is_empty()
        || id.ends_with(".monitor")
        || id.starts_with('@')
        || id.chars().any(char::is_control)
    {
        return Err("Select a microphone in Recording first.".into());
    }
    Ok(id)
}

fn capture(
    mode: Mode,
    device: &str,
    profile: &[Phrase],
    sensitivity: Sensitivity,
    stop: &AtomicBool,
    tx: &mpsc::UnboundedSender<Event>,
) -> Result<(), String> {
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let parent = std::process::id();
    let mut command = Command::new("parec");
    // SAFETY: the child performs only system calls before exec. A crash or
    // process exit also closes the audio stream if no samples are arriving.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(
                libc::PR_SET_PDEATHSIG,
                libc::SIGTERM as libc::c_ulong,
                0,
                0,
                0,
            ) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command
        .args([
            "--raw",
            "--format=s16le",
            "--rate=16000",
            "--channels=1",
            "--latency-msec=80",
            "--client-name=MangoClips",
            "--stream-name=Mango voice control",
            "--device",
            source_name(device)?,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Voice control needs parec and PipeWire-Pulse. {e}"))?;
    let result = match child.stdout.take() {
        Some(mut reader) => listen(&mut reader, mode, profile, sensitivity, stop, tx),
        None => Err("Microphone stream unavailable.".into()),
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn listen(
    reader: &mut (impl Read + AsRawFd),
    mode: Mode,
    profile: &[Phrase],
    sensitivity: Sensitivity,
    stop: &AtomicBool,
    tx: &mpsc::UnboundedSender<Event>,
) -> Result<(), String> {
    let mut detector = Detector::new();
    let matches = detect::matcher(profile, sensitivity);
    let mut training = Vec::new();
    let mut meter = (0u16, 0u8);
    let mut frame = [0u8; SAMPLES * 2];
    let mut filled = 0;
    let mut ready = false;
    let mut last_trigger = None::<Instant>;
    let mut last_data = Instant::now();
    let mut timeout = Instant::now();
    let mut fd = libc::pollfd {
        fd: reader.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    while !stop.load(Ordering::Acquire) && !tx.is_closed() {
        if mode != Mode::Game && timeout.elapsed() >= Duration::from_secs(10) {
            return Err("No clear command heard. Check your mic and try again.".into());
        }
        // A stopped or suspended audio server must not keep the microphone open.
        // SAFETY: fd borrows the live reader and poll receives one valid entry.
        let result = unsafe { libc::poll(&mut fd, 1, 160) };
        if result == 0 && last_data.elapsed() < Duration::from_secs(4) {
            continue;
        }
        if result < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if result <= 0 || fd.revents & libc::POLLIN == 0 {
            return Err(
                "No microphone signal. Check PipeWire-Pulse and the selected input.".into(),
            );
        }
        let count = reader
            .read(&mut frame[filled..])
            .map_err(|e| e.to_string())?;
        if count == 0 {
            return Err("Microphone disconnected.".into());
        }
        last_data = Instant::now();
        filled += count;
        if filled < frame.len() {
            continue;
        }
        filled = 0;
        if !ready {
            ready = true;
            let _ = tx.unbounded_send(Event::Ready);
        }
        let samples = std::array::from_fn(|i| i16::from_le_bytes([frame[2 * i], frame[2 * i + 1]]));
        // The meter only runs during an explicit training or test session.
        if mode != Mode::Game {
            meter.0 = meter
                .0
                .max(samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
            meter.1 += 1;
            if meter.1 == 4 {
                let peak = ((f32::from(meter.0) / 16384.).sqrt() * 100.).min(100.) as u8;
                let _ = tx.unbounded_send(Event::Level(peak));
                meter = (0, 0);
            }
        }
        let Some(phrase) = detector.push(&samples) else {
            continue;
        };
        match mode {
            Mode::Train => {
                training.push(phrase);
                if training.len() == REPEATS {
                    if !detect::consistent(&training) {
                        return Err("Samples differed too much. Repeat at a steady pace with a pause between takes.".into());
                    }
                    let _ = tx.unbounded_send(Event::Trained(training));
                    return Ok(());
                }
                timeout = Instant::now();
                let _ = tx.unbounded_send(Event::Sample(training.len()));
            }
            Mode::Test => {
                let _ = tx.unbounded_send(Event::Tested(matches(&phrase)));
                return Ok(());
            }
            Mode::Game => {
                if last_trigger.is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
                    && matches(&phrase)
                {
                    last_trigger = Some(Instant::now());
                    let _ = tx.unbounded_send(Event::Trigger);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
