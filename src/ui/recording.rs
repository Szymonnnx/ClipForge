use super::components::*;
use crate::{
    app::App,
    config::{Codec, FRAME_RATES, Quality, REPLAY_LENGTHS, Resolution},
    message::Message,
    recorder::{AUTOMATIC, AudioDevice, Detection, ReplayState, Source},
    theme,
};
use iced::widget::{Space, button, column, row, toggler};
use iced::{Alignment, Element, Fill};

pub(super) fn display_choice(app: &App) -> Element<'_, Message> {
    let settings = &app.draft.recording;

    let mut sources = vec![
        Source::named(AUTOMATIC),
        Source::named(crate::recorder::ACTIVE),
    ];
    if let Detection::Ready(info) = &app.detection {
        sources.extend(info.sources.iter().cloned());
    }
    let selected = sources
        .iter()
        .find(|source| source.name == settings.source)
        .cloned()
        .unwrap_or_else(|| Source::named(settings.source.clone()));

    choice("Display to record", sources, selected, |source| {
        Message::CaptureSource(source.name)
    })
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let settings = &app.draft.recording;
    let mut monitor = column![
        row![
            section(include_bytes!("../../assets/icons/gpu.svg"), "Display"),
            Space::new().width(Fill),
            button("Refresh")
                .padding([8, 12])
                .style(theme::secondary)
                .on_press_maybe(app.can_probe().then_some(Message::ProbeRecorder)),
        ]
        .align_y(Alignment::Center),
        display_choice(app),
    ]
    .spacing(10);

    if settings.source == crate::recorder::ACTIVE {
        monitor = monitor.push(muted(
            "Keep the game focused at startup. The selected display stays fixed for this session.",
        ));
    }
    if let Detection::Ready(info) = &app.detection {
        monitor = monitor.push(muted(format!(
            "{}  ·  {}",
            info.model,
            info.encoder_label(settings.codec)
                .unwrap_or_else(|| "Encoder unavailable".into())
        )));
    }
    if !matches!(app.replay, ReplayState::Off)
        || app.long_recording != crate::recorder::LongState::Off
    {
        monitor = monitor.push(muted("Display changes apply to the next capture session."));
    }

    let mut clips = column![
        section(REPLAY, "Instant Replay"),
        choice(
            "Clip length (seconds)",
            REPLAY_LENGTHS,
            settings.replay_seconds,
            Message::ReplayLength
        ),
        row![
            column![
                muted("Video quality"),
                title(format!("{} · {} FPS", settings.resolution, settings.fps)),
            ]
            .spacing(4)
            .width(Fill),
            button(if app.advanced_recording {
                "Hide advanced"
            } else {
                "Advanced"
            })
            .padding([8, 12])
            .style(theme::secondary)
            .on_press(Message::ToggleAdvancedRecording),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12);

    if app.advanced_recording {
        let codecs = match &app.detection {
            Detection::Ready(info) => info.supported_codecs(),
            _ => Codec::ALL.to_vec(),
        };
        clips = clips
            .push(
                row![
                    choice(
                        "Resolution",
                        Resolution::ALL,
                        settings.resolution,
                        Message::Resolution
                    ),
                    choice(
                        "Frame rate (FPS)",
                        FRAME_RATES,
                        settings.fps,
                        Message::FrameRate
                    ),
                ]
                .spacing(12),
            )
            .push(
                row![
                    choice("Codec", codecs, settings.codec, Message::Codec),
                    choice("Quality", Quality::ALL, settings.quality, Message::Quality),
                ]
                .spacing(12),
            )
            .push(
                toggler(settings.separate_audio_tracks)
                    .label("Separate audio tracks")
                    .on_toggle(Message::SeparateTracks),
            )
            .push(muted("Hardware encoding is used automatically."));
    }
    if !matches!(app.replay, ReplayState::Off) {
        clips = clips.push(muted("Changes take effect with the next capture session."));
    }

    let (outputs, inputs) = match &app.detection {
        Detection::Ready(info) => (info.outputs.clone(), info.inputs.clone()),
        _ => (
            vec![AudioDevice::new("default_output", "Default system audio")],
            vec![AudioDevice::new("default_input", "Default microphone")],
        ),
    };
    let output = outputs
        .iter()
        .find(|device| device.id == settings.output_device)
        .cloned()
        .unwrap_or_else(|| AudioDevice::new(&settings.output_device, "Unavailable output"));
    let input = inputs
        .iter()
        .find(|device| device.id == settings.input_device)
        .cloned()
        .unwrap_or_else(|| AudioDevice::new(&settings.input_device, "Unavailable microphone"));
    column![
        panel(monitor),
        panel(clips),
        panel(
            column![
                section(RECORDING, "Audio"),
                muted("Long recordings include both selected devices."),
                toggler(settings.system_audio)
                    .label("Game and system audio")
                    .on_toggle(Message::SystemAudio),
                choice("System audio device", outputs, output, |device| {
                    Message::OutputDevice(device.id)
                }),
                volume("System",settings.system_volume,Message::SystemVolume),
                toggler(settings.microphone)
                    .label("Microphone in Instant Replay")
                    .on_toggle(Message::Microphone),
                choice("Microphone device", inputs, input, |device| {
                    Message::InputDevice(device.id)
                }),
                volume("Microphone",settings.mic_volume,Message::MicVolume),
                muted("Applied on the next capture via PipeWire-Pulse or PulseAudio. Use the switches above to disable replay sources."),
            ]
            .spacing(12),
        ),
    ]
    .spacing(14)
    .width(Fill)
    .into()
}

fn volume(name: &str, value: u8, change: fn(u8) -> Message) -> Element<'_, Message> {
    row![
        muted(name).width(106),
        iced::widget::slider(0..=100, value, change),
        muted(format!("{value}%")).width(45)
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}
