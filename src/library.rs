pub mod storage;
pub mod transfer;
use crate::{
    editor::EditSettings,
    games::{Game, GameStat},
};
use iced::widget::image;
use serde::Deserialize;
use std::hash::{Hash, Hasher};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

pub const THUMB_WIDTH: u32 = 256;
pub const THUMB_HEIGHT: u32 = 144;

#[derive(Debug, Clone)]
pub struct Clip {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: u64,
    pub duration: f64,
    pub favorite: bool,
    pub edits: Option<EditSettings>,
    pub game: Option<Game>,
    pub thumbnail: Option<image::Handle>,
}

#[derive(Deserialize)]
struct Row {
    path: String,
    size: u64,
    modified: u64,
    duration: f64,
    favorite: i32,
    edits: Option<String>,
}

fn sql_text(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn db_query(db: &Path, sql: &str) -> Result<String, String> {
    let output = Command::new("sqlite3")
        .args(["-batch", "-json", "-cmd", ".timeout 3000"])
        .arg(db)
        .arg(sql)
        .output()
        .map_err(|e| format!("SQLite: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS clips (path TEXT PRIMARY KEY, size INTEGER NOT NULL, modified INTEGER NOT NULL, duration REAL NOT NULL, favorite INTEGER NOT NULL DEFAULT 0); CREATE TABLE IF NOT EXISTS clip_edits (path TEXT PRIMARY KEY, size INTEGER NOT NULL, modified INTEGER NOT NULL, settings TEXT NOT NULL); CREATE TABLE IF NOT EXISTS games (id TEXT PRIMARY KEY, name TEXT NOT NULL, platform TEXT NOT NULL, seconds INTEGER NOT NULL DEFAULT 0); CREATE TABLE IF NOT EXISTS clip_games (path TEXT PRIMARY KEY, game_id TEXT NOT NULL); CREATE INDEX IF NOT EXISTS clip_games_id ON clip_games(game_id);";

fn database(data: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let db = data.join("clips.sqlite3");
    db_query(&db, SCHEMA)?;
    Ok(db)
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["mp4", "mkv", "webm", "mov", "avi"]
                .iter()
                .any(|kind| ext.eq_ignore_ascii_case(kind))
        })
}

pub(crate) fn probe(path: &Path) -> f64 {
    Command::new("timeout")
        .args(["-k", "1s", "5s", "ffprobe"])
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .parse::<f64>()
                .ok()
        })
        .filter(|d| d.is_finite() && *d >= 0.0)
        .unwrap_or(0.0)
}

fn thumbnail(path: &Path, cache: &Path, size: u64, modified: u64) -> Option<image::Handle> {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    (path, size, modified).hash(&mut hash);
    let target = cache.join(format!("{:016x}.rgba", hash.finish()));
    let expected = (THUMB_WIDTH * THUMB_HEIGHT * 4) as usize;
    if let Ok(bytes) = fs::read(&target)
        && bytes.len() == expected
    {
        return Some(image::Handle::from_rgba(THUMB_WIDTH, THUMB_HEIGHT, bytes));
    }
    let output = Command::new("timeout")
        .args(["-k", "1s", "5s", "ffmpeg"])
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-i",
        ])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=256:144:force_original_aspect_ratio=decrease,pad=256:144:(ow-iw)/2:(oh-ih)/2",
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
    if output.status.success() && output.stdout.len() == expected {
        if let Ok(mut temp) = tempfile::NamedTempFile::new_in(cache)
            && temp.write_all(&output.stdout).is_ok()
        {
            let _ = temp.persist(target);
        }
        return Some(image::Handle::from_rgba(
            THUMB_WIDTH,
            THUMB_HEIGHT,
            output.stdout,
        ));
    }
    None
}

pub const PAGE_SIZE: usize = 12;

pub fn load_thumbnail(
    cache: &Path,
    path: &Path,
    size: u64,
    modified: u64,
) -> Option<image::Handle> {
    let cache = cache.join("thumbnails");
    fs::create_dir_all(&cache).ok()?;
    thumbnail(path, &cache, size, modified)
}

#[cfg(test)]
pub fn scan(folder: &Path, data: &Path) -> Result<Vec<Clip>, String> {
    scan_folder(folder, data, false)
}

