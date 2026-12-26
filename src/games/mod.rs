mod artwork;
pub use artwork::load as artwork;
mod detect;

use crate::{config::Paths, discord, library};
use iced::futures::channel::mpsc as events;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, RwLock, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(3);
const FLUSH: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GameStat {
    #[serde(flatten)]
    pub game: Game,
    pub seconds: u64,
    pub clips: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub running: Vec<Game>,
    pub stats: Arc<[GameStat]>,
    pub error: Option<String>,
    pub presence_status: String,
    pub session_seconds: u64,
}

impl Snapshot {
    pub fn primary(&self) -> Option<&Game> {
        self.running.last()
    }
    pub fn total_time(&self) -> u64 {
        self.stats.iter().map(|g| g.seconds).sum()
    }
}

pub type Shared = Arc<RwLock<Snapshot>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub executable: PathBuf,
    pub game: Game,
}

pub fn load_rules(data: &Path) -> Vec<Rule> {
    fs::read(data.join("native-games.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn add_native_game(data: &Path, name: &str) -> Result<Option<Game>, String> {
    let Some(path) = crate::desktop::pick("Choose the game's executable", None, false)? else {
        return Ok(None);
    };
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    if !path.is_file() || !path.is_absolute() {
        return Err("Choose an actual game executable.".into());
    }
    let name = if name.trim().is_empty() {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        name.trim().to_owned()
    };
    if name.is_empty() || name.len() > 200 || name.chars().any(char::is_control) {
        return Err("Choose a valid game name.".into());
    }
    let game = Game {
        id: format!("native:{}", path.display()),
        name,
        platform: "Linux".into(),
    };
    let mut rules = load_rules(data);
    rules.retain(|rule| rule.executable != path);
    rules.push(Rule {
        executable: path,
        game: game.clone(),
    });
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(data).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut file, &rules).map_err(|e| e.to_string())?;
    file.persist(data.join("native-games.json"))
        .map_err(|e| e.to_string())?;
    library::register_game(data, &game)?;
    Ok(Some(game))
}

pub fn duration_label(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{} min", seconds / 60)
    } else {
        format!("{}h {:02}m", seconds / 3600, (seconds / 60) % 60)
    }
}

enum CommandMessage {
    Refresh,
    ReloadCatalog,
    Presence(bool),
    Shutdown,
}

pub struct Monitor {
    commands: mpsc::Sender<CommandMessage>,
    thread: Option<JoinHandle<()>>,
    pub shared: Shared,
}

impl Monitor {
    pub fn start(paths: Paths) -> Result<(Self, events::UnboundedReceiver<Snapshot>), String> {
        let (commands, rx) = mpsc::channel();
        let (sender, receiver) = events::unbounded();
        let shared = Shared::default();
        let copy = shared.clone();
        let thread = thread::Builder::new()
            .name("mangoclips-games".into())
            .spawn(move || run(paths, copy, rx, sender))
            .map_err(|e| e.to_string())?;
        Ok((
            Self {
                commands,
                thread: Some(thread),
                shared,
            },
            receiver,
        ))
    }

    pub fn presence(&self, enabled: bool) {
        let _ = self.commands.send(CommandMessage::Presence(enabled));
    }

    pub fn reload_catalog(&self) {
        let _ = self.commands.send(CommandMessage::ReloadCatalog);
    }

