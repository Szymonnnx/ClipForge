use super::components::*;
use crate::{
    app::App,
    message::{Message, Page},
    theme,
};
use iced::widget::{Space, button, column, container, image, row, svg, text};
use iced::{Alignment, ContentFit, Element, Fill, Font};

pub fn view(app: &App) -> Element<'_, Message> {
    let progress = crate::presentation::entrance(app);
    let opacity = 0.45 + 0.55 * progress.min(1.);
    let session: Element<'_, Message> = if let Some(game) = app.games.primary() {
        let seconds = app.games.session_seconds;
        let art: Element<'_, Message> = if let Some(handle) = &app.game_art {
            image(handle.clone())
                .width(Fill)
                .height(176)
                .content_fit(ContentFit::Cover)
                .scale(1. + 0.075 * (1. - progress.min(1.)))
                .opacity(opacity)
                .border_radius(14)
                .into()
        } else {
            svg(svg::Handle::from_memory(
                include_bytes!("../../assets/icons/horizon.svg").as_slice(),
            ))
            .width(Fill)
            .height(176)
            .opacity(opacity)
            .content_fit(ContentFit::Cover)
            .into()
        };
        let custom = app
            .effective_config()
            .preferences
            .profiles
            .contains_key(&game.id);
        let info = column![
            row![
                icon(GAMES, 18, Some(theme::SUCCESS)),
                title("NOW PLAYING").size(12).color(theme::SUCCESS)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            heading(&game.name).size(27),
            muted(format!(
                "{}   ·   {} replay",
                game.platform,
                if custom { "Custom" } else { "Default" }
            )),
            row![
                text(format!(
                    "{:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                ))
                .size(21)
                .font(Font::MONOSPACE),
                muted("this session")
            ]
            .spacing(10)
            .align_y(Alignment::Center)
        ]
        .spacing(9);
        let inset = 12. * (1. - progress);
        container(
            row![
                container(info)
                    .width(iced::Length::FillPortion(5))
                    .padding(iced::Padding {
                        top: 12.,
                        bottom: 12.,
                        left: 22. + inset,
                        right: 16. - inset
                    }),
                container(
                    iced::widget::stack![Space::new().width(Fill).height(176), art]
                        .clip(true)
                        .height(176)
                )
                .width(iced::Length::FillPortion(5))
            ]
            .align_y(Alignment::Center),
        )
        .style(theme::session)
        .padding(2)
        .width(Fill)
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
                .opacity(opacity)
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
                    muted(if app.presentation.deferred {
                        "New clips appear after gameplay. Open Library to view them now."
                    } else {
                        "Save your first clip to see it here."
                    })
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
            title(if app.presentation.deferred {
                "Recent clips · refresh paused"
            } else {
                "Recent clips"
            }),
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
