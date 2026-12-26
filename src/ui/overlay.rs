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
                title("MangoClips").size(17),
                icon(
                    MIC,
                    if app.voice.ready { 17 } else { 0 },
                    Some(theme::SUCCESS)
                ),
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
    let motion = !app.lean() && !app.effective_config().preferences.reduce_motion;
    let elapsed = at.elapsed().as_secs_f32();
    let life = app.effective_config().preferences.overlay_time.ms() as f32 / 1000.;
    let remaining = (1. - elapsed / life).clamp(0., 1.);
    let slide = if motion {
        (1. - crate::presentation::spring(elapsed)) * 42.
            + (1. - remaining * 15.).max(0.).powi(3) * 16.
    } else {
        0.
    };
    let mut details = column![
        row![
            container(icon(
                LOGO,
                if motion {
                    (18. * crate::presentation::spring(elapsed)) as u32
                } else {
                    18
                },
                None
            ))
            .center(19),
            title(label).size(16)
        ]
        .align_y(Alignment::Center)
        .spacing(5),
        text("●   IN YOUR LIBRARY")
            .font(Font::MONOSPACE)
            .size(11)
            .color(theme::SUCCESS)
    ]
    .spacing(4);
    if !app.presentation.compact
        && let Some(game) = app.games.primary()
        && !*long
    {
        details = details.push(muted(game.name.chars().take(32).collect::<String>()).size(12));
    }
    let mut body = row![art, details].spacing(14).align_y(Alignment::Center);
    if !app.presentation.compact
        && app.editor.is_none()
        && app.clips.iter().any(|clip| &clip.path == path)
    {
        body = body.push(
            button(text("Watch").size(13))
                .padding([7, 12])
                .style(theme::secondary)
                .on_press(Message::PlayClip(path.clone())),
        );
    }
    let mut content = column![body].spacing(10);
    if motion {
        content = content.push(
            iced::widget::progress_bar(0.0..=1., remaining)
                .length(Fill)
                .girth(3)
                .style(|_| iced::widget::progress_bar::Style {
                    background: theme::BORDER.into(),
                    bar: theme::HOVER.into(),
                    border: iced::border::rounded(2),
                }),
        );
    }
    let note = container(content)
        .max_width(if app.presentation.compact {
            300
        } else {
            app.effective_config().preferences.overlay_size.width() as u32
        })
        .style(theme::session)
        .padding([12, 16]);
    stack![
        base,
        container(note)
            .padding(iced::Padding {
                bottom: 18.,
                right: 18. + slide,
                ..Default::default()
            })
            .align_bottom(Fill)
            .align_right(Fill)
    ]
    .into()
}
