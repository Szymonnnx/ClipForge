use super::components::*;
use crate::{app::App, message::Message, recorder::Action, theme};
use iced::widget::{Space, button, column, row, text_input, toggler};
use iced::{Alignment, Element, Fill};

pub fn view(app: &App) -> Element<'_, Message> {
    let preferences = &app.draft.preferences;

    let limit = preferences.storage_gb;
    let mut storage = column![
        section(LIBRARY, "Clip folder"),
        text_input("/home/user/Videos/MangoClips", &app.draft.clips_directory)
            .on_input(Message::ClipDirectory)
            .padding(10)
            .style(theme::input),
        muted(match &app.usage {
            Some(Ok(bytes)) => format!(
                "{:.2} GB of local videos  ·  {}",
                *bytes as f64 / 1e9,
                if limit == 0 {
                    "No limit"
                } else if *bytes > u64::from(limit) * 1_000_000_000 {
                    "Above target"
                } else {
                    "Within target"
                }
            ),
            Some(Err(e)) => e.clone(),
            None => "Usage updates after saving the folder.".into(),
        }),
        choice(
            "Storage target in GB · 0 disables the limit",
            [0u16, 1, 5, 10, 20, 50, 100, 200, 500].as_slice(),
            limit,
            Message::Quota
        )
    ]
    .spacing(10);
    if limit > 0 {
        if let Some(Ok(bytes)) = app.usage {
            storage = storage.push(
                iced::widget::progress_bar(
                    0.0..=1.,
                    (bytes as f32 / 1e9 / f32::from(limit)).min(1.),
                )
                .girth(5),
            );
        }
        storage=storage.push(toggler(preferences.cleanup).label("Move oldest MangoClips recordings to Trash after saving").on_toggle(Message::Cleanup))
            .push(muted("Keeps favorites, imports and the latest recording. Empty Trash manually to reclaim disk space."));
    }
    let mut content = column![
        voice_panel(app),
        save_overlay(app),
        sounds(app),
        updates_panel(app),
        panel(column![title("Last recording session"),muted(app.diagnostics.as_deref().unwrap_or("No session report available.")),muted("Average CPU per core · Sampled peak RAM · NVIDIA VRAM snapshot. A dash means unavailable.").size(12)].spacing(8)),
        panel(storage),
        panel(
            column![
                section(SETTINGS, "Keyboard shortcuts"),
                row![
                    muted("Save a clip"),
                    Space::new().width(Fill),
                    text_input("F8", &preferences.save_hotkey)
                        .on_input(Message::SaveHotkey)
                        .padding(9)
                        .width(132)
                        .style(theme::input),
                ]
                .align_y(Alignment::Center),
                row![
                    muted("Start / stop long recording"),
                    Space::new().width(Fill),
                    text_input("Ctrl+F8", &preferences.long_hotkey)
                        .on_input(Message::LongHotkey)
                        .padding(9)
                        .width(132)
                        .style(theme::input),
                ]
                .align_y(Alignment::Center),
                muted(app.shortcut_status.clone()),
                button("Enable global shortcuts")
                    .padding(10)
                    .style(theme::primary)
                    .on_press(Message::EnableGlobalShortcuts),
                row![
                    button("Copy save command")
                        .padding([8, 12])
                        .style(theme::secondary)
                        .on_press(Message::CopyShortcutCommand(Action::Save)),
                    button("Copy long recording command")
                        .padding([8, 12])
                        .style(theme::secondary)
                        .on_press(Message::CopyShortcutCommand(Action::LongToggle)),
                ]
                .spacing(8),
            ]
            .spacing(10),
        ),
        panel(
            column![
                section(REPLAY, "Capture preferences"),
                toggler(preferences.auto_replay)
                    .label("Automatically enable Instant Replay in games")
                    .on_toggle(Message::AutoReplay),
                toggler(preferences.steam_art).label("Fetch missing Steam covers").on_toggle(Message::SteamArt),
                muted("Sends the current Steam game ID to Steam’s image server. Covers are cached locally."),
                toggler(preferences.hover_enabled)
                    .label("Animate previews when hovering over clips")
                    .on_toggle(Message::HoverEnabled),
                toggler(preferences.reduce_motion).label("Reduce motion").on_toggle(Message::ReduceMotion),
                toggler(preferences.gaming_mode)
                    .label("Gaming mode · pause animations and defer Home scans")
                    .on_toggle(Message::GamingMode),

            ]
            .spacing(10),
        ),
        row![
            button("Quit MangoClips")
                .style(theme::secondary)
                .padding([8, 12])
                .on_press(Message::QuitApp),
            button(if app.advanced_settings {
                "Hide advanced settings"
            } else {
                "Advanced settings"
            })
            .padding([8, 12])
            .style(theme::secondary)
            .on_press(Message::ToggleAdvancedSettings),
            Space::new().width(Fill),
            button("Reset preferences")
                .padding([8, 12])
                .style(theme::secondary)
                .on_press_maybe((!app.saving).then_some(Message::RestoreDefaults)),
        ],
    ]
    .spacing(14)
    .width(Fill);

    if app.advanced_settings {
        content = content
            .push(panel(
                column![
                    title("Desktop integration"),
                    muted(app.tray_status.clone()),
                    toggler(preferences.autostart)
                        .label("Start at login")
                        .on_toggle(Message::Autostart),
                    toggler(preferences.background)
                        .label("Keep running in background")
                        .on_toggle(Message::Background),
                    toggler(preferences.minimize_to_tray)
                        .label("Close to system tray")
                        .on_toggle(Message::MinimizeToTray),
                ]
                .spacing(12),
            ))
            .push(panel(
                column![
                    title("Local information"),
                    muted(format!("Settings: {}", app.paths.config.display())),
                    muted(format!("Data: {}", app.paths.data.display())),
                    muted(format!("Cache: {}", app.paths.cache.display())),
                    muted("Session diagnostics are saved in performance.json in the cache folder."),
                ]
                .spacing(8),
            ));
    }

    content.into()
}

