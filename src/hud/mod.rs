//! A notification owns its own short-lived display connection. It never needs a
//! game window handle, a keyboard grab, or a permanent animation thread.
mod card;
mod wayland;
mod x11;

use crate::{
    config::{Overlay, Preferences},
    library,
};
use iced::widget::image::Handle;
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: usize = 384;
const H: usize = 96;
#[cfg(test)]
const LIFE: f32 = 3.2;
const MARGIN: i32 = 22;
#[cfg(test)]
const DISTANCE: i32 = W as i32 + MARGIN;
static LATEST: AtomicU64 = AtomicU64::new(0);
static ACTIVE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct Notice {
    pub path: PathBuf,
    pub game: Option<String>,
    pub display: String,
    pub long: bool,
}
pub struct Options {
    position: Overlay,
    motion: bool,
    width: usize,
    life: f32,
    cache: PathBuf,
    id: u64,
}
impl Options {
    pub fn new(p: &Preferences, cache: &Path) -> Self {
        Self {
            position: p.overlay,
            motion: !p.reduce_motion,
            width: p.overlay_size.width(),
            life: p.overlay_time.ms() as f32 / 1000.,
            cache: cache.into(),
            id: LATEST.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }
    fn current(&self) -> bool {
        LATEST.load(Ordering::Relaxed) == self.id
    }

    // Limit expensive updates to the spring entrance and the exit. In between
    // only the thin timer moves. A new clip supersedes the current panel.
    fn animate(&self, mut draw: impl FnMut(i32, f32, f32) -> Result<()>) -> Result<()> {
        let start = Instant::now();
        while self.current() {
            let t = start.elapsed().as_secs_f32();
            if t >= self.life {
                break;
            }
            if self.motion {
                let (offset, progress) = motion(t, self.life, self.width);
                draw(offset, progress, t)?;
                thread::sleep(Duration::from_millis(
                    if (0.55..self.life - 0.3).contains(&t) {
                        80
                    } else {
                        16
                    },
                ));
            } else {
                draw(0, 1., 1.)?;
                while self.current() && start.elapsed().as_secs_f32() < self.life {
                    thread::sleep(Duration::from_millis(100));
                }
                break;
            }
        }
        Ok(())
    }
}

fn motion(t: f32, life: f32, width: usize) -> (i32, f32) {
    let enter = 1. - crate::presentation::spring(t);
    let exit = ((t - life + 0.26) / 0.26).clamp(0., 1.).powi(3);
    (
        ((enter + exit) * (width as i32 + MARGIN) as f32).round() as i32,
        (1. - t / life).clamp(0., 1.),
    )
}

struct Content {
    title: &'static str,
    game: String,
    duration: String,
    image: Option<Handle>,
    display: String,
}
impl Content {
    fn saved(notice: Notice, cache: &Path) -> Self {
        let path = &notice.path;
        let duration = library::probe(path);
        let image = path.metadata().ok().and_then(|meta| {
            let modified = meta
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            library::load_thumbnail(cache, path, meta.len(), modified)
        });
        Self {
            title: if notice.long {
                "Recording saved"
            } else {
                "Clip saved"
            },
            game: notice.game.unwrap_or_else(|| "Desktop".into()),
            duration: if duration > 0. {
                library::duration_label(duration)
            } else {
                "".into()
            },
            image,
            display: notice.display,
        }
    }

    fn demo() -> Self {
        Self {
            title: "Overlay preview",
            game: "Midnight Circuit".into(),
            duration: "1:00".into(),
            image: None,
            display: String::new(),
        }
    }