pub fn scan_folder(folder: &Path, data: &Path, recent: bool) -> Result<Vec<Clip>, String> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut clips = Vec::new();
    let mut updates = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !supported(&path) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let size = metadata.len();
        if size == 0 {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|t| t.as_secs())
            .unwrap_or_default();
        files.push((modified, path, size));
        // Keep only three candidates on Home, even for large folders.
        if recent && files.len() > 3 {
            files.sort_unstable();
            files.remove(0);
        }
    }
    if recent && files.is_empty() {
        return Ok(vec![]);
    }
    let filter = |column: &str| {
        if !recent {
            return String::new();
        }
        let paths = files
            .iter()
            .map(|(_, path, _)| sql_text(&path.to_string_lossy()))
            .collect::<Vec<_>>()
            .join(",");
        format!("WHERE {column} IN ({paths})")
    };
    // One SQLite process and one consistent snapshot. Empty SELECTs emit no
    // JSON in the CLI, so classify rows by their columns instead of array order.
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let db = data.join("clips.sqlite3");
    let result=db_query(&db,&format!("{SCHEMA}
        BEGIN;
        SELECT clips.path,clips.size,clips.modified,clips.duration,clips.favorite,clip_edits.settings AS edits
        FROM clips LEFT JOIN clip_edits USING(path,size,modified) {};
        SELECT clip_games.path,games.id,games.name,games.platform
        FROM clip_games JOIN games ON games.id=clip_games.game_id {};
        COMMIT;",filter("clips.path"),filter("clip_games.path")))?;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Clip(Row),
        Assignment {
            path: String,
            #[serde(flatten)]
            game: Game,
        },
    }
    let mut rows = std::collections::HashMap::new();
    let mut game_rows = std::collections::HashMap::new();
    for batch in serde_json::Deserializer::from_str(&result).into_iter::<Vec<Entry>>() {
        for entry in batch.map_err(|e| e.to_string())? {
            match entry {
                Entry::Clip(mut row) => {
                    rows.insert(std::mem::take(&mut row.path), row);
                }
                Entry::Assignment { path, game } => {
                    game_rows.insert(path, game);
                }
            }
        }
    }
    for (modified, path, size) in files {
        let key = path.to_string_lossy();
        let existing = rows.get(key.as_ref());
        let favorite = existing.is_some_and(|r| r.favorite != 0);
        let duration = if let Some(row) =
            existing.filter(|r| r.size == size && r.modified == modified && r.duration > 0.0)
        {
            row.duration
        } else {
            let duration = probe(&path);
            updates.push(format!("INSERT INTO clips(path,size,modified,duration) VALUES({},{size},{modified},{duration}) ON CONFLICT(path) DO UPDATE SET size=excluded.size, modified=excluded.modified, duration=excluded.duration;", sql_text(&key)));
            duration
        };
        if duration == 0.0 {
            continue;
        }
        let game = game_rows.remove(key.as_ref());
        clips.push(Clip {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            thumbnail: None,
            path,
            size,
            modified,
            duration,
            favorite,
            game,
            edits: existing
                .filter(|r| r.size == size && r.modified == modified)
                .and_then(|r| r.edits.as_ref())
                .and_then(|json| serde_json::from_str(json).ok()),
        });
    }
    for chunk in updates.chunks(32) {
        db_query(&db, &format!("BEGIN; {} COMMIT;", chunk.join(" ")))?;
    }
    clips.sort_by(|a, b| (b.modified, &b.path).cmp(&(a.modified, &a.path)));
    if recent {
        return Ok(clips);
    }
    // Clip assignments are removed when a clip in the scanned folder is deleted externally.
    let stale: Vec<_> = game_rows
        .keys()
        .filter(|path| Path::new(path).parent() == Some(folder) && !Path::new(path).is_file())
        .collect();
    for chunk in stale.chunks(32) {
        let sql = chunk
            .iter()
            .map(|path| sql_text(path))
            .collect::<Vec<_>>()
            .join(",");
        db_query(
            &db,
            &format!("DELETE FROM clip_games WHERE path IN ({sql});"),
        )?;
    }

    Ok(clips)
}

fn game_upsert(game: &Game, seconds: u64) -> String {
    format!(
        "INSERT INTO games(id,name,platform,seconds) VALUES({},{},{},{seconds}) ON CONFLICT(id) DO UPDATE SET name=excluded.name, platform=excluded.platform, seconds=games.seconds+excluded.seconds;",
        sql_text(&game.id),
        sql_text(&game.name),
        sql_text(&game.platform)
    )
}

pub fn register_game(data: &Path, game: &Game) -> Result<(), String> {
    db_query(&database(data)?, &game_upsert(game, 0)).map(|_| ())
}