fn updates_panel(app: &App) -> Element<'_, Message> {
    use crate::updates::State;
    let (label, action, info) = match &app.updates {
        State::Idle => (
            "Check now",
            Some(Message::CheckUpdates),
            "Check stable releases on GitHub.".into(),
        ),
        State::Checking => ("Checking…", None, "Contacting GitHub…".into()),
        State::Current => (
            "Check again",
            Some(Message::CheckUpdates),
            "You have the latest version.".into(),
        ),
        State::Available(u) if u.installable() => (
            "Install update",
            Some(Message::ApplyUpdate),
            format!(
                "v{} available. Replaces this executable after verification.",
                u.version
            ),
        ),
        State::Available(u) => (
            "Open release",
            Some(Message::ApplyUpdate),
            format!(
                "v{} available. Update using your installation method.",
                u.version
            ),
        ),
        State::Installing => (
            "Working…",
            None,
            "Keep MangoClips open until this finishes.".into(),
        ),
        State::Installed => (
            "Installed",
            None,
            "Quit and reopen MangoClips to finish updating.".into(),
        ),
        State::Failed(error) => ("Retry", Some(Message::CheckUpdates), error.clone()),
    };
    panel(
        column![
            row![
                column![
                    title(concat!("MangoClips   ·   v", env!("CARGO_PKG_VERSION"))),
                    muted(info)
                ]
                .spacing(5)
                .width(Fill),
                button(label)
                    .padding([10, 14])
                    .style(theme::primary)
                    .on_press_maybe(action)
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            toggler(app.draft.preferences.check_updates)
                .label("Check GitHub at startup · once a day")
                .on_toggle(Message::AutoUpdates)
        ]
        .spacing(14),
    )
    .into()
}

fn save_overlay(app: &App) -> Element<'_, Message> {
    let preferences = &app.draft.preferences;
    let status = match &app.overlay_result {
        Some(Ok(s)) => muted(s).color(theme::SUCCESS),
        Some(Err(e)) => muted(e).color(theme::WARNING),
        None => muted("Test uses sample data. No capture is started."),
    };
    let placement = choice(
        "Outside MangoClips",
        crate::config::Overlay::ALL,
        preferences.overlay,
        Message::Overlay,
    );
    let test = button(if app.testing_overlay {
        "Showing…"
    } else {
        "Test overlay"
    })
    .style(theme::secondary)
    .padding(10)
    .on_press_maybe((!app.testing_overlay).then_some(Message::TestOverlay));
    panel(
        column![
            section(REPLAY, "Mango Overlay"),
            toggler(preferences.notifications)
                .label("Show notifications")
                .on_toggle(Message::Notifications),
            toggler(preferences.game_alerts)
                .label("Game detected")
                .on_toggle_maybe(preferences.notifications.then_some(Message::GameAlerts)),
            toggler(preferences.replay_alerts)
                .label("Instant Replay ready")
                .on_toggle_maybe(preferences.notifications.then_some(Message::ReplayAlerts)),
            row![
                choice(
                    "Size",
                    crate::config::OverlaySize::ALL,
                    preferences.overlay_size,
                    Message::OverlaySize
                ),
                choice(
                    "Duration",
                    crate::config::OverlayTime::ALL,
                    preferences.overlay_time,
                    Message::OverlayTime
                )
            ]
            .spacing(12),
            row![placement, test].align_y(Alignment::End).spacing(12),
            muted(
                "Overlays may appear in recordings. Unsupported desktops use system notifications."
            ),
            status,
        ]
        .spacing(10),
    )
    .into()
}

