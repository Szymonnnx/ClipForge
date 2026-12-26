use super::Game;
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Catalog {
    steam: HashMap<String, Game>,
    heroic: HashMap<String, String>,
    native: HashMap<PathBuf, Game>,
    flatpak: HashMap<String, Game>,
    processes: HashMap<u32, (String, u64, Option<Game>)>,
}

fn game(id: String, name: String, platform: &str) -> Game {
    Game {
        id,
        name,
        platform: platform.into(),
    }
}

// Valve KeyValues strings support quoted paths, escaped quotes and nested objects.
// We only need key/value pairs, retaining their order and ignoring braces/comments.
fn pairs(input: &str) -> Vec<(String, String)> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut value = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' if chars.peek().is_some_and(|c| matches!(c, '\\' | '"')) => {
                            if let Some(next) = chars.next() {
                                value.push(next);
                            }
                        }
                        _ => value.push(c),
                    }
                }
                tokens.push(Some(value));
            }
            '{' | '}' => tokens.push(None),
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    let mut result = Vec::new();
    let mut values = tokens.into_iter();
    while let Some(key) = values.next() {
        if let Some(key) = key
            && let Some(Some(value)) = values.next()
        {
            result.push((key, value));
        }
    }
    result
}

fn steam_tools(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("proton")
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("steamworks common redistributables")
        || lower.starts_with("steam runtime")
        || lower == "steam client"
}

fn steam_catalog(home: &Path) -> HashMap<String, Game> {
    let mut roots = vec![
        home.join(".local/share/Steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
    ];
    if let Some(data) = env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(data).join("Steam"));
    }
    let mut libraries = roots.clone();
    for root in roots {
        if let Ok(contents) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libraries.extend(
                pairs(&contents)
                    .into_iter()
                    .filter(|(key, _)| key == "path")
                    .map(|(_, path)| PathBuf::from(path)),
            );
        }
    }
    libraries = libraries
        .into_iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect();
    libraries.sort();
    libraries.dedup();
    let mut games = HashMap::new();
    for root in libraries {
        let Ok(entries) = fs::read_dir(root.join("steamapps")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("appmanifest_") && name.ends_with(".acf"))
            {
                continue;
            }
            let Ok(contents) = fs::read_to_string(path) else {
                continue;
            };
            let values = pairs(&contents);
            let Some((_, id)) = values.iter().find(|(k, _)| k.eq_ignore_ascii_case("appid")) else {
                continue;
            };
            let Some((_, name)) = values.iter().find(|(k, _)| k.eq_ignore_ascii_case("name"))
            else {
                continue;
            };
            if !steam_tools(name) {
                games.insert(
                    id.clone(),
                    game(format!("steam:{id}"), name.clone(), "Steam"),
                );
            }
        }
    }
    games
}

// Deserialize only the two fields needed for process recognition. The rest
// of Heroic's store cache can contain megabytes of descriptions and artwork.
fn heroic_entries(bytes: &[u8], games: &mut HashMap<String, String>) {
    #[derive(serde::Deserialize)]
    struct Item {
        app_name: Option<String>,
        title: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Library {
        #[serde(alias = "games")]
        library: Vec<Item>,
    }
    let items = match bytes.iter().find(|b| !b.is_ascii_whitespace()) {
        Some(b'[') => serde_json::from_slice::<Vec<Item>>(bytes),
        _ => serde_json::from_slice::<Library>(bytes).map(|v| v.library),
    };
    if let Ok(entries) = items {
        for item in entries {
            if let (Some(id), Some(name)) = (item.app_name, item.title) {
                games.insert(id, name);
            }
        }
    }
}

fn heroic_catalog(home: &Path) -> HashMap<String, String> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let mut games = HashMap::new();
    // These local cache files include library metadata. Only app IDs and titles are extracted.
    for root in [
        config.join("heroic"),
        home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"),
    ] {
        for file in [
            "legendary_library.json",
            "gog_library.json",
            "nile_library.json",
        ] {
            let Ok(bytes) = fs::read(root.join("store_cache").join(file)) else {
                continue;
            };
            heroic_entries(&bytes, &mut games);
        }
    }
    games
}

fn resolve_exe(exe: &str) -> Option<PathBuf> {
    let path = Path::new(exe);
    if path.is_absolute() {
        return path.canonicalize().ok();
    }
    if exe.contains('/') {
        return None;
    }
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .find_map(|dir| dir.join(exe).canonicalize().ok().filter(|p| p.is_file()))
    })
}