pub fn record_playtime(data: &Path, delta: &[(Game, u64)]) -> Result<(), String> {
    let mut sql = String::from("BEGIN;");
    for (game, seconds) in delta {
        sql.push_str(&game_upsert(game, *seconds));
    }
    sql.push_str("COMMIT;");
    db_query(&database(data)?, &sql).map(|_| ())
}

pub fn game_stats(data: &Path) -> Result<Vec<GameStat>, String> {
    let json = db_query(
        &database(data)?,
        "SELECT games.id,games.name,games.platform,games.seconds,(SELECT COUNT(*) FROM clip_games WHERE clip_games.game_id=games.id) AS clips FROM games ORDER BY seconds DESC,name COLLATE NOCASE;",
    )?;
    if json.trim().is_empty() {
        Ok(vec![])
    } else {
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }
}

pub fn assign_game(data: &Path, path: &Path, game: Option<&Game>) -> Result<(), String> {
    if !path.is_absolute() || !path.is_file() {
        return Err("The clip file is unavailable.".into());
    }
    let path = sql_text(&path.to_string_lossy());
    let sql = if let Some(game) = game {
        format!(
            "BEGIN; {} INSERT INTO clip_games(path,game_id) VALUES({path},{}) ON CONFLICT(path) DO UPDATE SET game_id=excluded.game_id; COMMIT;",
            game_upsert(game, 0),
            sql_text(&game.id)
        )
    } else {
        format!("DELETE FROM clip_games WHERE path={path};")
    };
    db_query(&database(data)?, &sql).map(|_| ())
}

pub fn save_edits(data: &Path, path: &Path, settings: &EditSettings) -> Result<(), String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    let size = metadata.len();
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|time| time.as_secs())
        .unwrap_or_default();
    let settings = serde_json::to_string(settings).map_err(|error| error.to_string())?;
    db_query(
        &database(data)?,
        &format!(
            "INSERT INTO clip_edits(path,size,modified,settings) VALUES({},{size},{modified},{}) ON CONFLICT(path) DO UPDATE SET size=excluded.size, modified=excluded.modified, settings=excluded.settings;",
            sql_text(&path.to_string_lossy()),
            sql_text(&settings)
        ),
    )?;
    Ok(())
}

pub fn favorite(data: &Path, path: &Path, value: bool) -> Result<(), String> {
    favorites(data, &[path.to_owned()], value)
}

pub fn rename(data: &Path, path: &Path, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err("Enter a valid clip name.".into());
    }
    let target = path.with_file_name(format!(
        "{name}.{}",
        path.extension().unwrap_or_default().to_string_lossy()
    ));
    if target == path {
        return Ok(());
    }
    // Hard link refuses to overwrite an existing destination, then remove the old name.
    fs::hard_link(path, &target).map_err(|e| e.to_string())?;
    if let Err(e) = fs::remove_file(path) {
        let _ = fs::remove_file(&target);
        return Err(e.to_string());
    }
    let db = database(data)?;
    db_query(
        &db,
        &format!(
            "BEGIN; UPDATE clips SET path={0} WHERE path={1}; UPDATE clip_edits SET path={0} WHERE path={1}; UPDATE clip_games SET path={0} WHERE path={1}; COMMIT;",
            sql_text(&target.to_string_lossy()),
            sql_text(&path.to_string_lossy())
        ),
    )?;
    Ok(())
}

pub fn delete(data: &Path, path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| e.to_string())?;
    db_query(
        &database(data)?,
        &format!(
            "BEGIN; DELETE FROM clips WHERE path={0}; DELETE FROM clip_edits WHERE path={0}; DELETE FROM clip_games WHERE path={0}; COMMIT;",
            sql_text(&path.to_string_lossy())
        ),
    )?;
    Ok(())
}

pub fn import(folder: &Path) -> Result<(), String> {
    let Some(path) = crate::desktop::pick("Import a video", None, true)? else {
        return Ok(());
    };
    transfer::import_file(folder, &path)
}

pub fn favorites(data: &Path, paths: &[PathBuf], value: bool) -> Result<(), String> {
    let db = database(data)?;
    for group in paths.chunks(24) {
        let names = group
            .iter()
            .map(|p| sql_text(&p.to_string_lossy()))
            .collect::<Vec<_>>()
            .join(",");
        db_query(
            &db,
            &format!(
                "UPDATE clips SET favorite={} WHERE path IN ({names});",
                u8::from(value)
            ),
        )?;
    }
    Ok(())
}