fn sounds(app: &App) -> Element<'_, Message> {
    let prefs = &app.draft.preferences;
    let mut items = column![
        section(RECORDING, "Sounds"),
        toggler(prefs.recording_sounds)
            .label("Play recording and clip sounds")
            .on_toggle(Message::RecordingSounds),
        muted("Choose a local PCM WAV up to 2.5 seconds. Missing files use the built-in sound.")
    ]
    .spacing(10);
    for (cue, name) in crate::recorder::sound::Cue::ALL {
        let custom = prefs.custom_sounds[cue as usize].as_ref();
        let file = custom
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().chars().take(24).collect::<String>())
            .unwrap_or_else(|| "Built-in".into());
        items = items.push(
            row![
                column![title(name).size(14), muted(file).size(12)].width(Fill),
                button("Play")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::PreviewSound(cue)),
                button("Choose WAV")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::PickSound(cue)),
                button("Reset")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press_maybe(custom.map(|_| Message::ResetSound(cue))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    panel(items).into()
}

fn voice_panel(app: &App) -> Element<'_, Message> {
    let preferences = &app.draft.preferences;
    let trained = crate::voice::valid(&preferences.voice_profile);
    let voice = &app.voice;
    let manual = voice.manual();
    let live = voice.ready;
    let label = if live {
        "MIC ON"
    } else if voice.failed {
        "UNAVAILABLE"
    } else if trained {
        "TRAINED"
    } else {
        "OFF"
    };
    let tint = if live {
        theme::SUCCESS
    } else if voice.failed {
        theme::DANGER
    } else {
        theme::HOVER
    };
    let header = row![
        icon(MIC, 21, Some(tint)),
        title("Voice control"),
        Space::new().width(Fill),
        iced::widget::text(label)
            .size(12)
            .color(tint)
            .font(iced::Font::MONOSPACE)
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut body = column![
        header,
        title("“Mango, clip that”").size(23).color(theme::HOVER),
        muted("Uses the microphone selected in Recording. Only a sound pattern is saved locally. Your clip audio settings stay unchanged."),
    ].spacing(10);

    if manual || live {
        let bars = voice.levels.iter().map(|&v| {
            let color = if v > 92 {
                theme::DANGER
            } else if v > 50 {
                theme::HOVER
            } else {
                theme::SUCCESS
            };
            iced::widget::container(Space::new().height(2. + 0.32 * f32::from(v)))
                .width(Fill)
                .style(move |_| iced::widget::container::Style {
                    background: Some(if v < 3 { theme::BORDER } else { color }.into()),
                    border: iced::border::rounded(3),
                    ..Default::default()
                })
                .into()
        });
        body = body.push(
            iced::widget::Row::with_children(bars)
                .spacing(4)
                .align_y(Alignment::Center)
                .height(36),
        );
    } else {
        body = body.push(
            row![
                choice(
                    "Match sensitivity",
                    crate::config::Sensitivity::ALL,
                    preferences.sensitivity,
                    Message::Sensitivity
                ),
                muted("Use Strict for false triggers or Relaxed for missed commands.").width(Fill)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        );
    }
    if !manual && trained {
        body = body.push(
            toggler(preferences.voice_enabled)
                .label("Listen while Instant Replay is active in a game")
                .on_toggle(Message::VoiceEnabled),
        );
    }
    let status = voice.status.as_deref().unwrap_or(if trained {
        "Test the command here without saving a clip."
    } else {
        "Wait for the prompt, then say it three times. Pause one second between takes."
    });
    body = body.push(iced::widget::text(status).size(14).color(if voice.failed {
        theme::WARNING
    } else {
        theme::TEXT
    }));
    let actions = if manual {
        row![
            button("Stop listening")
                .padding([8, 14])
                .style(theme::stop)
                .on_press(Message::VoiceCancel)
        ]
    } else {
        let mut actions = row![
            button(if trained { "Retrain" } else { "Train with mic" })
                .padding([8, 14])
                .style(if trained {
                    theme::secondary
                } else {
                    theme::primary
                })
                .on_press_maybe((!app.saving).then_some(Message::VoiceTrain))
        ];
        if trained {
            actions = actions
                .push(
                    button("Test with mic")
                        .padding([8, 14])
                        .style(theme::primary)
                        .on_press_maybe((!app.saving).then_some(Message::VoiceTest)),
                )
                .push(Space::new().width(Fill))
                .push(
                    button("Forget")
                        .padding([8, 14])
                        .style(theme::secondary)
                        .on_press_maybe((!app.saving).then_some(Message::VoiceForget)),
                );
        }
        actions
    };
    panel(body.push(actions.spacing(8).align_y(Alignment::Center))).into()
}
