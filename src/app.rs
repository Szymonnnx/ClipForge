use crate::config::{Config, Paths};
use crate::message::{Message, Page};
use crate::recorder::{Action, Detection, Event, LongState, Recorder, ReplayState};
use crate::voice::{self, Mode as VoiceMode};
use crate::{desktop, discord, editor, games, hotkeys, library, player, ui};
use iced::futures::{StreamExt, stream};
use iced::{Element, Task};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use crate::updates::{self, State as UpdateState};
pub struct App {
    pub voice: voice::State,
    focused: bool,
    pub testing_overlay: bool,
    pub overlay_result: Option<Result<String, String>>,
    pub marked: std::collections::BTreeSet<PathBuf>,
    pub transfer_notice: Option<String>,
    drops: std::collections::VecDeque<(PathBuf, PathBuf)>,
    drop_failures: usize,
    pub diagnostics: Option<String>,
    pub profile_game: Option<String>,
    pub updates: UpdateState,
    pub setup: bool,
    pub usage: Option<Result<u64, String>>,
    pub presentation: crate::presentation::Presentation,
    window: Option<iced::window::Id>,
    tray: Option<desktop::Tray>,
    tray_generation: u64,
    pub tray_status: String,
    pub page: Page,
    pub paths: Paths,
    pub draft: Config,
    pub saved: Option<Config>,
    applied: Config,
    pub saving: bool,
    pub feedback: Option<(String, bool)>,
    pub advanced_recording: bool,
    pub advanced_settings: bool,
    controller: Option<Recorder>,
    pub detection: Detection,
    pub replay: ReplayState,
    pub long_recording: LongState,
    pub long_notice: Option<(String, bool)>,
    pub game_art: Option<iced::widget::image::Handle>,
    pub saving_clip: bool,
    pub replay_notice: Option<(String, bool)>,
    pub last_clip: Option<PathBuf>,
    pub clips: Vec<library::Clip>,
    pub clip_order: Vec<usize>,
    visible_indices: Vec<usize>,
    pub library_loading: bool,
    pub library_error: Option<String>,
    pub library_search: String,
    pub library_page: usize,
    thumb_generation: Arc<AtomicU64>,
    pub thumbnails_loading: bool,
    pub game_filter: ui::GameFilter,
    pub game_filters: Vec<ui::GameFilter>,
    pub games: games::Snapshot,
    game_monitor: Option<games::Monitor>,
    pub native_game_name: String,
    pub adding_game: bool,
    pub discord_profile: Option<discord::Profile>,
    pub discord_connecting: bool,
    pub discord_presence: bool,
    pub discord_saving: bool,
    pub discord_notice: Option<(String, bool)>,
    discord_cancel: Arc<AtomicBool>,
    pub library_sort: String,
    pub favorites_only: bool,
    pub selected_clip: Option<PathBuf>,
    pub rename_text: String,
    pub confirm_delete: bool,
    pub editor: Option<editor::Editor>,
    pub exporting: bool,
    pub saving_edits: bool,
    pub export_notice: Option<(String, bool)>,
    pub player_frame: Option<iced::widget::image::Handle>,
    pub playing: bool,
    pub player_volume: u8,
    player: Option<player::Player>,
    player_generation: u64,
    editor_generation: Arc<AtomicU64>,
    library_generation: u64,
    portal: Option<hotkeys::GlobalShortcuts>,
    portal_generation: u64,
    pub global_shortcuts: bool,
    pub shortcut_status: String,
}

impl App {
    pub fn new(paths: Paths, background_start: bool, force_setup: bool) -> (Self, Task<Message>) {
        let (saved, feedback) = match Config::load(&paths.config) {
            Ok(config) => (config, None),
            Err(error) => {
                tracing::warn!(%error, "Settings could not be loaded");
                (
                    None,
                    Some((
                        format!("{error} Defaults loaded. Saving will replace the settings file."),
                        true,
                    )),
                )
            }
        };
        let mut app = Self::initial(paths.clone(), saved, feedback);
        app.setup |= force_setup;
        let services = if app.setup {
            Task::perform(async { crate::recorder::doctor() }, Message::SetupDevices)
        } else {
            app.start_services()
        };
        let window = if !app.setup
            && background_start
            && (app.applied.preferences.background || app.applied.preferences.minimize_to_tray)
        {
            Task::none()
        } else {
            app.open_window()
        };
        (app, Task::batch([services, window]))
    }

    fn start_services(&mut self) -> Task<Message> {
        let paths = self.paths.clone();
        let applied = self.applied.clone();
        if let Err(error) = desktop::install(&paths, &applied.preferences) {
            self.feedback = Some((format!("Desktop integration unavailable: {error}"), true));
        }
        let (game_monitor, game_task) = match games::Monitor::start(paths.clone()) {
            Ok((monitor, events)) => (Some(monitor), Task::run(events, Message::GameSnapshot)),
            Err(error) => {
                tracing::warn!(%error, "Game monitor unavailable");
                (None, Task::none())
            }
        };
        let games = game_monitor
            .as_ref()
            .map(|monitor| monitor.shared.clone())
            .unwrap_or_default();
        let (controller, detection, task) =
            match Recorder::new(paths.clone(), applied.clone(), games) {
                Ok((controller, events)) => (
                    Some(controller),
                    Detection::Checking,
                    Task::run(events, Message::Recorder),
                ),
                Err(error) => (None, Detection::Unavailable(error), Task::none()),
            };
        self.controller = controller;
        self.detection = detection;
        self.game_monitor = game_monitor;
        let global = self.start_global_shortcuts();
        let tray = self.configure_tray();
        let check = if self.applied.preferences.check_updates && updates::due(&self.paths.cache) {
            self.update(Message::CheckUpdates)
        } else {
            Task::none()
        };
        Task::batch([task, global, game_task, tray, check])
    }

    fn initial(paths: Paths, saved: Option<Config>, feedback: Option<(String, bool)>) -> Self {
        let draft = saved.clone().unwrap_or_else(|| Config::defaults(&paths));
        let applied = draft.clone();
        let discord_profile = discord::load(&paths.data);
        let discord_presence = discord::presence_enabled(&paths.data);
        Self {
            voice: voice::State::default(),
            focused: false,
            testing_overlay: false,
            overlay_result: None,
            marked: Default::default(),
            transfer_notice: None,
            drops: Default::default(),
            drop_failures: 0,
            diagnostics: None,
            profile_game: None,
            updates: UpdateState::Idle,
            setup: saved.is_none(),
            usage: None,
            presentation: Default::default(),
            window: None,
            tray: None,
            tray_generation: 0,
            tray_status: "System tray disabled".into(),
            page: Page::Home,
            paths,
            draft,
            saved,
            applied,
            saving: false,
            feedback,
            advanced_recording: false,
            advanced_settings: false,
            controller: None,
            detection: Detection::Checking,
            replay: ReplayState::Off,
            long_recording: LongState::Off,
            long_notice: None,
            game_art: None,
            saving_clip: false,
            replay_notice: None,
            last_clip: None,
            clips: vec![],
            clip_order: vec![],
            visible_indices: vec![],
            library_loading: false,
            library_error: None,
            library_search: String::new(),
            library_page: 0,
            thumb_generation: Arc::new(AtomicU64::new(0)),
            thumbnails_loading: false,
            game_filter: ui::GameFilter::All,
            game_filters: vec![ui::GameFilter::All, ui::GameFilter::Unknown],
            games: games::Snapshot::default(),
            game_monitor: None,
            native_game_name: String::new(),
            adding_game: false,
            discord_profile,
            discord_connecting: false,
            discord_presence,
            discord_saving: false,
            discord_notice: None,
            discord_cancel: Arc::new(AtomicBool::new(false)),
            library_sort: "Newest".into(),
            favorites_only: false,
            selected_clip: None,
            rename_text: String::new(),
            confirm_delete: false,
            editor: None,
            exporting: false,
            saving_edits: false,
            export_notice: None,
            player_frame: None,
            playing: false,
            player_volume: 100,
            player: None,
            player_generation: 0,
            editor_generation: Arc::default(),
            library_generation: 0,
            portal: None,
            portal_generation: 0,
            global_shortcuts: false,
            shortcut_status: "Enable global shortcuts to request desktop permission.".into(),
        }
    }

    pub fn visible(&self) -> bool {
        self.window.is_some()
    }
    pub fn lean(&self) -> bool {
        self.applied.preferences.gaming_mode
            && (self.games.primary().is_some() || self.long_recording != LongState::Off)
    }
    pub fn dirty(&self) -> bool {
        self.saved.as_ref() != Some(&self.draft)
    }

    pub fn effective_config(&self) -> &Config {
        &self.applied
    }

    pub fn can_probe(&self) -> bool {
        self.controller.is_some()
            && matches!(self.replay, ReplayState::Off)
            && self.long_recording == LongState::Off
            && !matches!(self.detection, Detection::Checking)
    }

    pub fn can_toggle_long(&self) -> bool {
        !matches!(self.long_recording, LongState::Stopping)
            && self.controller.is_some()
            && (self.long_recording != LongState::Off
                || matches!(&self.detection, Detection::Ready(_)))
    }

    pub fn can_save_replay(&self) -> bool {
        self.games.primary().is_some()
            && self.applied.preferences.auto_replay
            && matches!(self.replay, ReplayState::Running(_))
            && !self.saving_clip
    }

    fn action(&mut self, action: Action) {
        let result = self
            .controller
            .as_ref()
            .ok_or("Recorder controller is unavailable.".to_owned())
            .and_then(|controller| controller.action(action));
        if let Err(error) = result {
            self.replay_notice = Some((error, true));
        }
    }

    fn save_preferences(&mut self) -> Task<Message> {
        if self.saving {
            return Task::none();
        }
        self.saving = true;
        self.feedback = None;
        let snapshot = self.draft.clone();
        let path = self.paths.config.clone();
        Task::perform(
            async move {
                let result = snapshot.save(&path);
                (snapshot, result)
            },
            |(snapshot, result)| Message::Saved(snapshot, result),
        )
    }