fn native_catalog(home: &Path, catalog: &mut Catalog) {
    let mut directories = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Some(data) = env::var_os("XDG_DATA_HOME") {
        directories.push(PathBuf::from(data).join("applications"));
    }
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().extension().is_none_or(|ext| ext != "desktop") {
                continue;
            }
            let Ok(contents) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let mut section = contents
                .lines()
                .skip_while(|line| *line != "[Desktop Entry]")
                .skip(1)
                .take_while(|line| !line.starts_with('['));
            let fields: HashMap<_, _> = section
                .by_ref()
                .filter_map(|line| line.split_once('='))
                .collect();
            if !fields
                .get("Categories")
                .is_some_and(|c| c.split(';').any(|v| v == "Game"))
            {
                continue;
            }
            let (Some(name), Some(exec)) = (fields.get("Name"), fields.get("Exec")) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if [
                "steam", "lutris", "heroic", "goverlay", "launcher", "proton", "bottles",
                "mangohud",
            ]
            .iter()
            .any(|word| lower.contains(word))
            {
                continue;
            }
            if let Some(id) = fields.get("X-Flatpak") {
                catalog.flatpak.insert(
                    id.to_string(),
                    game(format!("flatpak:{id}"), name.to_string(), "Linux"),
                );
            }
            let exe = if let Some(rest) = exec.trim_start().strip_prefix('"') {
                rest.split('"').next()
            } else {
                exec.split_whitespace().next()
            };
            let Some(exe) = exe else { continue };
            if ![
                "env", "sh", "bash", "flatpak", "steam", "python", "python3", "java", "wine",
                "xdg-open",
            ]
            .contains(
                &Path::new(exe)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default(),
            ) && let Some(path) = resolve_exe(exe)
            {
                catalog.native.insert(
                    path.clone(),
                    game(
                        format!("native:{}", path.display()),
                        name.to_string(),
                        "Linux",
                    ),
                );
            }
        }
    }
}

impl Catalog {
    pub fn load(data: &Path) -> Self {
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut catalog = Self {
            steam: steam_catalog(&home),
            heroic: heroic_catalog(&home),
            ..Self::default()
        };
        native_catalog(&home, &mut catalog);
        for rule in super::load_rules(data) {
            catalog.native.insert(rule.executable, rule.game);
        }
        catalog
    }

