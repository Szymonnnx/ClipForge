use super::{components::*, recording};
use crate::{app::App, config::REPLAY_LENGTHS, message::Message, recorder::Detection, theme};
use iced::widget::{Space, button, column, container, row, scrollable, text, toggler};
use iced::{Alignment, Element, Fill};

pub fn view(app: &App) -> Element<'_, Message> {
    let prefs = &app.draft.preferences;
    let rec = &app.draft.recording;
    let intro = row![
        icon(LOGO, 48, None),
        column![
            heading("Welcome to MangoClips"),
            muted("Set up your first clips. You can change these options later.")
        ]
        .spacing(3)
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let mut capture = column![
        section(REPLAY, "Instant Replay"),
        toggler(prefs.auto_replay)
            .label("Start buffering when a game is detected")
            .on_toggle(Message::AutoReplay),
        row![
            recording::display_choice(app),
            choice(
                "Clip length (seconds)",
                REPLAY_LENGTHS,
                rec.replay_seconds,
                Message::ReplayLength
            )
        ]
        .spacing(16),
        row![
            toggler(rec.system_audio)
                .label("System audio")
                .on_toggle(Message::SystemAudio)
                .width(Fill),
            toggler(rec.microphone)
                .label("Microphone")
                .on_toggle(Message::Microphone)
                .width(Fill)
        ]
        .spacing(16),
    ]
    .spacing(14);
    match &app.detection {
        Detection::Checking => capture = capture.push(muted("Looking for displays…")),
        Detection::Unavailable(_) => {
            capture = capture.push(
                text("Recorder unavailable. Check Recording after setup.")
                    .size(14)
                    .color(theme::WARNING),
            )
        }
        Detection::Ready(_) => {}
    }
    let startup = panel(
        column![
            row![
                toggler(prefs.autostart)
                    .label("Launch at login")
                    .on_toggle(Message::Autostart)
                    .width(Fill),
                toggler(prefs.background)
                    .label("Keep running on close")
                    .on_toggle(Message::Background)
                    .width(Fill)
            ]
            .spacing(16),
            muted(format!(
                "{} saves a clip. {} toggles full recording with system audio and microphone.",
                prefs.save_hotkey, prefs.long_hotkey
            ))
        ]
        .spacing(12),
    );
    let mut content = column![intro, panel(capture), startup].spacing(14);
    if let Some((error, _)) = &app.feedback {
        content = content.push(text(error).size(14).color(theme::WARNING));
    }
    let footer = row![
        muted("Saved locally on this computer"),
        Space::new().width(Fill),
        button(if app.saving {
            "Saving…"
        } else {
            "Save & continue"
        })
        .padding([12, 24])
        .style(theme::primary)
        .on_press_maybe((!app.saving).then_some(Message::Save))
    ]
    .align_y(Alignment::Center);
    let body = container(content.push(footer)).max_width(660).padding(18);
    let body = container(body).center_x(Fill);
    if app.saving {
        return container(title("Saving your settings…"))
            .center(Fill)
            .into();
    }
    container(scrollable(body)).center(Fill).into()
}