    fn recorder_event(&mut self, event: Event) {
        match event {
            Event::Notice(notice) => {
                if !self.applied.preferences.notifications {
                    return;
                }
                if self.visible() && self.focused {
                    self.presentation.toast =
                        Some((std::time::Instant::now(), notice.path, notice.long));
                } else {
                    let opts =
                        crate::hud::Options::new(&self.applied.preferences, &self.paths.cache);
                    crate::hud::launch(opts, notice);
                }
            }
            Event::Detection(detection) => self.detection = detection,
            Event::State(state) => {
                if matches!(state, ReplayState::Starting(_) | ReplayState::Running(_)) {
                    self.replay_notice = None;
                }
                let prefs = &self.applied.preferences;
                if let ReplayState::Running(info) = &state
                    && !matches!(self.replay, ReplayState::Running(_))
                    && prefs.notifications
                    && prefs.replay_alerts
                    && let Some(game) = self.games.primary()
                {
                    crate::hud::status(
                        crate::hud::Options::new(prefs, &self.paths.cache),
                        "Instant Replay ready",
                        format!("{} · {}", prefs.save_hotkey, game.name),
                        info.source.clone(),
                    );
                }
                self.replay = state;
            }
            Event::LongState(state, source) => {
                self.presentation.source = source;
                if matches!(state, LongState::Starting | LongState::Running) {
                    self.long_notice = None;
                }
                if state == LongState::Running && self.long_recording != state {
                    self.presentation.started = Some(std::time::Instant::now());
                } else if state != LongState::Running {
                    self.presentation.started = None;
                }
                self.long_recording = state;
                if self.lean() {
                    self.presentation.clear();
                }
            }
            Event::LongSaved(result) => match result {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy();
                    self.long_notice = Some((format!("Recording saved: {name}"), false));
                    self.last_clip = Some(path);
                }
                Err(error) => self.long_notice = Some((error, true)),
            },
            Event::Saving => {
                self.saving_clip = true;
                self.replay_notice = Some(("Saving clip…".into(), false));
            }
            Event::Saved(result) => {
                self.saving_clip = false;
                match result {
                    Ok(path) => {
                        let name = path
                            .file_name()
                            .unwrap_or(path.as_os_str())
                            .to_string_lossy();
                        self.replay_notice = Some((format!("Clip saved: {name}"), false));
                        self.last_clip = Some(path);
                    }
                    Err(error) => self.replay_notice = Some((error, true)),
                }
            }
            Event::Error(error) => {
                if self.long_recording != LongState::Off {
                    self.long_notice = Some((error.clone(), true));
                }
                self.replay_notice = Some((error, true));
            }
            Event::OpenWindow | Event::Quit => {}
        }
    }

    fn load_art(&self) -> Task<Message> {
        let Some(game) = self.games.primary().cloned() else {
            return Task::none();
        };
        let id = game.id.clone();
        let cache = self.paths.cache.clone();
        let online = self.applied.preferences.steam_art;
        Task::perform(
            async move { games::artwork(&game, &cache, online) },
            move |image| Message::GameArtwork(id, image),
        )
    }

    fn storage(&mut self) -> Task<Message> {
        let folder = self.draft.clips_directory.clone();
        let path = PathBuf::from(&folder);
        self.usage = None;
        Task::perform(async move { library::storage::usage(&path) }, move |r| {
            Message::Storage(folder, r)
        })
    }

    fn resume_scans(&mut self) -> Task<Message> {
        if self.presentation.deferred
            && self.focused
            && (!self.lean() || self.page == Page::Library)
        {
            self.refresh_library()
        } else {
            Task::none()
        }
    }

    fn refresh_library(&mut self) -> Task<Message> {
        if self.presentation.compact
            || self.window.is_none()
            || !matches!(self.page, Page::Library | Page::Home)
        {
            return Task::none();
        }
        self.presentation.deferred = false;
        self.library_generation += 1;
        let generation = self.library_generation;
        let recent = self.page == Page::Home;
        self.library_loading = true;
        self.library_error = None;
        let folder = PathBuf::from(&self.applied.clips_directory);
        let data = self.paths.data.clone();
        Task::perform(
            async move { library::scan_folder(&folder, &data, recent) },
            move |result| Message::LibraryLoaded(generation, result),
        )
    }

    fn update_filters(&mut self) {
        use ui::GameFilter;
        self.game_filters.truncate(2);
        let mut known = std::collections::HashSet::new();
        let games = self
            .games
            .stats
            .iter()
            .map(|s| &s.game)
            .chain(self.clips.iter().filter_map(|clip| clip.game.as_ref()));
        self.game_filters.extend(
            games
                .filter(|g| known.insert(&g.id))
                .map(|game| GameFilter::Game(game.clone())),
        );
    }

    fn rebuild_order(&mut self) {
        if self.page == Page::Home {
            self.clip_order.clear();
            self.clip_order.extend(0..self.clips.len().min(3));
            return;
        }
        let search = self.library_search.to_lowercase();
        let clips = &self.clips;
        self.clip_order.clear();
        self.clip_order.extend((0..clips.len()).filter(|&i| {
            let clip = &clips[i];
            (!self.favorites_only || clip.favorite)
                && match &self.game_filter {
                    ui::GameFilter::All => true,
                    ui::GameFilter::Unknown => clip.game.is_none(),
                    ui::GameFilter::Game(game) => {
                        clip.game.as_ref().is_some_and(|found| found.id == game.id)
                    }
                }
                && (search.is_empty()
                    || clip.name.to_lowercase().contains(&search)
                    || clip
                        .game
                        .as_ref()
                        .is_some_and(|game| game.name.to_lowercase().contains(&search)))
        }));
        match self.library_sort.as_str() {
            "By game" => self
                .clip_order
                .sort_by_key(|&i| clips[i].game.as_ref().map(|g| (&g.name, &g.id))),
            "By day" => self.clip_order.sort_by_cached_key(|&i| {
                std::cmp::Reverse(
                    library::date_label(clips[i].modified)
                        .chars()
                        .take(10)
                        .collect::<String>(),
                )
            }),
            "Name" => self.clip_order.sort_by_key(|&i| &clips[i].name),
            "Largest" => self
                .clip_order
                .sort_by_key(|&i| std::cmp::Reverse(clips[i].size)),
            _ => {}
        }
    }

    fn replace_clips(&mut self, mut clips: Vec<library::Clip>) {
        // Keep only the previous page's decoded previews, keyed by file revision.
        let mut cached = std::collections::HashMap::new();
        for &i in &self.visible_indices {
            let clip = &mut self.clips[i];
            if let Some(frame) = clip.thumbnail.take() {
                cached.insert((clip.path.clone(), clip.size, clip.modified), frame);
            }
        }
        self.release_thumbnails();
        if !cached.is_empty() {
            for (i, clip) in clips.iter_mut().enumerate() {
                if let Some(frame) = cached.remove(&(clip.path.clone(), clip.size, clip.modified)) {
                    clip.thumbnail = Some(frame);
                    self.visible_indices.push(i);
                    if cached.is_empty() {
                        break;
                    }
                }
            }
        }
        if !self.marked.is_empty() {
            let valid: std::collections::HashSet<_> = clips.iter().map(|c| &c.path).collect();
            self.marked.retain(|p| valid.contains(p));
        }
        self.clips = clips;
    }

    fn release_thumbnails(&mut self) {
        self.presentation.clear();
        self.thumb_generation.fetch_add(1, Ordering::AcqRel);
        self.thumbnails_loading = false;
        for i in self.visible_indices.drain(..) {
            self.clips[i].thumbnail = None;
        }
    }

    fn refresh_thumbnails(&mut self) -> Task<Message> {
        self.rebuild_order();
        self.load_page()
    }

    fn load_page(&mut self) -> Task<Message> {
        self.presentation.clear();
        if !matches!(self.page, Page::Library | Page::Home)
            || self.editor.is_some()
            || self.window.is_none()
        {
            self.release_thumbnails();
            return Task::none();
        }
        let total = self.clip_order.len();
        let current_page = if self.page == Page::Home {
            0
        } else {
            self.library_page
        };
        let current_page = current_page.min(total.saturating_sub(1) / library::PAGE_SIZE);
        if self.page == Page::Library {
            self.library_page = current_page;
        }
        let start = current_page * library::PAGE_SIZE;
        let page = &self.clip_order[start..total.min(start + library::PAGE_SIZE)];
        if self.thumbnails_loading && self.visible_indices == page {
            return Task::none();
        }
        self.thumb_generation.fetch_add(1, Ordering::AcqRel);
        self.thumbnails_loading = false;
        for i in self.visible_indices.drain(..) {
            if !page.contains(&i) {
                self.clips[i].thumbnail = None;
            }
        }
        self.visible_indices.extend_from_slice(page);
        let visible: Vec<_> = page
            .iter()
            .map(|&i| &self.clips[i])
            .filter(|clip| clip.thumbnail.is_none())
            .map(|clip| (clip.path.clone(), clip.size, clip.modified))
            .collect();
        if visible.is_empty() {
            return Task::none();
        }
        self.thumbnails_loading = true;
        let current = self.thumb_generation.clone();
        let generation = current.load(Ordering::Acquire);
        let cache = self.paths.cache.clone();
        Task::perform(
            async move {
                let mut frames = Vec::new();
                for (path, size, modified) in visible {
                    if current.load(Ordering::Acquire) != generation {
                        break;
                    }
                    if let Some(frame) = library::load_thumbnail(&cache, &path, size, modified) {
                        frames.push((path, frame));
                    }
                }
                frames
            },
            move |frames| Message::ThumbnailsLoaded(generation, frames),
        )
    }

    pub fn player_active(&self) -> bool {
        self.player.is_some()
    }

    fn close_player(&mut self) {
        self.player_generation += 1;
        self.player_frame = None;
        self.player.take();
        self.playing = false;
    }

    fn start_player(&mut self, path: PathBuf, position: f64) -> Task<Message> {
        self.close_player();
        let generation = self.player_generation;
        match player::Player::open(path, position, self.player_volume) {
            Ok((player, events)) => {
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|ed| ed.framing == editor::Framing::Portrait)
                {
                    player.control(player::Control::Portrait(true));
                }
                if let Some(levels) = self.editor.as_ref().and_then(|e| e.mix) {
                    player.control(player::Control::Mix(Some(levels)));
                }
                self.player = Some(player);
                self.playing = true;
                Task::run(
                    events.chain(stream::once(async { player::Event::End })),
                    move |event| Message::Playback(generation, event),
                )
            }
            Err(error) => {
                self.library_error = Some(error);
                Task::none()
            }
        }
    }

    fn load_filmstrip(&mut self) -> Task<Message> {
        let Some(editor) = &mut self.editor else {
            return Task::none();
        };
        if editor.duration <= 0.0
            || !matches!(editor.filmstrip, editor::filmstrip::Filmstrip::Waiting)
        {
            return Task::none();
        }
        editor.filmstrip = editor::filmstrip::Filmstrip::Loading;
        let current = self.editor_generation.clone();
        let generation = current.load(Ordering::Acquire);
        let path = editor.source.clone();
        let offset = editor.offset;
        let duration = editor.span();
        let strip = editor.strip_id.clone();
        let id = strip.load(Ordering::Acquire);
        let audio = if !editor.analyzing && editor.audio.is_none() {
            editor.analyzing = true;
            let file = path.clone();
            let cache = self.paths.cache.clone();
            let ticket = current.clone();
            let full = editor.duration;
            Task::perform(
                async move {
                    editor::audio::analyze(&file, &cache, full, || {
                        ticket.load(Ordering::Acquire) == generation
                    })
                },
                move |a| Message::AudioAnalyzed(generation, a),
            )
        } else {
            Task::none()
        };
        let cache = self.paths.cache.clone();
        Task::batch([
            audio,
            Task::perform(
                async move {
                    editor::filmstrip::load_range(&path, &cache, offset, duration, || {
                        current.load(Ordering::Acquire) == generation
                            && strip.load(Ordering::Acquire) == id
                    })
                },
                move |result| Message::FilmstripLoaded(generation, id, result),
            ),
        ])
    }

    fn close_editor(&mut self) -> Task<Message> {
        if let Some(editor) = &mut self.editor
            && editor.expanded_preview
        {
            editor.expanded_preview = false;
            return Task::none();
        }
        self.editor = None;
        self.editor_generation.fetch_add(1, Ordering::AcqRel);
        self.close_player();
        self.library_error = None;
        self.refresh_thumbnails()
    }

    pub fn edits_saved(&self, editor: &editor::Editor) -> bool {
        let current = editor.edit_settings(self.player_volume);
        self.clips
            .iter()
            .find(|clip| clip.path == editor.source)
            .and_then(|clip| clip.edits.as_ref())
            == Some(&current)
    }

    fn change_clip(&mut self, path: PathBuf) {
        self.close_player();
        self.rename_text = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.selected_clip = Some(path);
        self.confirm_delete = false;
    }

    fn start_global_shortcuts(&mut self) -> Task<Message> {
        self.portal.take();
        self.portal_generation += 1;
        let generation = self.portal_generation;
        self.global_shortcuts = false;
        match hotkeys::GlobalShortcuts::start(
            &self.applied.preferences.save_hotkey,
            &self.applied.preferences.long_hotkey,
        ) {
            Ok((portal, events)) => {
                self.portal = Some(portal);
                self.shortcut_status = "Waiting for desktop permission…".into();
                Task::run(events, move |event| {
                    Message::GlobalShortcut(generation, event)
                })
            }
            Err(error) => {
                self.shortcut_status = error;
                Task::none()
            }
        }
    }

    fn open_window(&mut self) -> Task<Message> {
        if let Some(window) = self.window {
            return Task::batch([
                iced::window::minimize(window, false),
                iced::window::gain_focus(window),
            ]);
        }
        let settings = iced::window::Settings {
            size: iced::Size::new(1140.0, 800.0),
            min_size: Some(iced::Size::new(760.0, 550.0)),
            position: iced::window::Position::Centered,
            exit_on_close_request: false,
            icon: iced::window::icon::from_rgba(
                include_bytes!("../assets/mangoclips-icon.rgba").to_vec(),
                64,
                64,
            )
            .ok(),
            ..Default::default()
        };
        let (id, task) = iced::window::open(settings);
        self.presentation.entered = Some(std::time::Instant::now());
        self.window = Some(id);
        task.map(Message::WindowOpened)
    }

    fn configure_tray(&mut self) -> Task<Message> {
        self.tray_generation += 1;
        self.tray.take();
        if self.applied.preferences.minimize_to_tray {
            let generation = self.tray_generation;
            match desktop::Tray::start() {
                Ok((tray, events)) => {
                    self.tray = Some(tray);
                    self.tray_status = "Connecting to system tray…".into();
                    Task::run(events, move |event| Message::Tray(generation, event))
                }
                Err(error) => {
                    self.tray_status = error;
                    Task::none()
                }
            }
        } else {
            self.tray_status = "System tray disabled".into();
            Task::none()
        }
    }

    fn import_next(&self) -> Task<Message> {
        let Some((folder, path)) = self.drops.front().cloned() else {
            return Task::none();
        };
        Task::perform(
            async move { library::transfer::import_file(&folder, &path) },
            Message::DropFinished,
        )
    }

    fn voice_allowed(&self) -> bool {
        !self.setup
            // Manual training/testing must never save a clip while the form is open.
            && !(self.focused && self.page == Page::Settings && !self.presentation.compact)
            && self.applied.preferences.voice_enabled
            && self.draft.preferences.voice_enabled
            && self.applied.preferences.auto_replay
            && self.games.primary().is_some()
            && matches!(self.replay, ReplayState::Running(_))
    }

    fn sync_voice(&mut self) -> Option<Task<Message>> {
        if self.voice.manual() {
            if self.page == Page::Settings && self.visible() && !self.presentation.compact {
                return None;
            }
            self.voice.stop();
            self.voice.status = None;
        }
        if !self.voice_allowed() {
            if self.voice.mode() == Some(VoiceMode::Game) {
                self.voice.stop();
                self.voice.status = None;
            }
        } else if self.voice.mode().is_none()
            && !self.voice.failed
            && self.draft.preferences.voice_profile == self.applied.preferences.voice_profile
            && voice::valid(&self.applied.preferences.voice_profile)
        {
            return Some(self.voice.start(
                VoiceMode::Game,
                &self.applied.recording.input_device,
                &self.applied.preferences.voice_profile,
                self.applied.preferences.sensitivity,
            ));
        }
        None
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        if let Some(voice) = self.sync_voice() {
            Task::batch([task, voice])
        } else {
            task
        }
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        if let Some(ed) = self.editor.as_mut() {
            use editor::Change;
            let change = match &message {
                Message::EditorStart(_) => Some(Change::TrimStart),
                Message::EditorEnd(_) => Some(Change::TrimEnd),
                Message::ExportName(_) => Some(Change::Name),
                Message::PlayerControl(player::Control::Volume(_)) => Some(Change::Volume),
                Message::TrackVolume(i, _) => Some(Change::Track(*i)),
                Message::ExportMode(_)
                | Message::ExportQuality(_)
                | Message::Framing(_)
                | Message::Mix(_)
                | Message::ResetTrim => Some(Change::Single),
                _ => None,
            };
            if let Some(change) = change {
                ed.checkpoint(change, self.player_volume);
            }
        }
        match message {
            Message::Sensitivity(value) => self.draft.preferences.sensitivity = value,
            Message::VoiceEnabled(value) => {
                self.draft.preferences.voice_enabled =
                    value && voice::valid(&self.draft.preferences.voice_profile);
                self.voice.failed = false;
                self.voice.status = None;
            }
            Message::VoiceTrain | Message::VoiceTest => {
                if self.page == Page::Settings
                    && !self.saving
                    && !self.setup
                    && self.visible()
                    && !self.presentation.compact
                {
                    let mode = if matches!(message, Message::VoiceTrain) {
                        VoiceMode::Train
                    } else {
                        VoiceMode::Test
                    };
                    let profile = &self.draft.preferences.voice_profile;
                    if mode == VoiceMode::Train || voice::valid(profile) {
                        return self.voice.start(
                            mode,
                            &self.draft.recording.input_device,
                            profile,
                            self.draft.preferences.sensitivity,
                        );
                    }
                }
            }
            Message::VoiceCancel | Message::VoiceForget => {
                self.voice.stop();
                self.voice.failed = false;
                self.voice.status = None;
                if matches!(message, Message::VoiceForget) {
                    self.draft.preferences.voice_profile.clear();
                    self.draft.preferences.voice_enabled = false;
                    self.voice.status = Some("Save changes to remove your voice profile.".into());
                }
            }
            Message::VoiceEvent(id, event) => {
                if !self.voice.accepts(id) {
                    return Task::none();
                }
                use voice::Event as V;
                match event {
                    V::Level(level) => {
                        self.voice.levels.rotate_left(1);
                        self.voice.levels[31] = level;
                    }
                    V::Ready => {
                        self.voice.ready = true;
                        self.voice.status = Some(
                            match self.voice.mode() {
                                Some(VoiceMode::Game) => "Listening during Instant Replay",
                                Some(VoiceMode::Test) => {
                                    "Say “Mango, clip that” now. No clip will be saved."
                                }
                                _ => "Take 1 of 3 · Say “Mango, clip that” now.",
                            }
                            .into(),
                        );
                    }
                    V::Sample(n) => {
                        self.voice.status = Some(format!("Take {} of 3 · Say it again.", n + 1))
                    }
                    V::Trained(profile) => {
                        self.voice.stop();
                        self.draft.preferences.voice_profile = profile;
                        self.draft.preferences.voice_enabled = false;
                        self.voice.status = Some(
                            "Profile ready. Test it, then enable voice control and save.".into(),
                        );
                    }
                    V::Tested(ok) => {
                        self.voice.stop();
                        self.voice.status = Some(
                            if ok {
                                "Command recognized. No clip saved."
                            } else {
                                "No match. Try again or retrain in a quiet room."
                            }
                            .into(),
                        );
                    }
                    V::Trigger
                        if self.voice.mode() == Some(VoiceMode::Game)
                            && self.voice_allowed()
                            && self.can_save_replay() =>
                    {
                        self.action(Action::Save)
                    }
                    V::Trigger => {}
                    V::Failed(error) => {
                        let game = self.voice.mode() == Some(VoiceMode::Game);
                        self.voice.stop();
                        self.voice.failed = game;
                        self.voice.status = Some(error);
                    }
                }
            }
            Message::Focused(value) => {
                if !value && self.voice.manual() {
                    self.voice.stop();
                    self.voice.status = None;
                }
                self.focused = value;
                if value {
                    return self.resume_scans();
                }
                self.presentation.clear();
                self.presentation.toast = None;
                self.presentation.entered = None;
            }
            Message::Overlay(position) => {
                self.draft.preferences.overlay = position;
                self.overlay_result = None;
            }
            Message::GameAlerts(on) => self.draft.preferences.game_alerts = on,
            Message::ReplayAlerts(on) => self.draft.preferences.replay_alerts = on,
            Message::OverlaySize(value) => self.draft.preferences.overlay_size = value,
            Message::OverlayTime(value) => self.draft.preferences.overlay_time = value,
            Message::PickSound(cue) => {
                return Task::perform(
                    async move {
                        let path = crate::desktop::pick("Choose a short PCM WAV", None, false)?;
                        if let Some(path) = &path {
                            crate::recorder::sound::load(path)?;
                        }
                        Ok(path)
                    },
                    move |result| Message::SoundPicked(cue, result),
                );
            }
            Message::SoundPicked(cue, result) => match result {
                Ok(Some(path)) => self.draft.preferences.custom_sounds[cue as usize] = Some(path),
                Ok(None) => {}
                Err(error) => self.feedback = Some((error, true)),
            },
            Message::ResetSound(cue) => self.draft.preferences.custom_sounds[cue as usize] = None,
            Message::PreviewSound(cue) => crate::recorder::sound::play(
                cue,
                self.draft.preferences.custom_sounds[cue as usize].clone(),
            ),
            Message::TestOverlay => {
                if !self.testing_overlay {
                    self.testing_overlay = true;
                    let selected = &self.draft.recording.source;
                    let display = match &self.detection {
                        Detection::Ready(info) => info.source(selected).map(|s| s.name.clone()),
                        _ => None,
                    }
                    .unwrap_or_else(|| selected.clone());
                    self.overlay_result = None;
                    let options =
                        crate::hud::Options::new(&self.draft.preferences, &self.paths.cache);
                    return Task::perform(
                        async move { crate::hud::preview(options, display) },
                        Message::OverlayResult,
                    );
                }
            }
            Message::OverlayResult(result) => {
                self.testing_overlay = false;
                self.overlay_result = Some(result);
            }

            Message::Diagnostics(report) => self.diagnostics = report,
            Message::Dropped(path) => {
                if !self.setup
                    && self.editor.is_none()
                    && !self.presentation.compact
                    && self.page == Page::Library
                {
                    self.drops
                        .push_back((self.applied.clips_directory.clone().into(), path));
                    if self.drops.len() == 1 {
                        self.drop_failures = 0;
                        self.transfer_notice = Some("Importing videos…".into());
                        return self.import_next();
                    }
                }
            }
            Message::DropFinished(result) => {
                self.drops.pop_front();
                if let Err(error) = result {
                    self.drop_failures += 1;
                    self.transfer_notice =
                        Some(format!("{} skipped · {error}", self.drop_failures));
                }
                if !self.drops.is_empty() {
                    return self.import_next();
                }
                if self.drop_failures == 0 {
                    self.transfer_notice = Some("Import complete.".into());
                }
                return self.refresh_library();
            }
            Message::Mark(path) => {
                self.transfer_notice = None;
                if !self.marked.remove(&path) {
                    self.marked.insert(path);
                }
            }
            Message::SelectPage => {
                self.marked.extend(
                    self.visible_indices
                        .iter()
                        .map(|&i| self.clips[i].path.clone()),
                );
            }
            Message::ClearMarks => self.marked.clear(),
            Message::MarkFavorites(value) => {
                let data = self.paths.data.clone();
                let paths = self.marked.iter().cloned().collect::<Vec<_>>();
                self.marked.clear();
                return Task::perform(
                    async move { library::favorites(&data, &paths, value) },
                    Message::LibraryChanged,
                );
            }
            Message::CopyFiles(single) => {
                let paths =
                    single.map_or_else(|| self.marked.iter().cloned().collect(), |p| vec![p]);
                self.transfer_notice = Some("Copying…".into());
                return Task::perform(
                    async move { library::transfer::copy(paths) },
                    Message::Copied,
                );
            }
            Message::Copied(result) => match result {
                Ok(Some(paths)) => {
                    self.transfer_notice =
                        Some("Paths copied. File copy needs wl-copy or xclip.".into());
                    return iced::clipboard::write(paths);
                }
                Ok(None) => self.transfer_notice = Some("Copied to clipboard.".into()),
                Err(e) => self.transfer_notice = Some(e),
            },

            Message::SteamArt(value) => self.draft.preferences.steam_art = value,
            Message::EditProfile(id) => {
                if self.page != Page::Games {
                    self.profile_game = Some(id);
                    return self.update(Message::Navigate(Page::Games));
                }
                self.profile_game = (self.profile_game.as_ref() != Some(&id)).then_some(id);
            }
            Message::SetProfile(id, profile) => {
                if let Some(value) = profile {
                    self.draft.preferences.profiles.insert(id, value);
                } else {
                    self.draft.preferences.profiles.remove(&id);
                }
            }
            Message::AutoUpdates(value) => self.draft.preferences.check_updates = value,
            Message::CheckUpdates => {
                if !matches!(
                    self.updates,
                    UpdateState::Checking | UpdateState::Installing | UpdateState::Installed
                ) {
                    self.updates = UpdateState::Checking;
                    let cache = self.paths.cache.clone();
                    return Task::perform(
                        async move { updates::check(&cache) },
                        Message::UpdateResult,
                    );
                }
            }
            Message::ApplyUpdate => {
                if let UpdateState::Available(update) = &self.updates {
                    let update = update.clone();
                    self.updates = UpdateState::Installing;
                    return Task::perform(async move { update.apply() }, Message::UpdateResult);
                }
            }
            Message::UpdateResult(result) => {
                self.updates = result.unwrap_or_else(UpdateState::Failed)
            }
            Message::Quota(value) => {
                self.draft.preferences.storage_gb = value;
                if value == 0 {
                    self.draft.preferences.cleanup = false;
                }
            }
            Message::Cleanup(value) => self.draft.preferences.cleanup = value,
            Message::Storage(folder, result) => {
                if folder == self.draft.clips_directory {
                    self.usage = Some(result);
                }
            }
            Message::Retention(result) => {
                match result {
                    Ok(0) => {}
                    Ok(count) => {
                        self.feedback =
                            Some((format!("Moved {count} older recordings to Trash."), false));
                        if let Some(monitor) = &self.game_monitor {
                            monitor.refresh();
                        }
                        if self.page == Page::Settings {
                            return self.storage();
                        }
                        return self.refresh_library();
                    }
                    Err(error) => self.feedback = Some((error, true)),
                }
                if self.page == Page::Settings {
                    return self.storage();
                }
            }
            Message::ReduceMotion(value) => self.draft.preferences.reduce_motion = value,
            Message::GamingMode(value) => self.draft.preferences.gaming_mode = value,
            Message::HoverEnabled(value) => self.draft.preferences.hover_enabled = value,
            Message::Compact => {
                if let Some(id) = self.window {
                    if !self.presentation.compact {
                        return iced::window::size(id).map(Message::CompactSize);
                    }
                    self.presentation.compact = false;
                    let restore = self
                        .presentation
                        .previous_size
                        .take()
                        .unwrap_or(iced::Size::new(1140., 800.));
                    return Task::batch([
                        iced::window::set_level(id, iced::window::Level::Normal),
                        iced::window::set_min_size(id, Some(iced::Size::new(760., 550.))),
                        iced::window::resize(id, restore),
                        self.load_art(),
                        self.refresh_library(),
                    ]);
                }
            }
            Message::CompactSize(size) => {
                if let Some(id) = self.window
                    && self.editor.is_none()
                    && !self.presentation.compact
                {
                    self.presentation.previous_size = Some(size);
                    self.presentation.compact = true;
                    self.game_art = None;
                    self.release_thumbnails();
                    self.library_generation += 1;
                    self.library_loading = false;
                    self.clips = Vec::new();
                    self.clip_order = Vec::new();
                    return Task::batch([
                        iced::window::maximize(id, false),
                        iced::window::set_min_size(id, Some(iced::Size::new(360., 210.))),
                        iced::window::resize(id, iced::Size::new(378., 210.)),
                        iced::window::set_level(id, iced::window::Level::AlwaysOnTop),
                    ]);
                }
            }
            Message::Scrolled => {
                self.presentation.scrolled = Some(std::time::Instant::now());
                if self.presentation.hover.is_some() {
                    self.presentation.clear();
                }
            }
            Message::Hover(path, enter) => {
                if enter
                    && self.focused
                    && self
                        .presentation
                        .scrolled
                        .is_none_or(|t| t.elapsed().as_millis() > 130)
                    && self.applied.preferences.hover_enabled
                    && !self.applied.preferences.reduce_motion
                    && !self.lean()
                    && self.editor.is_none()
                {
                    self.presentation.clear();
                    self.presentation.hover = Some((path, std::time::Instant::now()));
                } else if self
                    .presentation
                    .hover
                    .as_ref()
                    .is_some_and(|(p, _)| *p == path)
                {
                    self.presentation.clear();
                }
            }
            Message::PreviewFrames(id, frames) => {
                if self.presentation.generation.load(Ordering::Relaxed) == id {
                    if frames.is_empty() {
                        self.presentation.clear();
                    } else {
                        self.presentation.frames = frames;
                    }
                }
            }
            Message::Pulse => {
                let state = &mut self.presentation;
                if state.toast.as_ref().is_some_and(|(t, _, _)| {
                    t.elapsed().as_millis()
                        >= u128::from(self.applied.preferences.overlay_time.ms())
                }) {
                    state.toast = None;
                }
                if !state.frames.is_empty() {
                    if state
                        .last_frame
                        .is_none_or(|t| t.elapsed().as_millis() >= 170)
                    {
                        state.last_frame = Some(std::time::Instant::now());
                        state.frame = (state.frame + 1) % state.frames.len();
                    }
                } else if let Some((path, start)) = &state.hover
                    && !state.requested
                    && start.elapsed().as_millis() >= 360
                {
                    let Some(clip) = self.clips.iter().find(|c| c.path == *path) else {
                        state.clear();
                        return Task::none();
                    };
                    state.requested = true;
                    let path = path.clone();
                    let duration = clip.duration;
                    let cache = self.paths.cache.clone();
                    let token = state.generation.clone();
                    let id = token.load(Ordering::Relaxed);
                    return Task::perform(
                        async move {
                            editor::filmstrip::load_while(&path, &cache, duration, || {
                                token.load(Ordering::Relaxed) == id
                            })
                            .unwrap_or_default()
                        },
                        move |frames| Message::PreviewFrames(id, frames),
                    );
                }
            }
            Message::SetupDevices(result) => {
                if self.setup {
                    self.detection = match result {
                        Ok(info) => Detection::Ready(info),
                        Err(error) => Detection::Unavailable(error),
                    };
                }
            }
            Message::WindowOpened(_) if self.setup => {}
            Message::CloseRequested(_) if self.setup => return iced::exit(),
            Message::WindowOpened(id) => {
                if self.window == Some(id) && matches!(self.page, Page::Library | Page::Home) {
                    return Task::batch([self.refresh_library(), self.load_art()]);
                }
            }
            Message::CloseRequested(id) => {
                if self.window == Some(id) {
                    if self.applied.preferences.background
                        || self.applied.preferences.minimize_to_tray
                    {
                        self.focused = false;
                        self.window = None;
                        self.game_art = None;
                        self.presentation.toast = None;
                        self.presentation.compact = false;
                        self.presentation.previous_size = None;
                        self.discord_cancel.store(true, Ordering::Release);
                        self.close_player();
                        self.editor = None;
                        self.editor_generation.fetch_add(1, Ordering::AcqRel);
                        self.release_thumbnails();
                        self.library_generation += 1;
                        self.library_loading = false;
                        self.marked.clear();
                        self.clips = Vec::new();
                        self.clip_order = Vec::new();
                        self.game_filters.truncate(2);
                        self.page = Page::Home;
                        // Let Iced drop the window surfaces before returning cached
                        // allocator pages to Linux on a task worker.
                        return iced::window::close(id).chain(
                            Task::perform(async { crate::release_unused_pages() }, |()| ())
                                .discard(),
                        );
                    }
                    return iced::exit();
                }
            }
            Message::QuitApp => return iced::exit(),
            Message::Tray(generation, event) if generation == self.tray_generation => match event {
                desktop::TrayEvent::Ready => self.tray_status = "System tray available".into(),
                desktop::TrayEvent::Open => return self.open_window(),
                desktop::TrayEvent::Quit => return iced::exit(),
                desktop::TrayEvent::Unavailable(error) => self.tray_status = error,
            },
            Message::Tray(_, _) => {}
            Message::Navigate(page) => {
                if self.page != page {
                    self.presentation.scrolled = None;
                    self.presentation.entered = Some(std::time::Instant::now());
                    self.library_error = None;
                    self.library_generation += 1;
                    self.library_loading = false;
                    self.release_thumbnails();
                    self.marked.clear();
                    self.transfer_notice = None;
                    self.clips.clear();
                    self.clip_order.clear();
                    self.selected_clip = None;
                    self.confirm_delete = false;
                    self.close_player();
                    self.editor = None;
                    self.editor_generation.fetch_add(1, Ordering::AcqRel);
                }
                self.page = page;
                let scroll = iced::widget::operation::snap_to(
                    ui::PAGE_SCROLL,
                    iced::widget::operation::RelativeOffset::START,
                );
                if page == Page::Settings {
                    let cache = self.paths.cache.clone();
                    return Task::batch([
                        scroll,
                        self.storage(),
                        Task::perform(
                            async move { crate::recorder::last_report(&cache) },
                            Message::Diagnostics,
                        ),
                    ]);
                }
                return if matches!(page, Page::Home | Page::Library) {
                    Task::batch([scroll, self.refresh_library()])
                } else {
                    scroll
                };
            }
            Message::ProbeRecorder => {
                if let Some(controller) = &self.controller {
                    match controller.probe() {
                        Ok(()) => self.detection = Detection::Checking,
                        Err(error) => self.replay_notice = Some((error, true)),
                    }
                }
            }
            Message::ToggleLongRecording => self.action(Action::LongToggle),
            Message::RetryReplay => self.action(Action::Start),
            Message::SaveReplay => self.action(Action::Save),
            Message::Recorder(event) => {
                if matches!(&event, Event::OpenWindow) {
                    return self.open_window();
                }
                if matches!(&event, Event::Quit) {
                    return iced::exit();
                }
                let saved = matches!(&event, Event::Saved(Ok(_)) | Event::LongSaved(Ok(_)));
                self.recorder_event(event);
                if !saved && self.presentation.deferred {
                    return self.resume_scans();
                }
                if saved && let Some(monitor) = &self.game_monitor {
                    monitor.refresh();
                }
                if saved && let Some(path) = self.last_clip.clone() {
                    let data = self.paths.data.clone();
                    let prefs = &self.applied.preferences;
                    let limit = if prefs.cleanup
                        && path.parent()
                            == Some(std::path::Path::new(&self.applied.clips_directory))
                    {
                        u64::from(prefs.storage_gb) * 1_000_000_000
                    } else {
                        0
                    };
                    let retention = Task::perform(
                        async move { library::storage::saved(&data, &path, limit) },
                        Message::Retention,
                    );
                    if !self.focused || (self.lean() && self.page == Page::Home) {
                        self.presentation.deferred = true;
                        return retention;
                    }
                    return Task::batch([retention, self.refresh_library()]);
                }
            }
            Message::EnableGlobalShortcuts => return self.start_global_shortcuts(),
            Message::GlobalShortcut(generation, event) if generation == self.portal_generation => {
                match event {
                    hotkeys::GlobalEvent::Bound(label) => {
                        self.global_shortcuts = true;
                        self.shortcut_status = format!("Global shortcuts active: {label}");
                    }
                    hotkeys::GlobalEvent::Action(action) => self.action(action),
                    hotkeys::GlobalEvent::Error(error) => {
                        self.global_shortcuts = false;
                        self.shortcut_status = error;
                    }
                }
            }
            Message::GlobalShortcut(_, _) => {}
            Message::OutputDevice(device) => self.draft.recording.output_device = device,
            Message::InputDevice(device) => self.draft.recording.input_device = device,
            Message::RefreshLibrary => return self.refresh_library(),
            Message::LibraryLoaded(generation, result) if generation == self.library_generation => {
                self.library_loading = false;
                match result {
                    Ok(clips) => {
                        self.replace_clips(clips);
                        if self.page == Page::Library {
                            self.update_filters();
                        }
                        return self.refresh_thumbnails();
                    }
                    Err(error) => self.library_error = Some(error),
                }
            }
            Message::LibraryLoaded(_, _) => {}
            Message::ConnectDiscord => {
                if !self.discord_connecting && !self.discord_saving {
                    self.discord_connecting = true;
                    self.discord_notice =
                        Some(("Authorize MangoClips in your browser.".into(), false));
                    self.discord_cancel.store(false, Ordering::Release);
                    let cancel = self.discord_cancel.clone();
                    let data = self.paths.data.clone();
                    return Task::perform(
                        async move { discord::connect(&data, &cancel) },
                        Message::DiscordConnected,
                    );
                }
            }
            Message::CancelDiscord => {
                self.discord_cancel.store(true, Ordering::Release);
            }
            Message::DiscordConnected(result) => {
                self.discord_connecting = false;
                match result {
                    Ok(profile) => {
                        self.discord_profile = Some(profile);
                        self.discord_notice = Some(("Discord profile linked.".into(), false));
                    }
                    Err(error) => self.discord_notice = Some((error, true)),
                }
            }
            Message::DisconnectDiscord => {
                if !self.discord_saving && !self.discord_connecting {
                    self.discord_saving = true;
                    let data = self.paths.data.clone();
                    return Task::perform(
                        async move {
                            discord::save_presence(&data, false)?;
                            discord::disconnect(&data)
                        },
                        Message::DiscordDisconnected,
                    );
                }
            }
            Message::DiscordDisconnected(result) => {
                self.discord_saving = false;
                match result {
                    Ok(()) => {
                        self.discord_profile = None;
                        self.discord_presence = false;
                        if let Some(monitor) = &self.game_monitor {
                            monitor.presence(false);
                        }
                        self.discord_notice = Some(("Discord profile disconnected.".into(), false));
                    }
                    Err(error) => self.discord_notice = Some((error, true)),
                }
            }
            Message::DiscordPresence(value) => {
                if !self.discord_saving {
                    self.discord_saving = true;
                    let data = self.paths.data.clone();
                    return Task::perform(
                        async move { discord::save_presence(&data, value) },
                        move |result| Message::DiscordPresenceSaved(value, result),
                    );
                }
            }
            Message::DiscordPresenceSaved(value, result) => {
                self.discord_saving = false;
                match result {
                    Ok(()) => {
                        self.discord_presence = value;
                        if let Some(monitor) = &self.game_monitor {
                            monitor.presence(value);
                        }
                    }
                    Err(error) => self.discord_notice = Some((error, true)),
                }
            }
            Message::GameSnapshot(snapshot) => {
                let changed = self.games.primary().map(|game| &game.id)
                    != snapshot.primary().map(|game| &game.id);
                let stats_changed = !Arc::ptr_eq(&self.games.stats, &snapshot.stats);
                self.games = snapshot;
                if changed && !self.voice.manual() {
                    self.voice.stop();
                    self.voice.failed = false;
                    self.voice.status = None;
                }
                if changed && self.lean() {
                    self.presentation.clear();
                }
                if stats_changed && self.page == Page::Library {
                    self.update_filters();
                }
                if changed {
                    self.presentation.entered =
                        (self.focused && self.page == Page::Home).then(std::time::Instant::now);
                    if let Some(controller) = &self.controller {
                        let prefs = &self.applied.preferences;
                        if prefs.notifications
                            && prefs.game_alerts
                            && let Some(game) = self.games.primary()
                        {
                            let selected = &self.applied.recording.source;
                            let display = match &self.detection {
                                Detection::Ready(info) => {
                                    info.source(selected).map(|s| s.name.clone())
                                }
                                _ => None,
                            }
                            .unwrap_or_else(|| selected.clone());
                            crate::hud::status(
                                crate::hud::Options::new(prefs, &self.paths.cache),
                                "Game detected",
                                game.name.clone(),
                                display,
                            );
                        }
                        controller.game_changed();
                    }
                    self.game_art = None;
                    if self.visible() && !self.presentation.compact {
                        return Task::batch([self.load_art(), self.resume_scans()]);
                    }
                }
            }
            Message::GameArtwork(id, image) => {
                if self.visible()
                    && !self.presentation.compact
                    && self.games.primary().is_some_and(|game| game.id == id)
                {
                    self.game_art = image;
                }
            }
            Message::RefreshGames => {
                if let Some(monitor) = &self.game_monitor {
                    monitor.reload_catalog();
                }
            }
            Message::NativeGameName(value) => self.native_game_name = value,
            Message::AddNativeGame => {
                if !self.adding_game {
                    self.adding_game = true;
                    let data = self.paths.data.clone();
                    let name = self.native_game_name.clone();
                    return Task::perform(
                        async move { games::add_native_game(&data, &name) },
                        Message::NativeGameAdded,
                    );
                }
            }
            Message::NativeGameAdded(result) => {
                self.adding_game = false;
                match result {
                    Ok(Some(game)) => {
                        self.native_game_name.clear();
                        self.feedback =
                            Some((format!("{} added for detection.", game.name), false));
                        if let Some(monitor) = &self.game_monitor {
                            monitor.reload_catalog();
                        }
                    }
                    Ok(None) => {}
                    Err(error) => self.feedback = Some((error, true)),
                }
            }
            Message::GameFilter(value) => {
                self.marked.clear();
                self.game_filter = value;
                self.library_page = 0;
                if self.page != Page::Library {
                    return self.update(Message::Navigate(Page::Library));
                }
                return self.refresh_thumbnails();
            }
            Message::AssignClipGame(value) => {
                if let Some(path) = self.selected_clip.clone() {
                    let data = self.paths.data.clone();
                    let game = match value {
                        ui::GameFilter::Game(game) => Some(game),
                        _ => None,
                    };
                    return Task::perform(
                        async move { library::assign_game(&data, &path, game.as_ref()) },
                        Message::LibraryChanged,
                    );
                }
            }
            Message::LibraryPage(page) => {
                self.library_page = page;
                return Task::batch([
                    self.load_page(),
                    iced::widget::operation::snap_to(
                        ui::PAGE_SCROLL,
                        iced::widget::operation::RelativeOffset::START,
                    ),
                ]);
            }
            Message::ThumbnailsLoaded(generation, frames) => {
                if generation == self.thumb_generation.load(Ordering::Acquire) {
                    self.thumbnails_loading = false;
                    for (path, frame) in frames {
                        if let Some(&i) = self
                            .visible_indices
                            .iter()
                            .find(|&&i| self.clips[i].path == path)
                        {
                            self.clips[i].thumbnail = Some(frame);
                        }
                    }
                }
            }
            Message::LibrarySearch(value) => {
                self.marked.clear();
                self.library_search = value;
                self.library_page = 0;
                return self.refresh_thumbnails();
            }
            Message::LibrarySort(value) => {
                self.library_sort = value;
                self.library_page = 0;
                return self.refresh_thumbnails();
            }
            Message::FavoritesOnly(value) => {
                self.marked.clear();
                self.favorites_only = value;
                self.library_page = 0;
                return self.refresh_thumbnails();
            }
            Message::SelectClip(path) => {
                self.change_clip(path);
                return iced::widget::operation::snap_to(
                    ui::PAGE_SCROLL,
                    iced::widget::operation::RelativeOffset::START,
                );
            }
            Message::DismissClip => {
                self.selected_clip = None;
                self.confirm_delete = false;
            }
            Message::PlayClip(path) => {
                self.presentation.toast = None;
                let clip = self.clips.iter().find(|clip| clip.path == path);
                let mut editor =
                    editor::Editor::new(path.clone(), clip.map_or(0.0, |clip| clip.duration));
                self.player_volume = clip
                    .and_then(|clip| clip.edits.as_ref())
                    .map_or(100, |settings| editor.restore(settings));
                let position = editor.start;
                editor.position = position;
                self.selected_clip = None;
                self.confirm_delete = false;
                self.library_error = None;
                self.export_notice = None;
                self.editor_generation.fetch_add(1, Ordering::AcqRel);
                self.editor = Some(editor);
                self.release_thumbnails();
                return Task::batch([self.start_player(path, position), self.load_filmstrip()]);
            }
            Message::CloseEditor => return self.close_editor(),
            Message::ToggleExpandedPreview => {
                if let Some(editor) = &mut self.editor {
                    editor.expanded_preview = !editor.expanded_preview;
                }
            }
            Message::AudioAnalyzed(generation, result) => {
                if generation == self.editor_generation.load(Ordering::Acquire)
                    && let Some(ed) = self.editor.as_mut()
                {
                    ed.analyzing = false;
                    ed.audio = Some(result);
                }
            }
            Message::EditorWindow(zoom, pan) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.window(zoom, pan);
                    return self.load_filmstrip();
                }
            }
            Message::FinishChange => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.finish_change();
                }
            }
            Message::EditorPanel => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.export_panel = !ed.export_panel;
                    ed.finish_change();
                }
            }
            Message::EditorUndo => {
                if let Some(ed) = self.editor.as_mut() {
                    let mix = ed.mix;
                    let framing = ed.framing;
                    if let Some(volume) = ed.undo() {
                        self.player_volume = volume;
                        self.export_notice = None;
                        if let Some(player) = &self.player {
                            player.control(player::Control::Volume(volume));
                            if framing != ed.framing {
                                player.control(player::Control::Portrait(
                                    ed.framing == editor::Framing::Portrait,
                                ));
                            }
                            if mix != ed.mix {
                                player.control(player::Control::Mix(ed.mix));
                            }
                        }
                    }
                }
            }
            Message::Framing(value) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.framing = value;
                    if let Some(player) = &self.player {
                        player.control(player::Control::Portrait(
                            value == editor::Framing::Portrait,
                        ));
                    }
                    if value == editor::Framing::Portrait {
                        ed.mode = editor::ExportMode::Exact;
                    }
                }
            }
            Message::Mix(enabled) => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.mix = enabled.then_some([100, 100]);
                    if enabled {
                        ed.mode = editor::ExportMode::Exact;
                    }
                    if let Some(player) = &self.player {
                        player.control(player::Control::Mix(ed.mix));
                    }
                }
            }
            Message::TrackVolume(index, v) => {
                if let Some(level) = self
                    .editor
                    .as_mut()
                    .and_then(|e| e.mix.as_mut())
                    .and_then(|m| m.get_mut(index))
                {
                    *level = v.min(100);
                }
            }
            Message::ApplyMix => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.finish_change();
                    if let Some(player) = &self.player {
                        player.control(player::Control::Mix(ed.mix));
                    }
                }
            }
            Message::FilmstripLoaded(generation, id, result) => {
                if generation == self.editor_generation.load(Ordering::Acquire)
                    && let Some(editor) = &mut self.editor
                    && editor.strip_id.load(Ordering::Acquire) == id
                {
                    editor.filmstrip = match result {
                        Ok(frames) => editor::filmstrip::Filmstrip::Ready(frames),
                        Err(error) => editor::filmstrip::Filmstrip::Failed(error),
                    };
                }
            }
            Message::EditorPlay => {
                if self.player_active() {
                    if let Some(player) = &self.player {
                        player.control(player::Control::TogglePause);
                    }
                    self.playing = !self.playing;
                } else if let Some(editor) = &self.editor {
                    let position = if editor.position >= editor.duration - 0.1 {
                        editor.start
                    } else {
                        editor.position
                    };
                    return self.start_player(editor.source.clone(), position);
                }
            }
            Message::EditorScrub(position) => {
                if let Some(editor) = &mut self.editor {
                    editor.position = position.clamp(0.0, editor.duration);
                    editor.scrubbing = true;
                }
            }
            Message::EditorSeek => {
                if let Some(editor) = &mut self.editor {
                    editor.scrubbing = false;
                    if let Some(player) = &self.player {
                        player.control(player::Control::SeekAbsolute(editor.position));
                    } else {
                        let path = editor.source.clone();
                        let position = editor.position;
                        return self.start_player(path, position);
                    }
                }
            }
            Message::EditorStart(position) => {
                if let Some(editor) = &mut self.editor {
                    editor.set_start(position);
                }
            }
            Message::EditorEnd(position) => {
                if let Some(editor) = &mut self.editor {
                    editor.set_end(position);
                }
            }
            Message::ResetTrim => {
                if let Some(editor) = &mut self.editor {
                    editor.start = 0.0;
                    editor.end = editor.duration;
                }
            }
            Message::ExportMode(mode) => {
                if let Some(editor) = &mut self.editor {
                    if mode == editor::ExportMode::Fast && editor.needs_exact(self.player_volume) {
                        self.export_notice = Some((
                            "Restore original framing, volume and tracks for a fast cut.".into(),
                            true,
                        ));
                    } else {
                        editor.mode = mode;
                        self.export_notice = None;
                    }
                }
            }
            Message::ExportQuality(quality) => {
                if let Some(editor) = &mut self.editor {
                    editor.quality = quality;
                }
            }
            Message::ExportName(name) => {
                if let Some(editor) = &mut self.editor {
                    editor.name = name;
                }
            }
            Message::SaveEdits => {
                if !self.saving_edits
                    && let Some(editor) = &self.editor
                {
                    match editor.request(self.player_volume).validate() {
                        Ok(()) => {
                            self.saving_edits = true;
                            self.export_notice = None;
                            let settings = editor.edit_settings(self.player_volume);
                            let source = editor.source.clone();
                            let data = self.paths.data.clone();
                            return Task::perform(
                                async move {
                                    let result = library::save_edits(&data, &source, &settings);
                                    (source, settings, result)
                                },
                                |(source, settings, result)| {
                                    Message::EditsSaved(source, settings, result)
                                },
                            );
                        }
                        Err(error) => self.export_notice = Some((error, true)),
                    }
                }
            }
            Message::EditsSaved(source, settings, result) => {
                self.saving_edits = false;
                match result {
                    Ok(()) => {
                        if let Some(clip) = self.clips.iter_mut().find(|clip| clip.path == source) {
                            clip.edits = Some(settings);
                        }
                        self.export_notice = Some((
                            "Edits saved. You can reopen this clip to continue editing.".into(),
                            false,
                        ));
                    }
                    Err(error) => self.export_notice = Some((error, true)),
                }
            }
            Message::SaveClip | Message::ExportClip => {
                let save = matches!(message, Message::SaveClip);
                if !self.exporting
                    && let Some(editor) = &self.editor
                {
                    let request = editor.request(self.player_volume);
                    let game = self
                        .clips
                        .iter()
                        .find(|clip| clip.path == editor.source)
                        .and_then(|clip| clip.game.clone());
                    let data = self.paths.data.clone();
                    match request.validate() {
                        Ok(()) => {
                            self.exporting = true;
                            self.export_notice = None;
                            return Task::perform(
                                async move {
                                    if save {
                                        editor::export(request).map(|path| {
                                            if let Some(game) = game && let Err(error) = library::assign_game(&data, &path, Some(&game)) { tracing::warn!(%error, "Could not assign game to edited clip"); }
                                            Some(path)
                                        })
                                    } else {
                                        editor::export_with_picker(request)
                                    }
                                },
                                move |result| Message::ExportFinished(save, result),
                            );
                        }
                        Err(error) => self.export_notice = Some((error, true)),
                    }
                }
            }
            Message::ExportFinished(save, result) => {
                self.exporting = false;
                match result {
                    Ok(Some(path)) => {
                        if let Some(monitor) = &self.game_monitor {
                            monitor.refresh();
                        }
                        self.export_notice = Some((
                            if save {
                                format!(
                                    "Clip saved to Library: {}",
                                    path.file_name()
                                        .unwrap_or(path.as_os_str())
                                        .to_string_lossy()
                                )
                            } else {
                                format!("Exported: {}", path.display())
                            },
                            false,
                        ));
                        return self.refresh_library();
                    }
                    Ok(None) => {}
                    Err(error) => self.export_notice = Some((error, true)),
                }
            }
            Message::Playback(generation, event) if generation == self.player_generation => {
                match event {
                    player::Event::Frame(frame) => self.player_frame = Some(frame),
                    player::Event::Position(position) => {
                        if let Some(editor) = &mut self.editor
                            && !editor.scrubbing
                        {
                            editor.position = position.clamp(0.0, editor.duration);
                        }
                    }
                    player::Event::Duration(duration) => {
                        if let Some(editor) = &mut self.editor {
                            editor.set_duration(duration);
                        }
                        return self.load_filmstrip();
                    }
                    player::Event::End => {
                        self.player.take();
                        self.playing = false;
                        if let Some(editor) = &mut self.editor
                            && !editor.scrubbing
                        {
                            editor.position = editor.duration;
                        }
                    }
                    player::Event::Error(error) => {
                        self.library_error = Some(error);
                        self.close_player();
                    }
                }
            }
            Message::Playback(_, _) => {}
            Message::PlayerControl(control) => match control {
                player::Control::Close => return self.close_editor(),
                player::Control::Volume(volume) => {
                    self.player_volume = volume;
                    if volume != 100
                        && let Some(editor) = &mut self.editor
                    {
                        editor.mode = editor::ExportMode::Exact;
                    }
                    if let Some(player) = &self.player {
                        player.control(control);
                    }
                }
                _ => {
                    if let Some(player) = &self.player {
                        player.control(control);
                        if matches!(control, player::Control::TogglePause) {
                            self.playing = !self.playing;
                        }
                    }
                }
            },
            Message::OpenClip(path) => {
                return Task::perform(
                    async move {
                        Command::new("xdg-open")
                            .arg(path)
                            .status()
                            .map_err(|e| e.to_string())
                            .and_then(|s| {
                                if s.success() {
                                    Ok(())
                                } else {
                                    Err("Cannot open clip.".into())
                                }
                            })
                    },
                    Message::FolderOpened,
                );
            }
            Message::FavoriteClip(path, value) => {
                let data = self.paths.data.clone();
                return Task::perform(
                    async move { library::favorite(&data, &path, value) },
                    Message::LibraryChanged,
                );
            }
            Message::RenameText(value) => self.rename_text = value,
            Message::RenameClip => {
                if let Some(path) = self.selected_clip.take() {
                    self.close_player();
                    let data = self.paths.data.clone();
                    let name = self.rename_text.clone();
                    return Task::perform(
                        async move { library::rename(&data, &path, &name) },
                        Message::LibraryChanged,
                    );
                }
            }
            Message::ConfirmDelete => self.confirm_delete = true,
            Message::CancelDelete => self.confirm_delete = false,
            Message::DeleteClip => {
                if self.confirm_delete
                    && let Some(path) = self.selected_clip.take()
                {
                    self.confirm_delete = false;
                    self.close_player();
                    let data = self.paths.data.clone();
                    return Task::perform(
                        async move { library::delete(&data, &path) },
                        Message::LibraryChanged,
                    );
                }
            }
            Message::ImportClip => {
                let folder = PathBuf::from(&self.applied.clips_directory);
                return Task::perform(
                    async move { library::import(&folder) },
                    Message::LibraryChanged,
                );
            }
            Message::LibraryChanged(result) => match result {
                Ok(()) => {
                    if let Some(monitor) = &self.game_monitor {
                        monitor.refresh();
                    }
                    return self.refresh_library();
                }
                Err(error) => self.library_error = Some(error),
            },
            Message::Shortcut(pressed) => {
                if pressed.eq_ignore_ascii_case("Ctrl+z") && self.editor.is_some() {
                    return self.update(Message::EditorUndo);
                }
                if pressed.eq_ignore_ascii_case("Ctrl+s") && self.editor.is_some() {
                    return self.update(Message::SaveEdits);
                }
                if pressed == "Escape" && self.editor.is_some() {
                    return self.close_editor();
                }
                if let Some(action) = hotkeys::local_action(
                    &self.applied.preferences,
                    &pressed,
                    self.global_shortcuts,
                ) {
                    self.action(action);
                }
            }
            Message::CopyShortcutCommand(action) => match desktop::shortcut_command() {
                Ok(path) => {
                    self.feedback = Some((
                        "Command copied. Assign it in your desktop shortcut settings.".into(),
                        false,
                    ));
                    return iced::clipboard::write(format!("{path} {}", action.name()));
                }
                Err(error) => self.feedback = Some((error.to_string(), true)),
            },
            Message::OpenClipFolder => {
                let folder = (self.page != Page::Library)
                    .then_some(self.last_clip.as_ref())
                    .flatten()
                    .and_then(|path| path.parent())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(&self.effective_config().clips_directory));
                return Task::perform(
                    async move {
                        let status = Command::new("xdg-open")
                            .arg(folder)
                            .status()
                            .map_err(|error| error.to_string())?;
                        if status.success() {
                            Ok(())
                        } else {
                            Err("The clip folder could not be opened.".into())
                        }
                    },
                    Message::FolderOpened,
                );
            }
            Message::FolderOpened(result) => {
                if let Err(error) = result {
                    self.replay_notice = Some((error, true));
                }
            }
            Message::ToggleAdvancedRecording => self.advanced_recording = !self.advanced_recording,
            Message::ToggleAdvancedSettings => self.advanced_settings = !self.advanced_settings,
            Message::CaptureSource(value) => self.draft.recording.source = value,
            Message::ReplayLength(value) => self.draft.recording.replay_seconds = value,
            Message::Resolution(value) => self.draft.recording.resolution = value,
            Message::FrameRate(value) => self.draft.recording.fps = value,
            Message::Codec(value) => self.draft.recording.codec = value,
            Message::Quality(value) => self.draft.recording.quality = value,
            Message::MicVolume(value) => self.draft.recording.mic_volume = value,
            Message::SystemVolume(value) => self.draft.recording.system_volume = value,
            Message::SystemAudio(value) => self.draft.recording.system_audio = value,
            Message::Microphone(value) => self.draft.recording.microphone = value,
            Message::SeparateTracks(value) => self.draft.recording.separate_audio_tracks = value,
            Message::ClipDirectory(value) => {
                self.usage = None;
                self.draft.clips_directory = value;
                self.draft.preferences.cleanup = false;
            }
            Message::SaveHotkey(value) => self.draft.preferences.save_hotkey = value,
            Message::LongHotkey(value) => self.draft.preferences.long_hotkey = value,
            Message::AutoReplay(value) => self.draft.preferences.auto_replay = value,
            Message::RecordingSounds(value) => self.draft.preferences.recording_sounds = value,
            Message::Notifications(value) => self.draft.preferences.notifications = value,
            Message::Background(value) => self.draft.preferences.background = value,
            Message::Autostart(value) => self.draft.preferences.autostart = value,
            Message::MinimizeToTray(value) => self.draft.preferences.minimize_to_tray = value,
            Message::RestoreDefaults => {
                self.voice.stop();
                self.voice.status = None;
                self.voice.failed = false;
                self.draft = Config::defaults(&self.paths);
                self.usage = None;
                self.feedback = Some(("Defaults restored. Save to apply them.".into(), false));
            }
            Message::Discard => {
                self.voice.stop();
                self.voice.status = None;
                self.voice.failed = false;
                self.draft = self.applied.clone();
                self.feedback = None;
                if self.page == Page::Settings {
                    return self.storage();
                }
            }
            Message::Save => return self.save_preferences(),
            Message::Saved(snapshot, Ok(())) => {
                self.saving = false;
                let desktop_changed = self.applied.preferences.background
                    != snapshot.preferences.background
                    || self.applied.preferences.minimize_to_tray
                        != snapshot.preferences.minimize_to_tray;
                let shortcut_changed = self.applied.preferences.save_hotkey
                    != snapshot.preferences.save_hotkey
                    || self.applied.preferences.long_hotkey != snapshot.preferences.long_hotkey;
                let reload_art =
                    self.applied.preferences.steam_art != snapshot.preferences.steam_art;
                if self.applied.preferences.sensitivity != snapshot.preferences.sensitivity
                    || self.applied.preferences.voice_enabled != snapshot.preferences.voice_enabled
                    || self.applied.preferences.voice_profile != snapshot.preferences.voice_profile
                    || self.applied.recording.input_device != snapshot.recording.input_device
                {
                    self.voice.stop();
                    self.voice.status = None;
                    self.voice.failed = false;
                }
                self.saved = Some(snapshot.clone());
                self.applied = snapshot;
                if self.applied.preferences.reduce_motion
                    || !self.applied.preferences.hover_enabled
                    || self.lean()
                {
                    self.presentation.clear();
                }
                if self.setup {
                    self.setup = false;
                    self.presentation.entered = Some(std::time::Instant::now());
                    return Task::batch([self.start_services(), self.refresh_library()]);
                }
                self.feedback = Some(("Settings saved.".into(), false));
                if let Some(controller) = &self.controller
                    && let Err(error) = controller.configure(self.applied.clone())
                {
                    self.replay_notice = Some((error, true));
                }
                if let Err(error) = desktop::install(&self.paths, &self.applied.preferences) {
                    self.feedback = Some((
                        format!("Settings saved; desktop integration: {error}"),
                        true,
                    ));
                }
                let shortcut_task = if shortcut_changed {
                    self.start_global_shortcuts()
                } else {
                    Task::none()
                };
                let tray_task = if desktop_changed {
                    self.configure_tray()
                } else {
                    Task::none()
                };
                return Task::batch([
                    shortcut_task,
                    tray_task,
                    self.storage(),
                    self.resume_scans(),
                    if reload_art {
                        self.load_art()
                    } else {
                        Task::none()
                    },
                ]);
            }
            Message::Saved(_, Err(error)) => {
                self.saving = false;
                tracing::warn!(%error, "Could not save settings");
                self.feedback = Some((format!("Could not save settings: {error}"), true));
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        ui::view(self)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.editor_generation.fetch_add(1, Ordering::AcqRel);
        self.thumb_generation.fetch_add(1, Ordering::AcqRel);
        self.presentation.clear();
        self.voice.stop();
        self.discord_cancel.store(true, Ordering::Release);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use iced::{
        Font, Pixels, Rectangle, Size,
        advanced::{
            Layout, layout, mouse,
            renderer::{self, Headless},
            widget::Tree,
        },
    };

    #[test]
    fn setup_is_private_until_saved_and_existing_profiles_skip_it() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path();
        let paths = Paths {
            config: root.join("config.json"),
            data: root.join("data"),
            cache: root.join("cache"),
            clips: root.join("clips"),
            runtime: root.join("run"),
        };
        let mut app = App::initial(paths.clone(), None, None);
        assert!(app.setup && app.controller.is_none() && app.game_monitor.is_none());
        assert!(!app.draft.recording.microphone && !app.draft.preferences.autostart);
        let _ = app.update(Message::Autostart(true));
        let _ = app.update(Message::ReplayLength(90));
        let _ = app.update(Message::Saved(app.draft.clone(), Err("read only".into())));
        assert!(app.setup && app.feedback.is_some() && app.controller.is_none());
        let _ = app.update(Message::CloseRequested(iced::window::Id::unique()));
        assert!(!paths.config.exists());
        app.draft.save(&paths.config).unwrap();
        let saved = Config::load(&paths.config).unwrap();
        let loaded = App::initial(paths, saved, None);
        assert!(!loaded.setup && loaded.draft.preferences.autostart);
        assert_eq!(loaded.draft.recording.replay_seconds, 90);
    }

    // Deterministic game-like thumbnails for screenshots without reading user footage.
    pub(crate) fn demo_frame(i: usize) -> iced::widget::image::Handle {
        let mut pixels = Vec::with_capacity(256 * 144 * 4);
        let palettes = [
            [251, 125, 94],
            [54, 214, 207],
            [169, 109, 245],
            [236, 77, 142],
        ];
        for y in 0..144 {
            for x in 0..256 {
                let v = y as f32;
                let u = x as f32;
                let offset = i as f32 * 34.;
                let mut color = palettes[i].map(|c| (c as f32 * (0.26 + v / 104.)) as u8);
                if (u - 175. + offset / 2.).powi(2) + (v - 53.).powi(2) < 515. {
                    color = [255, 233, 193]
                }
                for layer in 0..3 {
                    let n = layer as f32;
                    let a = u + offset + n * 57.;
                    if v > 69.
                        + 10. * n
                        + (a / 25.).sin() * 13.
                        + (a / 6.).cos() * 4.
                        + (a / 2.).sin() * 1.5
                    {
                        color = [57 - 19 * layer, 45 - 14 * layer, 103 - 32 * layer];
                    }
                }
                if y >= 91 {
                    let z = v - 91.;
                    let dx = (u - 128. - (z / 15. + offset).sin() * (54. - z) * 0.46).abs();
                    if dx < z * 1.52 {
                        color = [29, 24, 49];
                    }
                    if (dx - z * 1.5).abs() < 0.6 + z * 0.035 || (dx < z * 0.04 && (y / 7) % 2 == 0)
                    {
                        color = palettes[i];
                    }
                }
                pixels.extend_from_slice(&color);
                pixels.push(255);
            }
        }
        iced::widget::image::Handle::from_rgba(256, 144, pixels)
    }

    #[test]
    fn game_voice_requires_saved_consent_and_active_replay() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path();
        let paths = Paths {
            config: root.join("config.json"),
            data: root.join("data"),
            cache: root.join("cache"),
            clips: root.join("clips"),
            runtime: root.join("run"),
        };
        let config = Config::defaults(&paths);
        let mut app = App::initial(paths, Some(config), None);
        assert!(!app.voice_allowed());
        app.draft.preferences.voice_enabled = true;
        app.games.running.push(games::Game {
            id: "test".into(),
            name: "Game".into(),
            platform: "Local".into(),
        });
        app.replay = ReplayState::Running(crate::recorder::ActiveInfo {
            recording: app.draft.recording.clone(),
            source: "DP-1".into(),
            encoder: "H.264".into(),
            output: root.join("clips"),
        });
        assert!(!app.voice_allowed());
        app.applied.preferences.voice_enabled = true;
        app.applied.preferences.voice_profile = vec![vec![[1; 12]; 40]; 3];
        app.draft = app.applied.clone();
        assert!(app.voice_allowed());
        assert!(!app.applied.recording.microphone);
        app.focused = true;
        app.page = Page::Settings;
        assert!(!app.voice_allowed());
        app.focused = false;
        assert!(app.voice_allowed());
        app.draft.preferences.voice_enabled = false;
        assert!(!app.voice_allowed());
        app.draft.preferences.voice_enabled = true;
        app.games.running.clear();
        assert!(!app.voice_allowed());
    }

    #[test]
    fn desktop_layouts_render_offscreen() {
        let sandbox = tempfile::tempdir().unwrap();
        let root = sandbox.path();
        let mut app = App::initial(
            Paths {
                config: root.join("config.json"),
                data: root.join("data"),
                cache: root.join("cache"),
                clips: root.join("clips"),
                runtime: root.join("run"),
            },
            None,
            None,
        );
        app.clips = (0..4)
            .map(|i| library::Clip {
                path: root.join(format!("{i}.mp4")),
                name: format!("Replay 2026-12-21 17-44-0{i}"),
                size: 45000000,
                modified: 1780000000,
                duration: 60.0,
                favorite: i == 1,
                edits: None,
                game: None,
                thumbnail: None,
            })
            .collect();
        app.clips[0].thumbnail = Some(iced::widget::image::Handle::from_rgba(2, 2, vec![200; 16]));
        app.clips[1].thumbnail = app.clips[0].thumbnail.clone();
        app.visible_indices = vec![0, 1];
        let mut refreshed = app.clips.clone();
        for clip in &mut refreshed {
            clip.thumbnail = None;
        }
        refreshed[1].size += 1;
        refreshed.swap(0, 2);
        app.replace_clips(refreshed);
        assert!(app.clips[2].thumbnail.is_some());
        assert!(app.clips[1].thumbnail.is_none());
        app.release_thumbnails();
        // Exercise selection invalidation before rendering a new page.
        app.page = Page::Library;
        app.rebuild_order();
        app.visible_indices = app.clip_order.clone();
        let _ = app.update(Message::SelectPage);
        assert_eq!(app.marked.len(), 4);
        let _ = app.update(Message::Mark(app.clips[0].path.clone()));
        assert_eq!(app.marked.len(), 3);
        let _ = app.update(Message::LibrarySearch(String::new()));
        assert!(app.marked.is_empty());
        app.saved = Some(app.draft.clone());
        app.page = Page::Home;
        app.setup = false;
        app.window = Some(iced::window::Id::unique());
        let _ = app.update(Message::Focused(true));
        let _ = app.update(Message::Recorder(Event::LongState(
            LongState::Running,
            None,
        )));
        let _ = app.update(Message::Recorder(Event::Saved(Ok(app.clips[0]
            .path
            .clone()))));
        assert!(app.presentation.deferred && !app.library_loading);
        let _ = app.update(Message::Recorder(Event::LongState(LongState::Off, None)));
        assert!(!app.presentation.deferred && app.library_loading);
        app.library_loading = false;
        let notice = crate::hud::Notice {
            path: app.clips[0].path.clone(),
            game: None,
            display: String::new(),
            long: false,
        };
        app.applied.preferences.notifications = false;
        let _ = app.update(Message::Recorder(Event::Notice(notice.clone())));
        assert!(app.presentation.toast.is_none());
        app.applied.preferences.notifications = true;
        let _ = app.update(Message::Recorder(Event::Notice(notice)));
        assert!(app.presentation.toast.is_some());
        let _ = app.update(Message::Focused(false));
        assert!(app.presentation.toast.is_none());
        let _ = app.update(Message::Recorder(Event::Saved(Ok(app.clips[0]
            .path
            .clone()))));
        assert!(app.presentation.deferred && !app.library_loading);
        let _ = app.update(Message::Focused(true));
        assert!(!app.presentation.deferred && app.library_loading);
        app.library_loading = false;
        app.window = None;
        app.replay_notice = None;
        app.last_clip = None;
        app.long_notice = None;
        app.presentation.toast = None;
        for (i, c) in app.clips.iter_mut().enumerate() {
            c.name = ["Final lap", "Over the ridge", "Night drive", "After sunset"][i].into();
            c.thumbnail = Some(demo_frame(i));
        }
        let animate = std::env::var_os("CLIPFORGE_TEST_MOTION_DIR");
        for (setup, page, w, h) in [
            (true, Page::Home, 760, 550),
            (false, Page::Home, 378, 210),
            (false, Page::Home, 960, 680),
            (false, Page::Home, 1140, 800),
            (false, Page::Home, 760, 550),
            (false, Page::Library, 1140, 800),
            (false, Page::Library, 760, 550),
            (false, Page::Library, 1024, 720),
            (false, Page::Settings, 760, 550),
            (false, Page::Recording, 760, 550),
            (false, Page::Profile, 760, 550),
            (false, Page::Games, 760, 550),
            (false, Page::Library, 1100, 760),
            (false, Page::Library, 762, 550),
            (false, Page::Settings, 990, 720),
        ] {
            if page == Page::Library && w == 1140 {
                app.marked.insert(app.clips[0].path.clone());
                app.library_loading = false;
                app.clip_order = (0..app.clips.len()).collect();
            } else {
                app.marked.clear();
            }
            if page == Page::Games || (page == Page::Home && w == 1140) {
                let game = games::Game {
                    id: "steam:7".into(),
                    name: "Midnight Circuit".into(),
                    platform: "Steam".into(),
                };
                app.profile_game = Some(game.id.clone());
                app.games.running = vec![game.clone()];
                app.games.stats = vec![games::GameStat {
                    game,
                    seconds: 3602,
                    clips: 5,
                }]
                .into();
                app.games.session_seconds = 3682;
            } else {
                app.games = games::Snapshot::default();
            }
            if w == 1024 {
                app.library_sort = "By day".into();
            }
            app.detection = crate::recorder::demo_devices();
            if w == 1140 && page == Page::Home {
                app.replay = ReplayState::Running(crate::recorder::ActiveInfo {
                    recording: app.draft.recording.clone(),
                    source: "DP-1".into(),
                    encoder: "H.264 · NVENC".into(),
                    output: root.join("clips"),
                });
            } else {
                app.replay = ReplayState::Off
            }
            app.setup = setup;
            app.page = page;
            app.presentation.compact = w == 378;
            if w == 1100 || w == 762 {
                let mut e = editor::Editor::new("Midnight Circuit.mp4".into(), 60.);
                e.checkpoint(editor::Change::Single, 100);
                e.set_start(9.);
                e.set_end(47.);
                e.position = 29.;
                e.filmstrip = editor::filmstrip::Filmstrip::Ready(
                    (0..10).map(|i| demo_frame((i / 3) % 4)).collect(),
                );
                e.audio = Some(Ok(editor::audio::Audio {
                    tracks: 2,
                    peaks: (0..4096)
                        .map(|i| {
                            ((i as f32 / 113.).sin().abs() * 150.) as u8 + ((i * 37) % 85) as u8
                        })
                        .collect(),
                }));
                if w == 762 {
                    e.export_panel = true;
                    e.mix = Some([85, 70]);
                    e.framing = editor::Framing::Portrait;
                }
                let mut frame = demo_frame(0);
                if w == 762
                    && let iced::widget::image::Handle::Rgba { pixels, .. } = frame
                {
                    let cropped: Vec<u8> = pixels
                        .as_chunks::<{ 256 * 4 }>()
                        .0
                        .iter()
                        .flat_map(|line| line[87 * 4..168 * 4].iter().copied())
                        .collect();
                    frame = iced::widget::image::Handle::from_rgba(81, 144, cropped);
                }
                app.player_frame = Some(frame);
                app.editor = Some(e);
            } else {
                app.editor = None;
            }
            if w == 990 {
                app.voice.demo_training();
                app.voice.levels =
                    std::array::from_fn(|i| ((i as f32 / 3.).sin().abs() * 80.) as u8);
                app.voice.status = Some("Take 2 of 3 · Say it again.".into());
            }
            if w == 960 || w == 378 {
                app.recorder_event(Event::LongState(LongState::Running, Some("DP-1".into())));
                assert!(app.lean() && app.presentation.started.is_some());
            } else {
                app.recorder_event(Event::LongState(LongState::Off, None));
                assert!(app.presentation.started.is_none());
            }
            app.presentation.toast = (w == 1024 && page == Page::Library).then(|| {
                (
                    std::time::Instant::now() - std::time::Duration::from_secs(1),
                    app.clips[0].path.clone(),
                    false,
                )
            });
            app.rebuild_order();
            let motion = animate.as_ref().filter(|_| w == 1024);
            let frames = if motion.is_some() { 120 } else { 1 };
            for n in 0..frames {
                if motion.is_some() {
                    let t = std::time::Instant::now()
                        - std::time::Duration::from_secs_f32(n as f32 / 30.);
                    app.presentation.entered = Some(t);
                    app.presentation.toast = (24..114).contains(&n).then(|| {
                        (
                            t + std::time::Duration::from_millis(800),
                            app.clips[0].path.clone(),
                            false,
                        )
                    });
                    app.presentation.hover = (12..72).contains(&n).then(|| {
                        (
                            app.clips[1].path.clone(),
                            t + std::time::Duration::from_millis(400),
                        )
                    });
                }
                let size = Size::new(w as f32, h as f32);
                let mut view = app.view();
                let mut tree = Tree::new(view.as_widget());
                let mut renderer = iced::Renderer::new(Font::DEFAULT, Pixels(16.));
                let node = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &layout::Limits::new(Size::ZERO, size),
                );
                assert_eq!(node.size(), size);
                let mut messages = vec![];
                view.as_widget_mut().update(
                    &mut tree,
                    &iced::Event::Window(iced::window::Event::RedrawRequested(
                        iced::time::Instant::now(),
                    )),
                    Layout::new(&node),
                    mouse::Cursor::Unavailable,
                    &renderer,
                    &mut iced::advanced::clipboard::Null,
                    &mut iced::advanced::Shell::new(&mut messages),
                    &Rectangle::with_size(size),
                );
                view.as_widget().draw(
                    &tree,
                    &mut renderer,
                    &crate::theme::mangoclips(),
                    &renderer::Style {
                        text_color: crate::theme::TEXT,
                    },
                    Layout::new(&node),
                    mouse::Cursor::Unavailable,
                    &Rectangle::with_size(size),
                );
                let pixels = renderer.screenshot(Size::new(w, h), 1., crate::theme::BACKGROUND);
                assert_eq!(pixels.len(), w as usize * h as usize * 4);
                if let Some(dir) = motion {
                    std::fs::write(PathBuf::from(dir).join(format!("{n:03}.rgba")), pixels)
                        .unwrap();
                    continue;
                }
                if let Some(dir) = std::env::var_os("CLIPFORGE_TEST_RENDER_DIR") {
                    std::fs::write(
                        PathBuf::from(dir).join(if setup {
                            format!("Setup-{w}x{h}.rgba")
                        } else if app.editor.is_some() {
                            format!("Editor-{w}x{h}.rgba")
                        } else {
                            format!("{page:?}-{w}x{h}.rgba")
                        }),
                        pixels,
                    )
                    .unwrap();
                }
            }
        }
    }
}
