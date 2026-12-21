use super::components::*;
use crate::{
    app::App,
    message::{Message, Page},
    theme,
};
use iced::widget::{Space, button, column, container, image, row, svg, text};
use iced::{Alignment, ContentFit, Element, Fill, Font};

pub fn view(app: &App) -> Element<'_, Message> {
    let session: Element<'_, Message> = if let Some(game) = app.games.primary() {
        let seconds = app.games.session_seconds;
        let art: Element<'_, Message> = if let Some(handle) = &app.game_art {
            image(handle.clone())
                .width(iced::Length::FillPortion(2))
                .height(104)
                .border_radius(14)
                .content_fit(ContentFit::Contain)
                .into()
        } else {
            container(icon(GAMES, 36, Some(theme::HOVER)))
                .center(72)
                .style(theme::hero)
                .into()
        };
        panel(
            row![
                art,
                column![
                    title("●  NOW PLAYING").size(12).color(theme::SUCCESS),
                    heading(&game.name),
                    muted(&game.platform)
                ]
                .spacing(5)
                .width(iced::Length::FillPortion(3)),
                column![
                    muted("This session"),
                    text(format!(
                        "{:02}:{:02}:{:02}",
                        seconds / 3600,
                        seconds / 60 % 60,
                        seconds % 60
                    ))
                    .size(24)
                    .font(Font::MONOSPACE)
                ]
                .spacing(6)
            ]
            .spacing(18)
            .align_y(Alignment::Center),
        )
        .padding(18)
        .style(theme::session)
        .into()
    } else {
        container(
            row![
                container(
                    column![
                        title("GAME SESSION").size(11).color(theme::HOVER),
                        heading("Nothing playing"),
                        muted(if app.effective_config().preferences.auto_replay {
                            "Replay starts automatically in detected games."
                        } else {
                            "Automatic replay is off in Settings."
                        })
                        .color(theme::TEXT)
                    ]
                    .spacing(7)
                )
                .padding([12, 22])
                .width(iced::Length::FillPortion(3)),
                svg(svg::Handle::from_memory(
                    include_bytes!("../../assets/icons/horizon.svg").as_slice()
                ))
                .width(iced::Length::FillPortion(2))
                .height(140)
                .content_fit(ContentFit::Contain)
            ]
            .align_y(Alignment::Center),
        )
        .padding(1)
        .style(theme::session)
        .width(Fill)
        .into()
    };
    let recent: Element<'_, Message> = if let Some(error) = &app.library_error {
        panel(text(error).size(14).color(theme::WARNING)).into()
    } else if app.clips.is_empty() {
        panel(
            row![
                icon(LIBRARY, 30, Some(theme::HOVER)),
                if app.library_loading {
                    muted("Loading recent clips…")
                } else {
                    muted("Save your first clip to see it here.")
                }
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding(24)
        .into()
    } else {
        super::library::cards(app, app.clips.iter().take(3), true)
    };
    column![
        session,
        row![replay_card(app), long_card(app)].spacing(14),
        row![
            title("Recent clips"),
            Space::new().width(Fill),
            button(text("Open folder").size(14))
                .padding([8, 12])
                .style(theme::secondary)
                .on_press(Message::OpenClipFolder),
            button(text("View library  →").size(14))
                .padding([8, 12])
                .style(theme::secondary)
                .on_press(Message::Navigate(Page::Library))
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        recent
    ]
    .spacing(16)
    .width(Fill)
    .into()
}
