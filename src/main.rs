mod app;
mod config;
mod desktop;
mod discord;
mod editor;
mod games;
mod hotkeys;
mod hud;
mod library;
mod message;
mod player;
mod presentation;
mod recorder;
mod theme;
mod ui;
mod updates;
mod voice;

use app::App;
use config::Paths;
use iced::{Subscription, window};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();

    let paths = Paths::discover()?;
    let command = std::env::args().nth(1);
    let setup = command.as_deref() == Some("--setup");
    let background = command.as_deref() == Some("--background");
    if let Some(command) = command
        .as_ref()
        .filter(|command| !matches!(command.as_str(), "open" | "--background" | "--setup"))
    {
        return match command.as_str() {
            "--version" => {
                println!("MangoClips {}", env!("CARGO_PKG_VERSION"));
                Ok(())
            }
            "register" => {
                let config = config::Config::load(&paths.config)?
                    .unwrap_or_else(|| config::Config::defaults(&paths));
                desktop::install(&paths, &config.preferences)?;
                Ok(())
            }
            "library-check" | "home-check" => {
                let config = config::Config::load(&paths.config)?
                    .unwrap_or_else(|| config::Config::defaults(&paths));
                let now = std::time::Instant::now();
                let clips = library::scan_folder(
                    std::path::Path::new(&config.clips_directory),
                    &paths.data,
                    command == "home-check",
                )?;
                let thumbnails = clips
                    .iter()
                    .take(library::PAGE_SIZE)
                    .filter(|clip| {
                        library::load_thumbnail(&paths.cache, &clip.path, clip.size, clip.modified)
                            .is_some()
                    })
                    .count();
                println!(
                    "{} clips, {thumbnails} visible thumbnails, {:.2}s",
                    clips.len(),
                    now.elapsed().as_secs_f64()
                );
                Ok(())
            }
            "games-check" => {
                let (count, cold, warm) = games::benchmark(&paths.data);
                println!(
                    "{count} active games, initial scan {cold:.2} ms, cached scan {warm:.2} ms average"
                );
                Ok(())
            }
            "doctor" => {
                let info = recorder::doctor()?;
                println!("GPU Screen Recorder {}", info.version);
                println!("GPU: {}", info.model);
                for codec in info.supported_codecs() {
                    if let Some(encoder) = info.encoder_label(codec) {
                        println!("Encoder: {encoder}");
                    }
                }
                for source in info.sources {
                    println!("Capture source: {source}");
                }
                Ok(())
            }
            "--help" | "-h" => {
                println!(
                    "mangoclips [--setup | --version | register | doctor | home-check | library-check | games-check | start | long-toggle | save | stop | status | open | quit | --background]"
                );
                Ok(())
            }
            command => {
                let action = recorder::Action::parse(command)
                    .ok_or("Unknown command. Run mangoclips --help.")?;
                println!("{}", recorder::cli(&paths, action)?);
                Ok(())
            }
        };
    }
    if setup
        && paths.runtime.join("control.sock").exists()
        && recorder::cli(&paths, recorder::Action::Status).is_ok()
    {
        return Err("Quit MangoClips before running setup again.".into());
    }
    if !background
        && paths.runtime.join("control.sock").exists()
        && recorder::cli(&paths, recorder::Action::Open).is_ok()
    {
        return Ok(());
    }
    if background
        && paths.runtime.join("control.sock").exists()
        && recorder::cli(&paths, recorder::Action::Status).is_ok()
    {
        return Ok(());
    }
    let app_theme = theme::mangoclips();
    iced::daemon(
        move || App::new(paths.clone(), background, setup),
        App::update,
        app_view,
    )
    .title(|_: &App, _| "MangoClips".to_owned())
    .theme(move |_: &App, _| app_theme.clone())
    .subscription(|app| {
        Subscription::batch([
            if app.setup {
                Subscription::none()
            } else {
                hotkeys::subscription(app)
            },
            presentation::clock(app),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Window(window::Event::Focused) => {
                    Some(message::Message::Focused(true))
                }
                iced::Event::Window(window::Event::Unfocused) => {
                    Some(message::Message::Focused(false))
                }
                iced::Event::Window(window::Event::FileDropped(path)) => {
                    Some(message::Message::Dropped(path))
                }
                _ => None,
            }),
            window::close_requests().map(message::Message::CloseRequested),
        ])
    })
    .executor::<SmallExecutor>()
    .run()?;

    Ok(())
}

fn app_view(app: &App, _: window::Id) -> iced::Element<'_, message::Message> {
    app.view()
}

struct SmallExecutor(iced::futures::executor::ThreadPool);
impl iced::Executor for SmallExecutor {
    fn new() -> Result<Self, iced::futures::io::Error> {
        iced::futures::executor::ThreadPoolBuilder::new()
            .pool_size(4)
            .name_prefix("mangoclips-task-")
            .create()
            .map(Self)
    }
    fn spawn(&self, future: impl std::future::Future<Output = ()> + Send + 'static) {
        self.0.spawn_ok(future);
    }
    fn block_on<T>(&self, future: impl std::future::Future<Output = T>) -> T {
        iced::futures::executor::block_on(future)
    }
}

// Only on large, infrequent teardown boundaries. Avoid changing the allocator
// policy for other libraries, or trimming in the frame and recording loops.
fn release_unused_pages() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}