pub fn date_label(timestamp: u64) -> String {
    let time = timestamp as libc::time_t;
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    let result = unsafe { libc::localtime_r(&time, local.as_mut_ptr()) };
    if result.is_null() {
        return String::new();
    }
    let local = unsafe { local.assume_init() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.tm_year + 1900,
        local.tm_mon + 1,
        local.tm_mday,
        local.tm_hour,
        local.tm_min
    )
}

pub fn duration_label(duration: f64) -> String {
    let seconds = duration.round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_edits_survive_scan_and_rename() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let data = temp.path().join("data");
        let source = temp.path().join("it's a clip.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=10",
                "-t",
                "2",
                "-c:v",
                "mpeg4",
            ])
            .arg(&source)
            .status()
            .expect("FFmpeg");
        assert!(status.success());
        let original = fs::read(&source).expect("source");
        let copy_dir = temp.path().join("imported");
        transfer::import_file(&copy_dir, &source).unwrap();
        assert_eq!(
            fs::read(copy_dir.join(source.file_name().unwrap())).unwrap(),
            original
        );
        assert!(transfer::import_file(&copy_dir, &source).is_err());
        let game = Game {
            id: "steam:123".into(),
            name: "Game's title".into(),
            platform: "Steam".into(),
        };
        assign_game(&data, &source, Some(&game))
            .expect("associate newly saved clip before indexing");
        let clips = scan(temp.path(), &data).expect("scan");
        assert_eq!(clips[0].game.as_ref(), Some(&game));
        assert_eq!(game_stats(&data).unwrap()[0].clips, 1);
        let mut editor = crate::editor::Editor::new(source.clone(), clips[0].duration);
        editor.set_start(0.3);
        editor.set_end(1.7);
        editor.name = "My edited clip".into();
        let settings = editor.edit_settings(75);
        save_edits(&data, &source, &settings).expect("save settings");
        let clips = scan(temp.path(), &data).expect("scan again");
        let mut reopened = crate::editor::Editor::new(source.clone(), clips[0].duration);
        let volume = reopened.restore(clips[0].edits.as_ref().expect("saved settings"));
        assert_eq!(reopened.edit_settings(volume), settings);
        assert_eq!(fs::read(&source).unwrap(), original);
        rename(&data, &source, "renamed").expect("rename");
        let renamed = temp.path().join("renamed.mp4");
        let clips = scan(temp.path(), &data).expect("scan renamed");
        assert_eq!(clips[0].edits.as_ref(), Some(&settings));
        assert_eq!(clips[0].game.as_ref(), Some(&game));
        delete(&data, &renamed).expect("delete");
        assert_eq!(game_stats(&data).unwrap()[0].clips, 0);
        assert!(
            db_query(&database(&data).unwrap(), "SELECT path FROM clip_edits;")
                .unwrap()
                .trim()
                .is_empty()
        );
    }

    #[test]
    fn home_selects_three_latest_before_probing() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("db");
        let db = database(&data).unwrap();
        for n in 0..6 {
            let path = temp.path().join(format!("It's clip {n}.mp4"));
            let file = fs::File::create(&path).unwrap();
            file.set_len(1).unwrap();
            file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(100 + n))
                .unwrap();
            db_query(
                &db,
                &format!(
                    "INSERT INTO clips VALUES({},1,{},45,1);",
                    sql_text(&path.to_string_lossy()),
                    100 + n
                ),
            )
            .unwrap();
        }
        let home = scan_folder(temp.path(), &data, true).unwrap();
        assert_eq!(
            home.iter().map(|c| c.modified).collect::<Vec<_>>(),
            [105, 104, 103]
        );
        assert!(home.iter().all(|c| c.favorite));
        favorites(&data, &[home[0].path.clone(), home[2].path.clone()], false).unwrap();
        let reread = scan_folder(temp.path(), &data, true).unwrap();
        assert_eq!(
            reread.iter().map(|clip| clip.favorite).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(scan(temp.path(), &data).unwrap().len(), 6);
    }

    #[test]
    fn sqlite_escapes_filenames_and_preserves_favorites() {
        let temp = tempfile::tempdir().expect("tempdir");
        let db = database(temp.path()).expect("database");
        let name = "/tmp/it's a clip.mp4";
        db_query(
            &db,
            &format!(
                "INSERT INTO clips(path,size,modified,duration) VALUES({},1,1,1.0);",
                sql_text(name)
            ),
        )
        .expect("insert");
        favorite(temp.path(), Path::new(name), true).expect("favorite");
        let json = db_query(&db, "SELECT path,favorite FROM clips;").expect("select");
        let rows: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(rows[0]["path"], name);
        assert_eq!(rows[0]["favorite"], 1);
    }
}
