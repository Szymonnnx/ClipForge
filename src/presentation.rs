//! No permanent UI timer. Subscribe only while something visible changes.
use crate::{app::App, message::Message};
use iced::{Subscription, futures::channel::mpsc, widget::image};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Presentation {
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

pub fn clock(app: &App) -> Subscription<Message> {
    let state = &app.presentation;
    if !app.visible() {
        return Subscription::none();
    }
    let ms = if state
        .toast
        .as_ref()
        .is_some_and(|(t, _, _)| t.elapsed().as_millis() < 240)
    {
        32
    } else if state.hover.is_some() {
        190
    } else if state.toast.is_some() || state.started.is_some() {
        1000
    } else {
        return Subscription::none();
    };
    Subscription::run_with(ms, |&millis: &u64| {
        let (mut tx, rx) = mpsc::channel(1);
        let _ = std::thread::Builder::new()
            .name("clipforge-visible-clock".into())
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
