use super::{components::*, timeline::Timeline};
use crate::{
    app::App,
    editor::{Editor, ExportMode, ExportQuality, filmstrip::Filmstrip},
    message::Message,
    player::Control,
    theme,
};
use iced::widget::{Space, button, column, container, image, row, slider, text, text_input};
use iced::{Alignment, ContentFit, Element, Fill};

fn time(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}.{:02}",
        ms / 60000,
        (ms / 1000) % 60,
        (ms / 10) % 100
    )
}

pub fn view<'a>(app: &'a App, editor: &'a Editor) -> Element<'a, Message> {
    let title_text = editor
        .source
        .file_name()
        .unwrap_or(editor.source.as_os_str())
        .to_string_lossy();
    let preview: Element<'_, Message> = if let Some(frame) = &app.player_frame {
        image(frame.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(ContentFit::Contain)
            .into()
    } else {
        container(
            column![
                icon(REPLAY, 40, Some(theme::HOVER)),
                muted(if app.playing {
                    "Loading video…"
                } else {
                    "Video preview"
                })
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .center(Fill)
        .into()
    };
    let preview = container(preview)
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(|_| container::Style {
            background: Some(iced::Color::BLACK.into()),
            border: iced::Border {
                color: theme::BORDER,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });
    let playback = row![
        button(if app.playing { "Pause" } else { "Play" })
            .padding([8, 14])
            .style(theme::primary)
            .on_press(Message::EditorPlay),
        button("-5s")
            .padding(8)
            .style(theme::secondary)
            .on_press_maybe(
                app.player_active()
                    .then_some(Message::PlayerControl(Control::Seek(-5.0)))
            ),
        button("+5s")
            .padding(8)
            .style(theme::secondary)
            .on_press_maybe(
                app.player_active()
                    .then_some(Message::PlayerControl(Control::Seek(5.0)))
            ),
        text(time(editor.position))
            .font(iced::Font::MONOSPACE)
            .size(15)
            .color(theme::HOVER),
        muted(format!("/ {}", time(editor.duration))),
        Space::new().width(Fill),
        muted(format!("Volume {}%", app.player_volume)),
        slider(0..=100, app.player_volume, |v| Message::PlayerControl(
            Control::Volume(v)
        ))
        .width(110),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if editor.expanded_preview {
        return container(
            column![
                row![
                    title(title_text).width(Fill),
                    button("×  Back to editor")
                        .style(theme::secondary)
                        .padding([9, 14])
                        .on_press(Message::CloseEditor)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                preview,
                slider(
                    0.0..=editor.duration.max(0.1),
                    editor.position,
                    Message::EditorScrub
                )
                .step(0.01)
                .on_release(Message::EditorSeek),
                playback,
            ]
            .spacing(10)
            .width(Fill)
            .height(Fill),
        )
        .padding(16)
        .width(Fill)
        .height(Fill)
        .into();
    }

    let saved = app.edits_saved(editor);
    let mut content = column![
        row![
            title(title_text).width(Fill),
            button(if app.saving_edits {
                "Saving…"
            } else if saved {
                "✓ Edits saved"
            } else {
                "Save edits"
            })
            .style(theme::secondary)
            .padding([9, 12])
            .on_press_maybe(
                (!app.saving_edits && !saved && editor.duration > 0.0)
                    .then_some(Message::SaveEdits)
            ),
            button("Expand video")
                .style(theme::secondary)
                .padding([9, 12])
                .on_press(Message::ToggleExpandedPreview),
            button("×")
                .style(theme::secondary)
                .padding([9, 13])
                .on_press(Message::CloseEditor)
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        preview,
        playback,
    ]
    .spacing(8)
    .width(Fill)
    .height(Fill);
    let strip_status: Element<'_, Message> = match &editor.filmstrip {
        Filmstrip::Waiting | Filmstrip::Loading => muted("Loading frames…").into(),
        Filmstrip::Failed(error) => text(format!("Frames unavailable: {error}"))
            .size(12)
            .color(theme::WARNING)
            .into(),
        Filmstrip::Ready(_) => muted("Drag the purple grips below the frames").into(),
    };
    let trim = column![
        row![
            section(REPLAY, "Trim clip"),
            Space::new().width(Fill),
            strip_status
        ]
        .align_y(Alignment::Center),
        Timeline::view(editor),
        row![
            muted("Start"),
            text(time(editor.start))
                .font(iced::Font::MONOSPACE)
                .size(14),
            button("Set start")
                .padding([5, 8])
                .style(theme::secondary)
                .on_press(Message::EditorStart(editor.position)),
            Space::new().width(Fill),
            container(
                text(format!("{} selected", time(editor.end - editor.start)))
                    .color(theme::HOVER)
                    .size(13)
            )
            .padding([5, 9])
            .style(theme::hero),
            Space::new().width(Fill),
            button("Set end")
                .padding([5, 8])
                .style(theme::secondary)
                .on_press(Message::EditorEnd(editor.position)),
            muted("End"),
            text(time(editor.end)).font(iced::Font::MONOSPACE).size(14),
            button("Reset")
                .padding([5, 8])
                .style(theme::secondary)
                .on_press(Message::ResetTrim),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);
    let quality: Element<'_, Message> = if editor.mode == ExportMode::Exact {
        choice(
            "Quality",
            ExportQuality::ALL,
            editor.quality,
            Message::ExportQuality,
        )
        .into()
    } else {
        column![muted("Quality"), text("Original").size(15)]
            .spacing(7)
            .width(Fill)
            .into()
    };
    let mut export_controls = column![
        row![
            choice(
                "Cut mode",
                ExportMode::ALL,
                editor.mode,
                Message::ExportMode
            ),
            quality,
            column![
                muted("Filename (.mp4)"),
                text_input("Clip name", &editor.name)
                    .padding(10)
                    .style(theme::input)
                    .on_input(Message::ExportName),
            ]
            .spacing(7)
            .width(Fill),
        ]
        .spacing(12),
        row![
            muted(match editor.mode {
                ExportMode::Fast if app.player_volume != 100 => "Choose Exact for volume changes.",
                ExportMode::Fast => "Fast cut may include extra footage.",
                ExportMode::Exact => "Exact cut · Re-encodes video and audio.",
            }),
            Space::new().width(Fill),
            button("Export MP4…")
                .style(theme::secondary)
                .padding([10, 12])
                .on_press_maybe(
                    (!app.exporting
                        && editor.duration > 0.0
                        && (editor.mode == ExportMode::Exact || app.player_volume == 100))
                        .then_some(Message::ExportClip)
                ),
            button(if app.exporting {
                "Processing…"
            } else {
                "Save clip"
            })
            .style(theme::primary)
            .padding([10, 14])
            .on_press_maybe(
                (!app.exporting
                    && editor.duration > 0.0
                    && (editor.mode == ExportMode::Exact || app.player_volume == 100))
                    .then_some(Message::SaveClip)
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    ]
    .spacing(10);
    if let Some((notice, error)) = &app.export_notice {
        export_controls = export_controls.push(text(notice).size(14).color(if *error {
            theme::WARNING
        } else {
            theme::SUCCESS
        }));
    }
    content = content
        .push(container(trim).style(theme::panel).padding(10).width(Fill))
        .push(
            container(export_controls)
                .style(theme::panel)
                .padding(10)
                .width(Fill),
        );
    if let Some(error) = &app.library_error {
        content = content.push(text(error).size(14).color(theme::WARNING));
    }
    container(content)
        .width(Fill)
        .height(Fill)
        .padding(14)
        .into()
}
