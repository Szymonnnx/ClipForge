use super::{GameFilter, components::*};
use crate::{app::App, library, message::Message, theme};
use iced::widget::{Space, button, column, container, image, row, text, text_input, toggler};
use iced::{Alignment, ContentFit, Element, Fill};

pub fn view(app: &App) -> Element<'_, Message> {
    let game_filters = &app.game_filters;
    let mut content = column![
        row![
            title(format!("{} clips", app.clip_order.len())),
            Space::new().width(Fill),
            button("+ Import")
                .style(theme::primary)
                .padding(10)
                .on_press(Message::ImportClip),
            button("Open folder")
                .style(theme::secondary)
                .padding(10)
                .on_press(Message::OpenClipFolder),
            button("Refresh")
                .style(theme::secondary)
                .padding(10)
                .on_press(Message::RefreshLibrary)
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text_input("Search clips", &app.library_search)
                .on_input(Message::LibrarySearch)
                .padding(10)
                .style(theme::input),
            choice(
                "Game",
                game_filters.as_slice(),
                app.game_filter.clone(),
                Message::GameFilter
            ),
            choice(
                "Sort",
                vec!["Newest".to_owned(), "Name".to_owned(), "Largest".to_owned()],
                app.library_sort.clone(),
                Message::LibrarySort
            ),
        ]
        .spacing(12)
        .align_y(Alignment::End),
        row![
            toggler(app.favorites_only)
                .label("Favorites only")
                .on_toggle(Message::FavoritesOnly),
            Space::new().width(Fill),
            muted(if app.library_loading {
                "Loading clips…"
            } else if app.thumbnails_loading {
                "Loading previews…"
            } else {
                ""
            })
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(14)
    .width(Fill);
    if let Some((notice, error)) = &app.export_notice {
        content = content.push(
            text(notice)
                .color(if *error {
                    theme::WARNING
                } else {
                    theme::SUCCESS
                })
                .size(14),
        );
    }
    if let Some(error) = &app.library_error {
        content = content.push(text(error).color(theme::WARNING).size(14));
    }
    if let Some(path) = &app.selected_clip {
        let selected_game = app
            .clips
            .iter()
            .find(|clip| &clip.path == path)
            .and_then(|clip| clip.game.clone())
            .map_or(GameFilter::Unknown, GameFilter::Game);
        let mut selected = column![title(
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
        )]
        .spacing(10);
        selected = selected.push(row![
            button("Open editor")
                .padding(9)
                .style(theme::primary)
                .on_press(Message::PlayClip(path.clone())),
            Space::new().width(Fill),
            button("Done")
                .padding(9)
                .style(theme::secondary)
                .on_press(Message::DismissClip)
        ]);
        selected = selected.push(
            row![
                text_input("Clip name", &app.rename_text)
                    .on_input(Message::RenameText)
                    .padding(8)
                    .style(theme::input),
                button("Rename")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::RenameClip),
                button("Open file")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::OpenClip(path.clone())),
                button("Delete")
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::ConfirmDelete),
            ]
            .spacing(8),
        );
        selected = selected.push(choice(
            "Assigned game",
            game_filters
                .iter()
                .filter(|filter| **filter != GameFilter::All)
                .cloned()
                .collect::<Vec<_>>(),
            selected_game,
            Message::AssignClipGame,
        ));
        if app.confirm_delete {
            selected = selected.push(
                row![
                    text("Permanently delete this clip?").color(theme::WARNING),
                    button("Delete clip")
                        .padding(8)
                        .style(theme::stop)
                        .on_press(Message::DeleteClip),
                    button("Cancel")
                        .padding(8)
                        .style(theme::secondary)
                        .on_press(Message::CancelDelete)
                ]
                .spacing(8),
            );
        }
        content = content.push(panel(selected));
    }
    let clips = &app.clip_order;
    let total = clips.len();
    let pages = total.div_ceil(library::PAGE_SIZE).max(1);
    if pages > 1 {
        content = content.push(
            row![
                muted(format!("{total} clips")),
                Space::new().width(Fill),
                button("Previous")
                    .style(theme::secondary)
                    .padding(7)
                    .on_press_maybe(
                        (app.library_page > 0).then(|| Message::LibraryPage(app.library_page - 1))
                    ),
                muted(format!("{} / {pages}", app.library_page + 1)),
                button("Next")
                    .style(theme::secondary)
                    .padding(7)
                    .on_press_maybe(
                        (app.library_page + 1 < pages)
                            .then(|| Message::LibraryPage(app.library_page + 1))
                    )
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if clips.is_empty() && !app.library_loading {
        content = content.push(empty(
            LIBRARY,
            "No clips found",
            "Save or import a video to add it to your library.",
        ));
    }
    let visible = clips
        .iter()
        .skip(app.library_page * library::PAGE_SIZE)
        .take(library::PAGE_SIZE)
        .map(|&i| &app.clips[i]);
    content.push(cards(app, visible, false)).into()
}

fn short(value: &str, limit: usize) -> String {
    if value.chars().nth(limit).is_some() {
        let suffix = value
            .char_indices()
            .rev()
            .nth(7)
            .map_or(value.len(), |(i, _)| i);
        format!(
            "{}…{}",
            value.chars().take(limit - 9).collect::<String>(),
            &value[suffix..]
        )
    } else {
        value.to_owned()
    }
}

pub fn cards<'a>(
    app: &App,
    clips: impl Iterator<Item = &'a library::Clip>,
    compact: bool,
) -> Element<'a, Message> {
    use iced::widget::{Grid, stack};
    let mut grid = Grid::new().fluid(350).spacing(14).height(iced::Shrink);
    for clip in clips {
        let preview: Element<'_, Message> = if let Some(handle) = app.presentation.thumbnail(clip) {
            image(handle.clone())
                .width(Fill)
                .height(Fill)
                .border_radius(10)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            container(icon(LIBRARY, 28, Some(theme::MUTED)))
                .center(Fill)
                .into()
        };
        let badge = container(text(library::duration_label(clip.duration)).size(12))
            .padding([4, 7])
            .style(theme::overlay);
        let play = container(icon(
            include_bytes!("../../assets/icons/play.svg"),
            14,
            Some(theme::TEXT),
        ))
        .padding(5)
        .style(theme::overlay);
        let strip =
            container(row![play, Space::new().width(Fill), badge].align_y(Alignment::Center))
                .padding(8)
                .align_bottom(Fill);
        let cover =
            button(
                stack![preview, strip]
                    .width(Fill)
                    .height(if compact { 122 } else { 148 }),
            )
            .width(Fill)
            .padding(1)
            .style(theme::thumbnail)
            .on_press(Message::PlayClip(clip.path.clone()));
        let cover = iced::widget::mouse_area(cover)
            .on_enter(Message::Hover(clip.path.clone(), true))
            .on_exit(Message::Hover(clip.path.clone(), false));
        let label = clip
            .game
            .as_ref()
            .map_or(clip.name.as_str(), |game| &game.name);
        let mut card = column![
            cover,
            title(short(label, 26)).size(15),
            muted(format!(
                "{}   ·   {:.1} MB",
                library::date_label(clip.modified),
                clip.size as f64 / 1e6
            ))
            .size(12)
        ]
        .spacing(7);
        if !compact {
            if clip.game.is_some() {
                card = card.push(muted(short(&clip.name, 26)).size(12));
            }
            card = card.push(
                row![
                    button(icon(
                        include_bytes!("../../assets/icons/star.svg"),
                        16,
                        Some(if clip.favorite {
                            theme::WARNING
                        } else {
                            theme::MUTED
                        })
                    ))
                    .padding(7)
                    .style(theme::secondary)
                    .on_press(Message::FavoriteClip(clip.path.clone(), !clip.favorite)),
                    Space::new().width(Fill),
                    button(text("Manage").size(13))
                        .padding([7, 9])
                        .style(theme::secondary)
                        .on_press(Message::SelectClip(clip.path.clone())),
                    button(text("Edit").size(13))
                        .padding([7, 11])
                        .style(theme::primary)
                        .on_press(Message::PlayClip(clip.path.clone()))
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        grid = grid.push(panel(card).padding(10));
    }
    grid.into()
}
