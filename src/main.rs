mod app;
mod config;
mod desktop;
mod discord;
mod editor;
mod games;
mod hotkeys;
mod library;
mod message;
mod player;
mod presentation;
mod recorder;
mod theme;
mod ui;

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
                println!("ClipForge {}", env!("CARGO_PKG_VERSION"));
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
                    "clipforge [--setup | --version | register | doctor | home-check | library-check | games-check | start | long-toggle | save | stop | status | open | quit | --background]"
                );
                Ok(())
            }
            command => {
                let action = recorder::Action::parse(command)
                    .ok_or("Unknown command. Run clipforge --help.")?;
                println!("{}", recorder::cli(&paths, action)?);
                Ok(())
            }
        };
    }
    if setup
        && paths.runtime.join("control.sock").exists()
        && recorder::cli(&paths, recorder::Action::Status).is_ok()
    {
        return Err("Quit ClipForge before running setup again.".into());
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
    let app_theme = theme::clipforge();
    iced::daemon(
        move || App::new(paths.clone(), background, setup),
        App::update,
        app_view,
    )
    .title(|_: &App, _| "ClipForge".to_owned())
    .theme(move |_: &App, _| app_theme.clone())
    .subscription(|app| {
        if app.setup {
            return window::close_requests().map(message::Message::CloseRequested);
        }
        Subscription::batch([
            hotkeys::subscription(app),
            presentation::clock(app),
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
            .name_prefix("clipforge-task-")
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
