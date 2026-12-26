use super::components::*;
use crate::{app::App, games, message::Message, theme};
use iced::widget::{Space, button, column, row, text, text_input};
use iced::{Alignment, Element, Fill};

pub fn statistics(app: &App) -> Element<'_, Message> {
    let total = games::duration_label(app.games.total_time());
    let clips: u64 = app.games.stats.iter().map(|game| game.clips).sum();
    let mut content = column![
        panel(
            row![
                column![muted("Play time"), heading(total)]
                    .spacing(4)
                    .width(Fill),
                column![muted("Games"), heading(app.games.stats.len().to_string())]
                    .spacing(4)
                    .width(Fill),
                column![muted("Game clips"), heading(clips.to_string())]
                    .spacing(4)
                    .width(Fill),
            ]
            .spacing(12)
        )
        .style(theme::session)
        .padding(22)
    ]
    .spacing(10)
    .width(Fill);
    if let Some(error) = &app.games.error {
        content = content.push(text(error).size(14).color(theme::WARNING));
    }
    if app.games.stats.is_empty() {
        content = content.push(empty(
            GAMES,
            "No game activity yet",
            "Launch a game while MangoClips is running to start tracking play time.",
        ));
    }
    let max_time = app
        .games
        .stats
        .iter()
        .map(|s| s.seconds)
        .max()
        .unwrap_or(1)
        .max(1);
    for stat in app.games.stats.iter() {
        let active = app.games.running.iter().any(|game| game.id == stat.game.id);
        let id = &stat.game.id;
        let editing =
            app.profile_game.as_ref() == Some(id) && app.page == crate::message::Page::Games;
        let mut body =
            column![
                row![
                    icon(
                        GAMES,
                        28,
                        Some(if active { theme::SUCCESS } else { theme::MUTED })
                    ),
                    column![
                        title(stat.game.name.clone()),
                        muted(format!(
                            "{}{}",
                            stat.game.platform,
                            if active { " · Playing" } else { "" }
                        )),
                        iced::widget::progress_bar(0.0..=1., stat.seconds as f32 / max_time as f32)
                            .length(Fill)
                            .girth(4)
                    ]
                    .spacing(6)
                    .width(Fill),
                    column![
                        text(games::duration_label(stat.seconds)).size(18),
                        muted(format!("{} clips", stat.clips))
                    ]
                    .spacing(3),
                    button(if editing {
                        "Done"
                    } else if app.draft.preferences.profiles.contains_key(id) {
                        "Custom"
                    } else {
                        "Replay"
                    })
                    .padding(8)
                    .style(theme::secondary)
                    .on_press(Message::EditProfile(id.clone())),
                    button("Clips").style(theme::secondary).padding(8).on_press(
                        Message::GameFilter(super::GameFilter::Game(stat.game.clone()))
                    ),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
            ]
            .spacing(12);
        if editing {
            let profile = app.draft.replay_profile(Some(id));
            let first = id.clone();
            let second = id.clone();
            body=body.push(row![
                choice("Clip seconds",crate::config::REPLAY_LENGTHS,profile.seconds,move|seconds|Message::SetProfile(first.clone(),Some(crate::config::ReplayProfile{seconds,..profile}))),
                choice("FPS",crate::config::FRAME_RATES,profile.fps,move|fps|Message::SetProfile(second.clone(),Some(crate::config::ReplayProfile{fps,..profile}))),
                button("Use defaults").padding(10).style(theme::secondary).on_press(Message::SetProfile(id.clone(),None))
            ].spacing(10).align_y(Alignment::End)).push(muted("Applies next time Instant Replay starts. Full recordings keep global settings."));
        }
        content = content.push(panel(body));
    }
    content.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    column![
        row![if let Some(game) = app.games.primary() {title(format!("Playing  ·  {}", game.name)).color(theme::SUCCESS)} else {title("Play history")}, Space::new().width(Fill), button("Refresh").style(theme::secondary).padding(9).on_press(Message::RefreshGames)].align_y(Alignment::Center),
        statistics(app),
        panel(column![title("Add a native game"), muted("Steam, Proton, Lutris and Heroic are detected automatically. Add an executable for other games."), row![text_input("Game name (optional)", &app.native_game_name).on_input(Message::NativeGameName).style(theme::input).padding(9).width(Fill), button(if app.adding_game {"Choosing…"} else {"Choose executable"}).style(theme::secondary).padding(10).on_press_maybe((!app.adding_game).then_some(Message::AddNativeGame))].spacing(8)].spacing(10)),
    ].spacing(14).width(Fill).into()
}
