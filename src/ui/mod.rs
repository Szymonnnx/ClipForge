mod components;
mod editor;
mod games;
mod home;
mod library;
mod overlay;
mod profile;
mod recording;
mod settings;
mod setup;
mod sidebar;
mod timeline;

use crate::{
    app::App,
    message::{Message, Page},
    theme,
};
use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Element, Fill, Padding};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameFilter {
    All,
    Unknown,
    Game(crate::games::Game),
}

impl std::fmt::Display for GameFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::All => "All games",
            Self::Unknown => "Unknown game",
            Self::Game(game) => &game.name,
        })
    }
}

pub const PAGE_SCROLL: &str = "page-content";

pub fn view(app: &App) -> Element<'_, Message> {
    if app.setup {
        return setup::view(app);
    }
    let body = if app.presentation.compact {
        overlay::compact(app)
    } else {
        full(app)
    };
    overlay::wrap(app, body)
}

fn full(app: &App) -> Element<'_, Message> {
    if let Some(clip) = &app.editor {
        return editor::view(app, clip);
    }
    let page = match app.page {
        Page::Home => home::view(app),
        Page::Library => library::view(app),
        Page::Recording => recording::view(app),
        Page::Games => games::view(app),
        Page::Profile => profile::view(app),
        Page::Settings => settings::view(app),
    };

    let has_preferences = matches!(app.page, Page::Recording | Page::Settings)
        || (app.page == Page::Games && app.dirty());
    let mut content = column![].spacing(12).width(Fill);
    if let Some((message, is_error)) = &app.feedback
        && !has_preferences
    {
        let color = if *is_error {
            theme::WARNING
        } else {
            theme::SUCCESS
        };
        content = content.push(components::panel(text(message).size(14).color(color)));
    }
    content = content.push(page);

    let offset = 9. * (1. - crate::presentation::entrance(app));
    let scroll = scrollable(
        container(
            container(content)
                .width(Fill)
                .max_width(1064)
                .padding(iced::Padding {
                    top: 12. + offset,
                    bottom: 12. - offset,
                    left: 22.,
                    right: 22.,
                }),
        )
        .center_x(Fill),
    )
    .id(PAGE_SCROLL)
    .width(Fill)
    .height(Fill);

    let scroll =
        if matches!(app.page, Page::Library | Page::Home) && app.presentation.hover.is_some() {
            scroll.on_scroll(|_| Message::Scrolled)
        } else {
            scroll
        };
    let label = match app.page {
        Page::Home => "Home",
        Page::Library => "Library",
        Page::Recording => "Recording",
        Page::Games => "Games",
        Page::Profile => "Profile",
        Page::Settings => "Settings",
    };
    let top = container(
        container(
            row![
                components::heading(label),
                Space::new().width(Fill),
                if matches!(app.updates, crate::updates::State::Available(_))
                    && app.page != Page::Settings
                {
                    container(
                        iced::widget::button(text("Update available").size(13))
                            .padding([8, 12])
                            .style(theme::primary)
                            .on_press(Message::Navigate(Page::Settings)),
                    )
                    .padding(iced::Padding::default().right(10))
                } else {
                    container(Space::new().width(0))
                },
                iced::widget::button(text("Compact").size(13))
                    .padding([8, 12])
                    .style(theme::secondary)
                    .on_press(Message::Compact),
                Space::new().width(12),
                profile::avatar_button(app),
            ]
            .align_y(iced::Alignment::Center),
        )
        .width(Fill)
        .max_width(1020),
    )
    .center_x(Fill)
    .padding([16, 22]);
    let mut main = column![top, scroll].width(Fill).height(Fill);
    if has_preferences {
        main = main.push(
            container(
                container(components::save_bar(app))
                    .width(Fill)
                    .max_width(1064)
                    .padding(Padding {
                        top: 0.0,
                        right: 22.0,
                        bottom: 16.0,
                        left: 22.0,
                    }),
            )
            .center_x(Fill),
        );
    }

    row![
        sidebar::view(
            crate::presentation::entrance(app),
            app.page,
            &app.replay,
            app.long_recording,
            app.voice.ready
        ),
        main
    ]
    .height(Fill)
    .width(Fill)
    .into()
}
