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
                vec![
                    "Newest".to_owned(),
                    "Name".to_owned(),
                    "Largest".to_owned(),
                    "By game".to_owned(),
                    "By day".to_owned()
                ],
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
            button(text("Select page").size(13))
                .padding([7, 10])
                .style(theme::secondary)
                .on_press_maybe((!app.clip_order.is_empty()).then_some(Message::SelectPage)),
            Space::new().width(6),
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
    if !app.marked.is_empty() {
        content = content.push(
            panel(
                row![
                    title(format!("{} selected", app.marked.len())).size(14),
                    Space::new().width(Fill),
                    button("Copy")
                        .padding(7)
                        .style(theme::primary)
                        .on_press(Message::CopyFiles(None)),
                    button("Favorite")
                        .padding(7)
                        .style(theme::secondary)
                        .on_press(Message::MarkFavorites(true)),
                    button("Unstar")
                        .padding(7)
                        .style(theme::secondary)
                        .on_press(Message::MarkFavorites(false)),
                    button("Clear")
                        .padding(7)
                        .style(theme::secondary)
                        .on_press(Message::ClearMarks)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .style(theme::session)
            .padding(10),
        );
    }
    if let Some(notice) = &app.transfer_notice {
        content = content.push(muted(notice).color(theme::HOVER));
    }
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
        .map(|&i| &app.clips[i])
        .collect::<Vec<_>>();
    let by_game = app.library_sort == "By game";
    if by_game || app.library_sort == "By day" {
        let label = |clip: &library::Clip| {
            if by_game {
                clip.game
                    .as_ref()
                    .map_or_else(|| "Unassigned".to_owned(), |g| g.name.clone())
            } else {
                library::date_label(clip.modified)
                    .chars()
                    .take(10)
                    .collect()
            }
        };
        for group in visible.chunk_by(|a, b| {
            if by_game {
                a.game.as_ref().map(|g| &g.id) == b.game.as_ref().map(|g| &g.id)
            } else {
                label(a) == label(b)
            }
        }) {
            content = content
                .push(title(label(group[0])).size(16).color(theme::HOVER))
                .push(cards(app, group.iter().copied(), false));
        }
    } else {
        content = content.push(cards(app, visible.into_iter(), false));
    }
    content.into()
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
        let marked = !compact && app.marked.contains(&clip.path);
        let glow = app
            .presentation
            .hover
            .as_ref()
            .filter(|(path, _)| *path == clip.path)
            .map_or(0., |(_, at)| crate::presentation::ease(*at, 0.16));

        let preview: Element<'_, Message> = if let Some(handle) = app.presentation.thumbnail(clip) {
            image(handle)
                .width(Fill)
                .height(Fill)
                .scale(1. + 0.045 * glow)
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
            14 + (glow * 4.) as u32,
            Some(theme::TEXT),
        ))
        .padding(5)
        .style(theme::overlay);
        let strip =
            container(row![play, Space::new().width(Fill), badge].align_y(Alignment::Center))
                .padding(8)
                .align_bottom(Fill);
        let mut layers = stack![Space::new().width(Fill).height(Fill), preview, strip];
        if glow > 0. && !app.presentation.frames.is_empty() {
            let progress =
                (app.presentation.frame + 1) as f32 / app.presentation.frames.len() as f32;
            layers = layers.push(
                container(
                    iced::widget::progress_bar(0.0..=1., progress)
                        .girth(3)
                        .length(Fill),
                )
                .align_bottom(Fill),
            );
        }
        let cover = button(
            layers
                .clip(true)
                .width(Fill)
                .height(if compact { 122 } else { 148 }),
        )
        .width(Fill)
        .padding(1)
        .style(theme::thumbnail)
        .on_press(if !compact && !app.marked.is_empty() {
            Message::Mark(clip.path.clone())
        } else {
            Message::PlayClip(clip.path.clone())
        });
        let cover = iced::widget::mouse_area(cover)
            .on_enter(Message::Hover(clip.path.clone(), true))
            .on_exit(Message::Hover(clip.path.clone(), false));
        let label = clip
            .game
            .as_ref()
            .map_or(clip.name.as_str(), |game| &game.name);
        let mut card = column![
            cover,
            row![
                title(short(label, 26)).size(15).width(Fill),
                if compact {
                    Element::from(Space::new().width(0))
                } else {
                    iced::widget::checkbox(marked)
                        .size(18)
                        .on_toggle(move |_| Message::Mark(clip.path.clone()))
                        .into()
                }
            ]
            .align_y(Alignment::Center),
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
                    iced::widget::tooltip(
                        button(icon(
                            include_bytes!("../../assets/icons/copy.svg"),
                            16,
                            Some(theme::TEXT)
                        ))
                        .padding(7)
                        .style(theme::secondary)
                        .on_press(Message::CopyFiles(Some(clip.path.clone()))),
                        text("Copy file").size(13),
                        iced::widget::tooltip::Position::Top
                    )
                    .style(theme::panel),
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
        grid = grid.push(panel(card).padding(11).style(move |t| {
            let mut style = if marked {
                theme::session(t)
            } else {
                theme::panel(t)
            };
            if marked || glow > 0. {
                let amount = if marked { 1. } else { glow };
                style.border.color = theme::accent_mix(theme::BORDER, amount);
                style.shadow = iced::Shadow {
                    color: iced::Color {
                        a: 0.14 * amount,
                        ..theme::ACCENT
                    },
                    offset: iced::Vector::new(0., 3.),
                    blur_radius: 12. * amount,
                };
            }
            style
        }));
    }
    grid.into()
}
