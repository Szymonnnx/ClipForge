use super::components::*;
use crate::{app::App, message::Message, recorder::Action, theme};
use iced::widget::{Space, button, column, row, text_input, toggler};
use iced::{Alignment, Element, Fill};

pub fn view(app: &App) -> Element<'_, Message> {
    let preferences = &app.draft.preferences;

    let limit = preferences.storage_gb;
    let mut storage = column![
        section(LIBRARY, "Clip folder"),
        text_input("/home/user/Videos/ClipForge", &app.draft.clips_directory)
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
        storage=storage.push(toggler(preferences.cleanup).label("Move oldest ClipForge recordings to Trash after saving").on_toggle(Message::Cleanup))
            .push(muted("Keeps favorites, imports and the latest recording. Empty Trash manually to reclaim disk space."));
    }
    let mut content = column![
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
                toggler(preferences.recording_sounds)
                    .label("Play recording and clip sounds")
                    .on_toggle(Message::RecordingSounds),
                toggler(preferences.hover_enabled)
                    .label("Animate previews when hovering over clips")
                    .on_toggle(Message::HoverEnabled),
                toggler(preferences.gaming_mode)
                    .label("Gaming mode · pause previews during games and recording")
                    .on_toggle(Message::GamingMode),
                toggler(preferences.notifications)
                    .label("Notify me when a clip is saved")
                    .on_toggle(Message::Notifications),
            ]
            .spacing(10),
        ),
        row![
            button("Quit ClipForge")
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
