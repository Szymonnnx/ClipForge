//! No permanent UI timer. Subscribe only while something visible changes.
use crate::{app::App, message::Message};
use iced::{Subscription, futures::channel::mpsc, widget::image};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Presentation {
    pub scrolled: Option<Instant>,
    pub entered: Option<Instant>,
    pub deferred: bool,
    pub last_frame: Option<Instant>,
    pub compact: bool,
    pub source: Option<String>,
    pub previous_size: Option<iced::Size>,
    pub started: Option<Instant>,
    pub toast: Option<(Instant, PathBuf, bool)>,
    pub hover: Option<(PathBuf, Instant)>,
    pub frames: Vec<image::Handle>,
    pub frame: usize,
    pub requested: bool,
    pub generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
}
impl Presentation {
    pub fn clear(&mut self) {
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.hover = None;
        self.frames.clear();
        self.requested = false;
        self.frame = 0;
        self.last_frame = None;
    }
    pub fn elapsed(&self) -> String {
        let n = self.started.map_or(0, |t| t.elapsed().as_secs());
        format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    }
    pub fn thumbnail(&self, clip: &crate::library::Clip) -> Option<image::Handle> {
        if self
            .hover
            .as_ref()
            .is_some_and(|(path, _)| *path == clip.path)
            && let Some(frame) = self.frames.get(self.frame)
        {
            return Some(frame.clone());
        }
        clip.thumbnail.clone()
    }
}

pub fn ease(start: Instant, duration: f32) -> f32 {
    1. - (1. - (start.elapsed().as_secs_f32() / duration).min(1.)).powi(3)
}

// A short overshoot, then a soft landing with zero final velocity.
pub fn spring(seconds: f32) -> f32 {
    let x = (seconds / 0.36).clamp(0., 1.);
    1. - (1. - x).powi(2) * (1. - 2.4 * x)
}

pub fn entrance(app: &App) -> f32 {
    if app.lean() || app.effective_config().preferences.reduce_motion {
        return 1.;
    }
    app.presentation
        .entered
        .map_or(1., |t| spring(t.elapsed().as_secs_f32()))
}

pub fn clock(app: &App) -> Subscription<Message> {
    let state = &app.presentation;
    if !app.visible() || app.setup {
        return Subscription::none();
    }
    let animated = !app.lean() && !app.effective_config().preferences.reduce_motion;
    let life = u128::from(app.effective_config().preferences.overlay_time.ms());
    let toast = state
        .toast
        .as_ref()
        .map(|(at, _, _)| at.elapsed().as_millis());
    if animated
        && (state
            .entered
            .is_some_and(|at| at.elapsed().as_millis() < 370)
            || state
                .hover
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed().as_millis() < 170)
            || toast.is_some_and(|t| !(370..life - 200).contains(&t)))
    {
        return iced::window::frames().map(|_| Message::Pulse);
    }
    let ms = if toast.is_some() && animated {
        80
    } else if state.hover.is_some() && (!state.requested || !state.frames.is_empty()) {
        190
    } else if toast.is_some()
        || (state.started.is_some() && (state.compact || app.page == crate::message::Page::Home))
    {
        1000
    } else {
        return Subscription::none();
    };
    Subscription::run_with(ms, |&millis: &u64| {
        let (mut tx, rx) = mpsc::channel(1);
        let _ = std::thread::Builder::new()
            .name("mangoclips-visible-clock".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(millis));
                    if let Err(e) = tx.try_send(Message::Pulse)
                        && e.is_disconnected()
                    {
                        break;
                    }
                }
            });
        rx
    })
}
