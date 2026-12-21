use crate::config::{Config, Paths};
use crate::message::{Message, Page};
use crate::recorder::{Action, Detection, Event, LongState, Recorder, ReplayState};
use crate::{desktop, discord, editor, games, hotkeys, library, player, ui};
use iced::futures::{StreamExt, stream};
use iced::{Element, Task};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

pub struct App {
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
    editor_generation: u64,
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
        Task::batch([task, global, game_task, tray])
    }

    fn initial(paths: Paths, saved: Option<Config>, feedback: Option<(String, bool)>) -> Self {
        let draft = saved.clone().unwrap_or_else(|| Config::defaults(&paths));
        let applied = draft.clone();
        let discord_profile = discord::load(&paths.data);
        let discord_presence = discord::presence_enabled(&paths.data);
        Self {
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
            editor_generation: 0,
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
        if self.visible()
            && self.applied.preferences.notifications
            && let Event::Saved(Ok(path)) | Event::LongSaved(Ok(path)) = &event
        {
            self.presentation.toast = Some((
                std::time::Instant::now(),
                path.clone(),
                matches!(&event, Event::LongSaved(_)),
            ));
        }
        match event {
            Event::Detection(detection) => self.detection = detection,
            Event::State(state) => {
                if matches!(state, ReplayState::Starting(_) | ReplayState::Running(_)) {
                    self.replay_notice = None;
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
        Task::perform(async move { games::artwork(&game) }, move |image| {
            Message::GameArtwork(id, image)
        })
    }

    fn storage(&mut self) -> Task<Message> {
        let folder = self.draft.clips_directory.clone();
        let path = PathBuf::from(&folder);
        self.usage = None;
        Task::perform(async move { library::storage::usage(&path) }, move |r| {
            Message::Storage(folder, r)
        })
    }

    fn refresh_library(&mut self) -> Task<Message> {
        if self.presentation.compact
            || self.window.is_none()
            || !matches!(self.page, Page::Library | Page::Home)
        {
            return Task::none();
        }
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
        self.player.take();
        self.player_frame = None;
        self.playing = false;
    }

    fn start_player(&mut self, path: PathBuf, position: f64) -> Task<Message> {
        self.close_player();
        let generation = self.player_generation;
        match player::Player::open(path, position, self.player_volume) {
            Ok((player, events)) => {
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
        let generation = self.editor_generation;
        let path = editor.source.clone();
        let duration = editor.duration;
        let cache = self.paths.cache.clone();
        Task::perform(
            async move { editor::filmstrip::load(&path, &cache, duration) },
            move |result| Message::FilmstripLoaded(generation, result),
        )
    }

    fn close_editor(&mut self) -> Task<Message> {
        if let Some(editor) = &mut self.editor
            && editor.expanded_preview
        {
            editor.expanded_preview = false;
            return Task::none();
        }
        self.editor = None;
        self.editor_generation += 1;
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
                include_bytes!("../assets/clipforge-icon.rgba").to_vec(),
                64,
                64,
            )
            .ok(),
            ..Default::default()
        };
        let (id, task) = iced::window::open(settings);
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

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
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
            Message::Hover(path, enter) => {
                if enter
                    && self.applied.preferences.hover_enabled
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
                if state
                    .toast
                    .as_ref()
                    .is_some_and(|(t, _, _)| t.elapsed().as_secs() >= 3)
                {
                    state.toast = None;
                }
                if !state.frames.is_empty() {
                    state.frame = (state.frame + 1) % state.frames.len();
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
                        self.window = None;
                        self.game_art = None;
                        self.presentation.toast = None;
                        self.presentation.compact = false;
                        self.presentation.previous_size = None;
                        self.discord_cancel.store(true, Ordering::Release);
                        self.close_player();
                        self.editor = None;
                        self.editor_generation += 1;
                        self.release_thumbnails();
                        self.library_generation += 1;
                        self.library_loading = false;
                        self.clips = Vec::new();
                        self.clip_order = Vec::new();
                        self.game_filters.truncate(2);
                        self.page = Page::Home;
                        return iced::window::close(id);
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
                    self.library_error = None;
                    self.library_generation += 1;
                    self.library_loading = false;
                    self.release_thumbnails();
                    self.clips.clear();
                    self.clip_order.clear();
                    self.selected_clip = None;
                    self.confirm_delete = false;
                    self.close_player();
                    self.editor = None;
                }
                self.page = page;
                let scroll = iced::widget::operation::snap_to(
                    ui::PAGE_SCROLL,
                    iced::widget::operation::RelativeOffset::START,
                );
                if page == Page::Settings {
                    return Task::batch([scroll, self.storage()]);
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
                        Some(("Authorize ClipForge in your browser.".into(), false));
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
                if changed && self.lean() {
                    self.presentation.clear();
                }
                if stats_changed && self.page == Page::Library {
                    self.update_filters();
                }
                if changed {
                    if let Some(controller) = &self.controller {
                        controller.game_changed();
                    }
                    self.game_art = None;
                    if self.visible() && !self.presentation.compact {
                        return self.load_art();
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
                self.editor_generation += 1;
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
            Message::FilmstripLoaded(generation, result) => {
                if generation == self.editor_generation
                    && let Some(editor) = &mut self.editor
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
                    editor.mode = mode;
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
                self.draft = Config::defaults(&self.paths);
                self.usage = None;
                self.feedback = Some(("Defaults restored. Save to apply them.".into(), false));
            }
            Message::Discard => {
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
                self.saved = Some(snapshot.clone());
                self.applied = snapshot;
                if self.setup {
                    self.setup = false;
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
                return Task::batch([shortcut_task, tray_task, self.storage()]);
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
        self.discord_cancel.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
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
        for (setup, page, w, h) in [
            (true, Page::Home, 760, 550),
            (false, Page::Home, 378, 210),
            (false, Page::Home, 960, 680),
            (false, Page::Home, 1140, 800),
            (false, Page::Home, 760, 550),
            (false, Page::Library, 1140, 800),
            (false, Page::Library, 760, 550),
            (false, Page::Settings, 760, 550),
            (false, Page::Recording, 760, 550),
            (false, Page::Profile, 760, 550),
            (false, Page::Games, 760, 550),
        ] {
            app.setup = setup;
            app.page = page;
            app.presentation.compact = w == 378;
            if w == 960 || w == 378 {
                app.recorder_event(Event::LongState(LongState::Running, Some("DP-1".into())));
                assert!(app.lean() && app.presentation.started.is_some());
            } else {
                app.recorder_event(Event::LongState(LongState::Off, None));
                assert!(app.presentation.started.is_none());
            }
            app.presentation.toast = (w == 1140 && page == Page::Library)
                .then(|| (std::time::Instant::now(), app.clips[0].path.clone(), false));
            app.rebuild_order();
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
                &crate::theme::clipforge(),
                &renderer::Style {
                    text_color: crate::theme::TEXT,
                },
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &Rectangle::with_size(size),
            );
            let pixels = renderer.screenshot(Size::new(w, h), 1., crate::theme::BACKGROUND);
            assert_eq!(pixels.len(), w as usize * h as usize * 4);
            if let Some(dir) = std::env::var_os("CLIPFORGE_TEST_RENDER_DIR") {
                std::fs::write(
                    PathBuf::from(dir).join(if setup {
                        format!("Setup-{w}x{h}.rgba")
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
