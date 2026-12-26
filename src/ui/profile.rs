use super::components::*;
use crate::{
    app::App,
    message::{Message, Page},
    theme,
};
use iced::widget::{Space, button, column, container, image, row, text, toggler};
use iced::{Alignment, Element, Fill};

fn avatar(app: &App, size: u32) -> Element<'_, Message> {
    if let Some(handle) = app
        .discord_profile
        .as_ref()
        .and_then(|profile| profile.avatar.as_ref())
    {
        image(handle.clone())
            .width(size)
            .height(size)
            .border_radius(99)
            .into()
    } else {
        container(
            text(if app.discord_profile.is_some() {
                "●"
            } else {
                "M"
            })
            .size(size / 2)
            .color(theme::BACKGROUND),
        )
        .center(size)
        .style(|_| container::Style {
            background: Some(theme::ACCENT.into()),
            border: iced::Border {
                radius: 99.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }
}

pub fn avatar_button(app: &App) -> Element<'_, Message> {
    let active = app.page == Page::Profile;
    button(
        row![
            text(
                app.discord_profile
                    .as_ref()
                    .map_or("Local profile", |p| p.user.display_name())
            )
            .size(14),
            avatar(app, 34)
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(move |_, status| {
        let mut style = theme::navigation(active, status);
        style.border.radius = 24.0.into();
        style
    })
    .on_press(Message::Navigate(Page::Profile))
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let profile = if let Some(profile) = &app.discord_profile {
        row![
            avatar(app, 64),
            column![
                heading(profile.user.display_name()),
                muted(format!("@{} · Discord", profile.user.username))
            ]
            .spacing(3)
            .width(Fill),
            button("Refresh profile")
                .padding(9)
                .style(theme::secondary)
                .on_press_maybe(
                    (!app.discord_connecting && !app.discord_saving)
                        .then_some(Message::ConnectDiscord)
                ),
            button("Disconnect")
                .padding(9)
                .style(theme::secondary)
                .on_press_maybe(
                    (!app.discord_connecting && !app.discord_saving)
                        .then_some(Message::DisconnectDiscord)
                )
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    } else {
        row![
            avatar(app, 64),
            column![
                title("Local profile"),
                muted("Connect Discord to show your avatar and name.")
            ]
            .spacing(4)
            .width(Fill),
            button(if app.discord_connecting {
                "Connecting…"
            } else {
                "Connect Discord"
            })
            .padding(10)
            .style(theme::primary)
            .on_press_maybe(
                (!app.discord_connecting && !app.discord_saving).then_some(Message::ConnectDiscord)
            )
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    };
    let mut account = column![profile].spacing(12);
    if app.discord_connecting {
        account = account.push(
            button("Cancel")
                .style(theme::secondary)
                .padding(8)
                .on_press(Message::CancelDiscord),
        );
    }
    if let Some((notice, error)) = &app.discord_notice {
        account = account.push(text(notice).size(14).color(if *error {
            theme::WARNING
        } else {
            theme::SUCCESS
        }));
    }
    account = account.push(muted("Play time and clips are stored on this device."));
    column![
        panel(account).style(theme::session),
        panel(
            column![
                row![
                    title("Discord Rich Presence"),
                    Space::new().width(Fill),
                    toggler(app.discord_presence).on_toggle(Message::DiscordPresence)
                ]
                .align_y(Alignment::Center),
                muted("Share the detected game with your Discord friends when enabled."),
                muted(app.games.presence_status.clone())
            ]
            .spacing(8)
        ),
        super::games::statistics(app)
    ]
    .spacing(14)
    .width(Fill)
    .into()
}
