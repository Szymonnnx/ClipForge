use super::Game;
use iced::widget::image::Handle;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const SIZE: u32 = 128;

fn steam_icon(home: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut roots = vec![
        home.join(".local/share/Steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
    ];
    if let Some(data) = env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(data).join("Steam"));
    }
    for root in roots {
        let cache = root.join("appcache/librarycache");
        let folder = cache.join(id);
        for path in [
            folder.join("header.jpg"),
            cache.join(format!("{id}_header.jpg")),
        ] {
            if path.is_file() {
                return Some(path);
            }
        }
        if let Ok(entries) = fs::read_dir(&folder) {
            // Current Steam caches the app icon as a hash-named, 32x32 JPEG.
            if let Some(path) = entries.flatten().map(|entry| entry.path()).find(|path| {
                path.extension().is_some_and(|ext| ext == "jpg")
                    && path
                        .file_stem()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.len() == 40 && name.bytes().all(|b| b.is_ascii_hexdigit())
                        })
            }) {
                return Some(path);
            }
        }
    }
    None
}

fn desktop_icon(home: &Path, game: &Game) -> Option<PathBuf> {
    let directories = [
        home.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().extension().is_none_or(|ext| ext != "desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(entry.path()) else {
                continue;
            };
            if !content
                .lines()
                .any(|line| line.strip_prefix("Name=") == Some(game.name.as_str()))
            {
                continue;
            }
            let Some(icon) = content.lines().find_map(|line| line.strip_prefix("Icon=")) else {
                continue;
            };
            let path = PathBuf::from(icon);
            if path.is_absolute() && path.is_file() {
                return Some(path);
            }
            if icon.contains('/') {
                continue;
            }
            for root in [
                home.join(".local/share/icons/hicolor"),
                PathBuf::from("/usr/share/icons/hicolor"),
                home.join(".local/share/flatpak/exports/share/icons/hicolor"),
                PathBuf::from("/var/lib/flatpak/exports/share/icons/hicolor"),
            ] {
                for size in ["128x128", "96x96", "64x64", "48x48", "256x256"] {
                    let path = root.join(size).join("apps").join(format!("{icon}.png"));
                    if path.is_file() {
                        return Some(path);
                    }
                }
            }
            let path = PathBuf::from("/usr/share/pixmaps").join(format!("{icon}.png"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn header(cache: &Path, id: &str, online: bool) -> Option<PathBuf> {
    let id = id.parse::<u32>().ok().filter(|n| *n > 0)?;
    let dir = cache.join("covers");
    let path = dir.join(format!("{id}_header.jpg"));
    if path.is_file() {
        return Some(path);
    }
    if !online {
        return None;
    }
    fs::create_dir_all(&dir).ok()?;
    let temp = tempfile::NamedTempFile::new_in(&dir).ok()?;
    let status = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--proto",
            "=https",
            "--max-time",
            "6",
            "--max-filesize",
            "2097152",
            "--output",
        ])
        .arg(temp.path())
        .arg(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
        ))
        .status()
        .ok()?;
    if !status.success() || !fs::read(temp.path()).ok()?.starts_with(&[0xff, 0xd8, 0xff]) {
        return None;
    }
    temp.persist(&path).ok()?;
    Some(path)
}

pub fn load(game: &Game, cache: &Path, online: bool) -> Option<Handle> {
    let home = PathBuf::from(env::var_os("HOME")?);
    let source = game
        .id
        .strip_prefix("steam:")
        .and_then(|id| {
            let local = steam_icon(&home, id);
            if local.as_deref().is_some_and(is_header) {
                return local;
            }
            header(cache, id, online).or(local)
        })
        .or_else(|| desktop_icon(&home, game))?;
    let (width, height) = if is_header(&source) {
        (460, 215)
    } else {
        (SIZE, SIZE)
    };
    let scale = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
    );
    let result = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-threads", "1", "-i"])
        .arg(source)
        .args([
            "-frames:v",
            "1",
            "-filter_threads",
            "1",
            "-vf",
            &scale,
            "-pix_fmt",
            "rgba",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .ok()?;
    if result.status.success() && result.stdout.len() == (width * height * 4) as usize {
        Some(Handle::from_rgba(width, height, result.stdout))
    } else {
        None
    }
}

fn is_header(path: &Path) -> bool {
    path.file_name()
        .and_then(|f| f.to_str())
        .is_some_and(|f| f.ends_with("header.jpg"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_numeric_cached_steam_headers_are_used_offline() {
        let dir = tempfile::tempdir().unwrap();
        assert!(super::header(dir.path(), "../7", false).is_none());
        assert!(super::header(dir.path(), "7", false).is_none());
        let covers = dir.path().join("covers");
        assert!(!covers.exists());
        std::fs::create_dir(&covers).unwrap();
        let cached = covers.join("7_header.jpg");
        std::fs::write(&cached, []).unwrap();
        assert_eq!(super::header(dir.path(), "7", false), Some(cached));
    }
}
