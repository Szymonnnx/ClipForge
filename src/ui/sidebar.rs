use super::components::*;
use crate::{
    message::{Message, Page},
    recorder::{LongState, ReplayState},
    theme,
};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Element, Fill};

fn link(
    motion: f32,
    active: Page,
    page: Page,
    label: &'static str,
    image: &'static [u8],
) -> Element<'static, Message> {
    let selected = active == page;
    let color = theme::accent_mix(theme::MUTED, if selected { motion.min(1.) } else { 0. });
    button(
        row![
            icon(image, 20, Some(color)),
            text(label).size(15),
            Space::new().width(Fill),
            container(Space::new().width(4).height(4. + 14. * motion)).style(move |_| {
                container::Style {
                    background: selected.then_some(theme::HOVER.into()),
                    border: iced::border::rounded(4),
                    ..Default::default()
                }
            })
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([12, 12])
    .style(move |_, status| theme::navigation(selected, status))
    .on_press(Message::Navigate(page))
    .into()
}

pub fn view(
    motion: f32,
    active: Page,
    replay: &ReplayState,
    long: LongState,
    listening: bool,
) -> Element<'static, Message> {
    let live = matches!(replay, ReplayState::Running(_));
    let mut status = column![
        row![
            icon(
                REPLAY,
                17,
                Some(if live { theme::SUCCESS } else { theme::MUTED })
            ),
            text(replay.label()).size(13)
        ]
        .spacing(7)
        .align_y(Alignment::Center)
    ]
    .spacing(10);
    if listening {
        status = status.push(
            row![
                icon(MIC, 16, Some(theme::SUCCESS)),
                text("Voice mic on").size(13).color(theme::SUCCESS)
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        );
    }
    if long != LongState::Off {
        status = status.push(
            row![
                icon(RECORDING, 17, Some(theme::DANGER)),
                text(if long == LongState::Running {
                    "Recording + mic"
                } else {
                    long.label()
                })
                .size(13)
                .color(theme::DANGER)
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        );
    }
    container(
        column![
            row![
                icon(LOGO, 37, None),
                row![
                    title("Mango").size(19).color(theme::HOVER),
                    title("Clips").size(19)
                ]
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .padding([10, 5]),
            Space::new().height(14),
            caption("WORKSPACE"),
            link(motion, active, Page::Home, "Home", HOME),
            link(motion, active, Page::Library, "Library", LIBRARY),
            link(motion, active, Page::Games, "Games", GAMES),
            Space::new().height(12),
            caption("PREFERENCES"),
            link(motion, active, Page::Recording, "Recording", RECORDING),
            link(motion, active, Page::Settings, "Settings", SETTINGS),
            Space::new().height(Fill),
            panel(status).padding(12),
            container(muted(concat!("MangoClips   v", env!("CARGO_PKG_VERSION"))).size(12))
                .padding([6, 8])
        ]
        .spacing(6)
        .height(Fill),
    )
    .width(196)
    .padding(14)
    .height(Fill)
    .style(theme::sidebar)
    .into()
}

fn caption(label: &'static str) -> Element<'static, Message> {
    container(title(label).size(11).color(theme::MUTED))
        .padding([6, 12])
        .into()
}
