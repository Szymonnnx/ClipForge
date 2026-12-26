use crate::{
    app::App,
    message::Message,
    recorder::{Detection, LongState, ReplayState},
    theme,
};
use iced::widget::{
    Column, Container, Space, Text, button, column, container, pick_list, row, svg, text,
};
use iced::{Alignment, Color, Element, Fill, Font, font};
use std::borrow::Borrow;

pub const HOME: &[u8] = include_bytes!("../../assets/icons/home.svg");
pub const LIBRARY: &[u8] = include_bytes!("../../assets/icons/library.svg");
pub const RECORDING: &[u8] = include_bytes!("../../assets/icons/recording.svg");
pub const GAMES: &[u8] = include_bytes!("../../assets/icons/games.svg");
pub const SETTINGS: &[u8] = include_bytes!("../../assets/icons/settings.svg");
pub const REPLAY: &[u8] = include_bytes!("../../assets/icons/replay.svg");
pub const MIC: &[u8] = include_bytes!("../../assets/icons/mic.svg");
pub const LOGO: &[u8] = include_bytes!("../../assets/icons/logo.svg");

pub fn icon(bytes: &'static [u8], size: u32, color: Option<Color>) -> svg::Svg<'static> {
    svg(svg::Handle::from_memory(bytes))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color })
}

pub fn heading<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into()).size(28).font(Font {
        weight: font::Weight::Semibold,
        ..Font::DEFAULT
    })
}

pub fn title<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into()).size(18).font(Font {
        weight: font::Weight::Semibold,
        ..Font::DEFAULT
    })
}

pub fn muted<'a>(value: impl Into<String>) -> Text<'a> {
    text(value.into()).size(14).color(theme::MUTED)
}

pub fn section(image: &'static [u8], label: &'static str) -> Element<'static, Message> {
    row![icon(image, 20, Some(theme::HOVER)), title(label)]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
}

pub fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    container(content)
        .width(Fill)
        .padding(16)
        .style(theme::panel)
}

pub fn empty<'a>(image: &'static [u8], label: &str, description: &str) -> Container<'a, Message> {
    panel(
        column![
            container(icon(image, 28, Some(theme::HOVER)))
                .padding(12)
                .style(theme::hero),
            title(label),
            muted(description),
        ]
        .align_x(Alignment::Center)
        .spacing(10)
        .padding(18)
        .width(Fill),
    )
}

pub fn choice<'a, T>(
    label: &str,
    options: impl Borrow<[T]> + 'a,
    selected: T,
    on_select: impl Fn(T) -> Message + 'a,
) -> Column<'a, Message>
where
    T: ToString + PartialEq + Clone + 'static,
{
    column![
        muted(label),
        pick_list(options, Some(selected), on_select)
            .padding(10)
            .width(Fill)
            .text_size(15)
            .style(theme::select)
    ]
    .spacing(7)
    .width(Fill)
}

fn notice<'a>(message: &'a str, error: bool) -> Text<'a> {
    text(message).size(14).color(if error {
        theme::WARNING
    } else {
        theme::SUCCESS
    })
}