    fn identify(&self, environment: &[u8], executable: Option<&Path>) -> Option<Game> {
        let mut steam = None;
        let mut proton = false;
        let mut compat_id = None;
        let mut heroic = None;
        let mut heroic_name = None;
        let mut lutris = false;
        let mut lutris_name = None;
        let mut flatpak = None;
        // Never log or store the raw environment; ignore all unrelated keys.
        for entry in environment.split(|b| *b == 0) {
            let Some(index) = entry.iter().position(|b| *b == b'=') else {
                continue;
            };
            let Ok(value) = std::str::from_utf8(&entry[index + 1..]) else {
                continue;
            };
            if value.is_empty() || value.len() > 512 || value.chars().any(char::is_control) {
                continue;
            }
            match &entry[..index] {
                b"SteamAppId" | b"SteamGameId" | b"STEAM_COMPAT_APP_ID"
                    if value.parse::<u32>().is_ok_and(|id| id > 0) =>
                {
                    if self.steam.contains_key(value) || steam.is_none() {
                        steam = Some(value);
                    }
                }
                b"STEAM_COMPAT_DATA_PATH" => {
                    proton = true;
                    let path = Path::new(value);
                    if path
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|p| p == "compatdata")
                    {
                        compat_id = path.file_name().and_then(|id| id.to_str());
                    }
                }
                b"WINEPREFIX" => proton = true,
                b"HEROIC_APP_NAME" | b"HEROIC_GAME_APP_NAME" => heroic = Some(value),
                b"HEROIC_GAME_NAME" => heroic_name = Some(value),
                b"LUTRIS_GAME_UUID" => lutris = true,
                b"GAME_NAME" | b"game_name" => lutris_name = Some(value),
                b"FLATPAK_ID" => flatpak = Some(value),
                _ => {}
            }
        }
        if let Some(id) = heroic {
            let name = self
                .heroic
                .get(id)
                .cloned()
                .or_else(|| heroic_name.map(str::to_owned))
                .unwrap_or_else(|| id.to_owned());
            return Some(game(format!("heroic:{id}"), name, "Heroic"));
        }
        if lutris && let Some(name) = lutris_name {
            return Some(game(format!("lutris:{name}"), name.to_owned(), "Lutris"));
        }
        // Only installed Steam manifests identify games. Runtime/launcher IDs and inherited
        // generic Steam variables must not cause unrelated processes to be counted.
        if let Some(id) = steam.or(compat_id)
            && let Some(found) = self.steam.get(id)
        {
            let mut found = found.clone();
            if proton {
                found.platform = "Steam · Proton".into();
            }
            return Some(found);
        }
        if let Some(id) = flatpak
            && let Some(found) = self.flatpak.get(id)
        {
            return Some(found.clone());
        }
        executable.and_then(|path| self.native.get(path)).cloned()
    }

    pub fn scan(&mut self) -> Vec<Game> {
        let mut games = BTreeMap::new();
        let mut previous = std::mem::take(&mut self.processes);
        let Ok(entries) = fs::read_dir("/proc") else {
            self.processes = previous;
            return vec![];
        };
        let uid = unsafe { libc::geteuid() };
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            if pid == std::process::id() || !entry.metadata().is_ok_and(|m| m.uid() == uid) {
                continue;
            }
            let root = entry.path();
            // PID + kernel start time prevents stale matches when the PID is reused.
            // A changed command name also invalidates the cache after exec().
            let Ok(stat) = fs::read_to_string(root.join("stat")) else {
                continue;
            };
            let Some((head, tail)) = stat.rsplit_once(") ") else {
                continue;
            };
            let Some((_, name)) = head.split_once('(') else {
                continue;
            };
            let mut fields = tail.split_whitespace();
            if fields.next() == Some("Z") {
                continue;
            }
            let Some(start) = fields.nth(18).and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            let (cached_name, detected) = if let Some((old_name, old_start, game)) =
                previous.remove(&pid)
                && old_name == name
                && old_start == start
            {
                (old_name, game)
            } else {
                let mut bytes = Vec::new();
                if let Ok(file) = fs::File::open(root.join("environ")) {
                    let _ = file.take(256 * 1024).read_to_end(&mut bytes);
                }
                let exe = if self.native.is_empty() {
                    None
                } else {
                    fs::read_link(root.join("exe")).ok()
                };
                (name.to_owned(), self.identify(&bytes, exe.as_deref()))
            };
            if let Some(game) = &detected {
                let current = games.entry(game.id.clone()).or_insert_with(|| game.clone());
                if game.platform.contains("Proton") {
                    *current = game.clone();
                }
            }
            self.processes.insert(pid, (cached_name, start, detected));
        }
        games.into_values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_scan_finds_a_local_game_process() {
        let mut catalog = Catalog::default();
        catalog.steam.insert(
            "987654321".into(),
            game("steam:987654321".into(), "Process test".into(), "Steam"),
        );
        let mut process = std::process::Command::new("sleep")
            .arg("2")
            .env("SteamAppId", "987654321")
            .spawn()
            .expect("spawn test process");
        // The child's environ can still be unavailable immediately after spawn.
        let mut result = catalog.scan();
        for _ in 0..25 {
            if result.iter().any(|g| g.id == "steam:987654321") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            catalog.processes.remove(&process.id());
            result = catalog.scan();
        }
        let second = catalog.scan();
        let _ = process.kill();
        let _ = process.wait();
        assert!(result.iter().any(|game| game.id == "steam:987654321"));
        assert_eq!(second, result);
        assert!(
            !catalog
                .scan()
                .iter()
                .any(|game| game.id == "steam:987654321")
        );
    }

    #[test]
    fn heroic_library_formats() {
        for data in [
            r#" {"library":[{"title":"Orbit","app_name":"7","images":[{},{}]}]}"#,
            r#"{"games":[{"app_name":"7","title":"Orbit"}]}"#,
            r#"[{},{"title":"Orbit","app_name":"7"}]"#,
        ] {
            let mut games = HashMap::new();
            heroic_entries(data.as_bytes(), &mut games);
            assert_eq!(games.get("7").map(String::as_str), Some("Orbit"));
        }
    }

    #[test]
    fn vdf_and_launcher_detection() {
        let values =
            pairs(r#""AppState" { "appid" "123" "name" "My Game" "nested" { "path" "/a b" } }"#);
        assert!(values.contains(&("appid".into(), "123".into())));
        assert!(values.contains(&("path".into(), "/a b".into())));
        let mut catalog = Catalog::default();
        catalog.steam.insert(
            "123".into(),
            game("steam:123".into(), "My Game".into(), "Steam"),
        );
        assert_eq!(
            catalog
                .identify(b"SteamAppId=123\0STEAM_COMPAT_DATA_PATH=/tmp/a\0", None)
                .unwrap()
                .platform,
            "Steam · Proton"
        );
        assert_eq!(
            catalog
                .identify(
                    b"STEAM_COMPAT_DATA_PATH=/mnt/games/steamapps/compatdata/123\0",
                    None
                )
                .unwrap()
                .id,
            "steam:123"
        );
        assert!(
            catalog
                .identify(b"STEAM_COMPAT_DATA_PATH=/tmp/123\0", None)
                .is_none()
        );
        assert!(catalog.identify(b"SteamAppId=999\0", None).is_none());
        assert_eq!(
            catalog
                .identify(b"LUTRIS_GAME_UUID=xyz\0GAME_NAME=Lutris Game\0", None)
                .unwrap()
                .id,
            "lutris:Lutris Game"
        );
        assert_eq!(
            catalog.identify(b"HEROIC_APP_NAME=abc\0", None).unwrap().id,
            "heroic:abc"
        );
    }
}