    pub fn refresh(&self) {
        let _ = self.commands.send(CommandMessage::Refresh);
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.commands.send(CommandMessage::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct Accounting {
    running: Vec<Game>,
    pending: HashMap<String, (Game, Duration)>,
}

impl Accounting {
    fn tick(&mut self, observed: Vec<Game>, elapsed: Duration) {
        // Accrue each observed game at most once regardless of how many child processes it has.
        // Cap elapsed time after suspension or a delayed scan so sleep is not counted as gaming.
        let elapsed = elapsed.min(INTERVAL * 2);
        for game in &self.running {
            let entry = self
                .pending
                .entry(game.id.clone())
                .or_insert_with(|| (game.clone(), Duration::ZERO));
            entry.1 += elapsed;
        }
        let mut current: BTreeMap<_, _> = observed
            .into_iter()
            .map(|game| (game.id.clone(), game))
            .collect();
        // Keep the most recently detected game at the end for clip attribution.
        self.running.retain_mut(|game| {
            if let Some(new) = current.remove(&game.id) {
                *game = new;
                true
            } else {
                false
            }
        });
        self.running.extend(current.into_values());
    }

    fn flush(&mut self, data: &Path) -> Result<(), String> {
        let delta: Vec<_> = self
            .pending
            .values()
            .filter(|(_, time)| time.as_secs() > 0)
            .map(|(game, time)| (game.clone(), time.as_secs()))
            .collect();
        if delta.is_empty() {
            return Ok(());
        }
        library::record_playtime(data, &delta)?;
        for (_, duration) in self.pending.values_mut() {
            *duration -= Duration::from_secs(duration.as_secs());
        }
        self.pending.retain(|_, (_, duration)| !duration.is_zero());
        Ok(())
    }
}

fn run(
    paths: Paths,
    shared: Shared,
    rx: mpsc::Receiver<CommandMessage>,
    sender: events::UnboundedSender<Snapshot>,
) {
    let mut catalog = detect::Catalog::load(&paths.data);
    let mut catalog_at = Instant::now();
    let mut last_scan = Instant::now();
    let mut last_flush = Instant::now();
    let mut accounting = Accounting::default();
    let mut snapshot = Snapshot::default();
    let mut refresh = true;
    let mut reload = false;
    let mut presence = discord::Presence::default();
    let mut enabled = discord::presence_enabled(&paths.data);
    let mut primary_started = Instant::now();
    loop {
        let now = Instant::now();
        if reload || catalog_at.elapsed() >= Duration::from_secs(120) {
            catalog = detect::Catalog::load(&paths.data);
            catalog_at = now;
            reload = false;
        }
        let previous = accounting.running.clone();
        accounting.tick(catalog.scan(), now.duration_since(last_scan));
        last_scan = now;
        let changed = previous != accounting.running;
        if previous.last().map(|game| &game.id) != accounting.running.last().map(|game| &game.id) {
            primary_started = now;
        }
        let session_seconds = if accounting.running.is_empty() {
            0
        } else {
            now.duration_since(primary_started).as_secs()
        };
        let presence_status = presence.update(enabled, accounting.running.last());
        let mut next = Snapshot {
            running: accounting.running.clone(),
            stats: snapshot.stats.clone(),
            error: snapshot.error.clone(),
            presence_status,
            session_seconds,
        };
        if refresh || changed || last_flush.elapsed() >= FLUSH && !accounting.pending.is_empty() {
            let result = accounting.flush(&paths.data).and_then(|_| {
                for game in &accounting.running {
                    if !snapshot.stats.iter().any(|stat| stat.game.id == game.id) {
                        library::register_game(&paths.data, game)?;
                    }
                }
                library::game_stats(&paths.data)
            });
            last_flush = Instant::now();
            match result {
                Ok(stats) => {
                    next.stats = stats.into();
                    next.error = None;
                }
                Err(error) => next.error = Some(error),
            }
        }
        if next != snapshot || refresh {
            if let Ok(mut state) = shared.write() {
                *state = next.clone();
            }
            let _ = sender.unbounded_send(next.clone());
            snapshot = next;
        }
        match rx.recv_timeout(INTERVAL) {
            Ok(CommandMessage::Refresh) => refresh = true,
            Ok(CommandMessage::ReloadCatalog) => {
                reload = true;
                refresh = true;
            }
            Ok(CommandMessage::Presence(value)) => {
                enabled = value;
                refresh = false;
            }
            Ok(CommandMessage::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                accounting.tick(Vec::new(), last_scan.elapsed());
                if let Err(error) = accounting.flush(&paths.data) {
                    tracing::warn!(%error, "Could not save game time");
                }
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => refresh = false,
        }
    }
}

pub fn benchmark(data: &Path) -> (usize, f64, f64) {
    let mut catalog = detect::Catalog::load(data);
    let start = Instant::now();
    let games = catalog.scan();
    let cold = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    for _ in 0..10 {
        catalog.scan();
    }
    (games.len(), cold, start.elapsed().as_secs_f64() * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playtime_is_unique_and_persists() {
        let data = tempfile::tempdir().unwrap();
        let game = Game {
            id: "steam:1".into(),
            name: "Test".into(),
            platform: "Steam".into(),
        };
        let mut accounting = Accounting::default();
        accounting.tick(vec![game.clone(), game.clone()], Duration::ZERO);
        accounting.tick(vec![game.clone()], INTERVAL);
        accounting.tick(vec![], INTERVAL);
        accounting.flush(data.path()).unwrap();
        accounting.flush(data.path()).unwrap();
        assert_eq!(
            library::game_stats(data.path()).unwrap()[0].seconds,
            INTERVAL.as_secs() * 2
        );
    }
}