pub fn replay_card(app: &App) -> Container<'_, Message> {
    let playing = app.games.primary().is_some();
    let automatic = app.effective_config().preferences.auto_replay;
    let active = match &app.replay {
        ReplayState::Starting(info) | ReplayState::Running(info) => Some(info),
        _ => None,
    };
    let recording = active.map_or(&app.effective_config().recording, |info| &info.recording);
    let status = match (&app.replay, playing, automatic) {
        (_, _, false) => "Automatic replay disabled",
        (_, false, _) => "Waiting for a game",
        (ReplayState::Off, _, _) => "Waiting for recorder",
        _ => app.replay.label(),
    };
    let color = match app.replay {
        ReplayState::Running(_) => theme::SUCCESS,
        ReplayState::Starting(_) | ReplayState::Stopping => theme::WARNING,
        ReplayState::Off => theme::MUTED,
    };
    let detail = match &app.detection {
        Detection::Checking => "Checking recording devices…".into(),
        Detection::Unavailable(error) => error.clone(),
        Detection::Ready(info) => {
            if let Some(active) = active {
                format!("{} · {}", active.encoder, active.source)
            } else {
                info.encoder_label(recording.codec)
                    .unwrap_or_else(|| "Encoder unavailable".into())
            }
        }
    };
    let mut content = column![
        row![
            container(icon(REPLAY, 24, Some(theme::HOVER)))
                .padding(10)
                .style(theme::hero),
            column![
                title("Instant Replay").size(17),
                text(status).size(14).color(color)
            ]
            .spacing(4)
            .width(Fill),
            container(
                text(app.effective_config().preferences.save_hotkey.clone())
                    .size(14)
                    .color(theme::TEXT)
            )
            .padding([5, 8])
            .style(theme::keycap)
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        text(format!(
            "{}s clips · {} · {} FPS",
            recording.replay_seconds, recording.resolution, recording.fps
        ))
        .size(15),
        muted(detail),
        button(
            text(if app.saving_clip {
                "Saving clip…"
            } else {
                "Save clip"
            })
            .center()
            .width(Fill)
        )
        .padding([11, 14])
        .style(theme::primary)
        .width(Fill)
        .on_press_maybe(app.can_save_replay().then_some(Message::SaveReplay)),
    ]
    .spacing(12);
    if matches!(app.detection, Detection::Unavailable(_)) {
        content = content.push(
            button("Check recording devices")
                .padding(9)
                .style(theme::secondary)
                .on_press_maybe(app.can_probe().then_some(Message::ProbeRecorder)),
        );
    } else if playing
        && automatic
        && matches!(app.replay, ReplayState::Off)
        && matches!(app.detection, Detection::Ready(_))
        && app.long_recording == LongState::Off
    {
        content = content.push(
            button("Retry automatic replay")
                .padding(8)
                .style(theme::secondary)
                .on_press(Message::RetryReplay),
        );
    }
    if app.voice.ready && app.voice.mode() == Some(crate::voice::Mode::Game) {
        content = content.push(
            row![
                icon(MIC, 16, Some(theme::SUCCESS)),
                text("“Mango, clip that”").size(14).color(theme::SUCCESS)
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        );
    } else if app.voice.failed {
        content = content.push(muted("Voice unavailable · Check Settings"));
    }
    if playing && app.long_recording == LongState::Running {
        content = content.push(muted("Clips also include the active microphone."));
    }
    if let Some((message, error)) = &app.replay_notice {
        content = content.push(notice(message, *error));
    }
    panel(content)
}

pub fn long_card(app: &App) -> Container<'_, Message> {
    let state = app.long_recording;
    let active = state == LongState::Running;
    let status = match (state, &app.detection) {
        (LongState::Off, Detection::Checking) => "Checking devices…",
        (LongState::Off, Detection::Unavailable(_)) => "Unavailable",
        _ => state.label(),
    };
    let mut content = column![
        row![
            container(icon(RECORDING, 24, Some(theme::DANGER)))
                .padding(10)
                .style(theme::hero),
            column![
                title("Long recording").size(17),
                text(if active {
                    format!("●  {}", app.presentation.elapsed())
                } else {
                    status.into()
                })
                .size(14)
                .color(if active {
                    theme::DANGER
                } else if state == LongState::Off {
                    theme::MUTED
                } else {
                    theme::WARNING
                })
            ]
            .spacing(4)
            .width(Fill),
            container(
                text(app.effective_config().preferences.long_hotkey.clone())
                    .size(14)
                    .color(theme::TEXT)
            )
            .padding([5, 8])
            .style(theme::keycap)
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        text(if active {
            "● Microphone and system audio on"
        } else {
            "Display · System audio + mic"
        })
        .size(15)
        .color(if active { theme::DANGER } else { theme::TEXT }),
        muted(if active {
            app.presentation
                .source
                .as_deref()
                .unwrap_or("Selected display")
        } else {
            "Games and desktop"
        }),
        button(
            text(match state {
                LongState::Off => "Start recording",
                LongState::Starting => "Cancel",
                LongState::Running => "Stop and save",
                LongState::Stopping => "Saving…",
            })
            .center()
            .width(Fill)
        )
        .padding([11, 14])
        .width(Fill)
        .style(if active { theme::stop } else { theme::primary })
        .on_press_maybe(
            app.can_toggle_long()
                .then_some(Message::ToggleLongRecording)
        ),
    ]
    .spacing(12);
    if let Some((message, error)) = &app.long_notice {
        content = content.push(notice(message, *error));
    }
    panel(content)
}

pub fn save_bar(app: &App) -> Element<'_, Message> {
    let status = if app.saving {
        "Saving settings…"
    } else if app.dirty() {
        "Unsaved preferences"
    } else {
        "All changes saved"
    };
    let mut footer = column![].spacing(8).width(Fill);
    if let Some((message, is_error)) = &app.feedback {
        let color = if *is_error {
            theme::WARNING
        } else {
            theme::SUCCESS
        };
        footer = footer.push(text(message).size(14).color(color));
    }

    panel(
        footer.push(
            row![
                muted(status),
                Space::new().width(Fill),
                button("Discard")
                    .padding([8, 12])
                    .style(theme::secondary)
                    .on_press_maybe((app.dirty() && !app.saving).then_some(Message::Discard)),
                button("Save changes")
                    .padding([9, 14])
                    .style(theme::primary)
                    .on_press_maybe(
                        (app.dirty() && !app.saving && !app.voice.manual())
                            .then_some(Message::Save)
                    ),
            ]
            .align_y(Alignment::Center)
            .spacing(8),
        ),
    )
    .into()
}
