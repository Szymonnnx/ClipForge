use super::components::*;
use crate::{app::App, message::Message, recorder::LongState, theme};
use iced::{
    Alignment, Element, Fill, Font,
    widget::{Space, button, column, container, image, row, stack, text},
};

pub fn compact(app: &App) -> Element<'_, Message> {
    let on = app.long_recording == LongState::Running;
    let game = app
        .games
        .primary()
        .map_or("Nothing playing", |g| g.name.as_str());
    container(
        column![
            row![
                icon(LOGO, 26, None),
                title("ClipForge").size(17),
                Space::new().width(Fill),
                button(text("Expand").size(13))
                    .padding([6, 10])
                    .style(theme::secondary)
                    .on_press(Message::Compact)
            ]
            .spacing(9)
            .align_y(Alignment::Center),
            panel(
                column![
                    text(game).size(16).height(22),
                    row![
                        text(app.replay.label())
                            .size(13)
                            .color(if app.can_save_replay() {
                                theme::SUCCESS
                            } else {
                                theme::MUTED
                            }),
                        Space::new().width(Fill),
                        text(if on {
                            format!("● Mic  {}", app.presentation.elapsed())
                        } else {
                            if app.long_recording == LongState::Off && !app.can_toggle_long() {
                                "Not ready".into()
                            } else {
                                app.long_recording.label().to_string()
                            }
                        })
                        .size(13)
                        .color(if on {
                            theme::DANGER
                        } else {
                            theme::TEXT
                        })
                    ]
                    .align_y(Alignment::Center)
                ]
                .spacing(6)
            )
            .padding(12),
            row![
                button(text("Save clip").center().width(Fill))
                    .width(Fill)
                    .padding(10)
                    .style(theme::secondary)
                    .on_press_maybe(app.can_save_replay().then_some(Message::SaveReplay)),
                button(
                    text(match app.long_recording {
                        LongState::Off => "Record + mic",
                        LongState::Running => "Stop & save",
                        LongState::Starting => "Cancel",
                        LongState::Stopping => "Saving…",
                    })
                    .center()
                    .width(Fill)
                )
                .width(Fill)
                .padding(10)
                .style(if on { theme::stop } else { theme::primary })
                .on_press_maybe(
                    app.can_toggle_long()
                        .then_some(Message::ToggleLongRecording)
                )
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
    .padding(14)
    .width(Fill)
    .height(Fill)
    .into()
}

pub fn wrap<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some((at, path, long)) = &app.presentation.toast else {
        return base;
    };
    let art: Element<'_, Message> = app
        .clips
        .iter()
        .find(|c| &c.path == path)
        .and_then(|c| c.thumbnail.clone())
        .map_or_else(
            || {
                icon(
                    if *long { RECORDING } else { REPLAY },
                    32,
                    Some(theme::HOVER),
                )
                .into()
            },
            |handle| image(handle).width(80).height(45).border_radius(8).into(),
        );
    let label = if *long {
        "Recording saved"
    } else {
        "Clip saved"
    };
    let slide = (1. - (at.elapsed().as_secs_f32() / 0.22).min(1.)).powi(3) * 24.;
    let note = container(
        row![
            art,
            column![
                title(label).size(16),
                text("●   IN YOUR LIBRARY")
                    .font(Font::MONOSPACE)
                    .size(11)
                    .color(theme::SUCCESS)
            ]
            .spacing(4)
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    )
    .style(theme::session)
    .padding([12, 18]);
    stack![
        base,
        container(note)
            .padding(iced::Padding {
                top: 12. + slide,
                right: 18.,
                ..Default::default()
            })
            .align_right(Fill)
    ]
    .into()
}