    fn desktop(&self, life: f32) -> Result<()> {
        let temp = tempfile::Builder::new().suffix(".png").tempfile()?;
        let icon = if let Some(Handle::Rgba {
            pixels,
            width,
            height,
            ..
        }) = &self.image
        {
            let mut png = png::Encoder::new(temp.as_file(), *width, *height);
            png.set_color(png::ColorType::Rgba);
            png.set_compression(png::Compression::Fast);
            png.write_header()?.write_image_data(pixels)?;
            temp.path()
        } else {
            Path::new("mangoclips")
        };
        let game = self
            .game
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let status = Command::new("timeout")
            .args([
                "4s",
                "notify-send",
                "--app-name=MangoClips",
                &format!("--expire-time={}", (life * 1000.).round() as u32),
                "--hint=boolean:transient:true",
                "--icon",
            ])
            .arg(icon)
            .arg("--")
            .arg(self.title)
            .arg(format!("{game}   {}", self.duration))
            .status()?;
        if !status.success() {
            return Err("Desktop notification failed".into());
        }
        Ok(())
    }
}

fn show(opts: &Options, content: &Content) -> std::result::Result<String, String> {
    if !opts.current() {
        return Ok("Replaced by a newer notification.".into());
    }
    if opts.position != Overlay::Desktop {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let result = if wayland {
            wayland::show(opts, content)
        } else {
            x11::show(opts, content)
        };
        match result {
            Ok(()) => {
                return Ok(if wayland {
                    "Wayland overlay shown."
                } else {
                    "X11 overlay shown."
                }
                .into());
            }
            Err(e) => tracing::warn!(%e,"Overlay unavailable, trying desktop notification"),
        }
    }
    content
        .desktop(opts.life)
        .map(|_| "Sent a system notification.".into())
        .map_err(|e| {
            format!("Cannot display notification. Check your desktop and notify-send ({e}).")
        })
}

pub fn launch(options: Options, notice: Notice) {
    spawn(options, move |cache| Content::saved(notice, cache));
}

pub fn status(options: Options, title: &'static str, game: String, display: String) {
    spawn(options, move |_| Content {
        title,
        game,
        display,
        image: None,
        duration: String::new(),
    });
}

fn spawn(options: Options, build: impl FnOnce(&Path) -> Content + Send + 'static) {
    if let Err(e) = thread::Builder::new()
        .name("mangoclips-overlay".into())
        .spawn(move || {
            let Ok(_guard) = ACTIVE.lock() else { return };
            if !options.current() {
                return;
            }
            if let Err(e) = show(&options, &build(&options.cache)) {
                tracing::warn!(%e)
            }
        })
    {
        tracing::warn!(%e,"Cannot start overlay")
    }
}

pub fn preview(options: Options, display: String) -> std::result::Result<String, String> {
    let _guard = ACTIVE.lock().map_err(|_| "Overlay unavailable")?;
    show(
        &options,
        &Content {
            display,
            ..Content::demo()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_saved_media_and_reuses_the_library_thumbnail() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test clip.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=5",
                "-t",
                "2",
                "-c:v",
                "mpeg4",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let notice = Notice {
            path,
            game: Some("Orbit".into()),
            long: false,
            display: "DP-1".into(),
        };
        let clip = Content::saved(notice.clone(), temp.path());
        assert_eq!(
            (clip.title, clip.game.as_str(), clip.duration.as_str()),
            ("Clip saved", "Orbit", "0:02")
        );
        assert!(clip.image.is_some());
        let cache = temp.path().join("thumbnails");
        let thumb = cache.read_dir().unwrap().next().unwrap().unwrap().path();
        let modified = thumb.metadata().unwrap().modified().unwrap();
        let recording = Content::saved(
            Notice {
                long: true,
                game: None,
                ..notice
            },
            temp.path(),
        );
        assert_eq!(recording.title, "Recording saved");
        assert_eq!(recording.game, "Desktop");
        assert_eq!(recording.display, "DP-1");
        assert!(recording.image.is_some());
        assert_eq!(thumb.metadata().unwrap().modified().unwrap(), modified);
    }

    #[test]
    fn motion_settles_and_counts_down() {
        for time in crate::config::OverlayTime::ALL {
            for size in crate::config::OverlaySize::ALL {
                let t = time.ms() as f32 / 1000.;
                let w = size.width();
                assert_eq!(motion(t / 2., t, w), (0, 0.5));
                assert_eq!(motion(t, t, w), (w as i32 + MARGIN, 0.));
            }
        }
        let motion = |t| motion(t, LIFE, W);
        assert_eq!(motion(0.), (DISTANCE, 1.));
        assert_eq!(motion(1.).0, 0);
        assert!(motion(0.23).0 < 0);
        assert_eq!(motion(LIFE), (DISTANCE, 0.));
    }
}
