use super::{database, db_query, sql_text, supported};
use serde::Deserialize;
use std::{fs, os::unix::fs::MetadataExt, path::Path, process::Command, sync::Mutex};

static CLEANUP: Mutex<()> = Mutex::new(());

pub fn usage(dir: &Path) -> Result<u64, String> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.to_string()),
    };
    Ok(entries
        .flatten()
        .filter(|e| supported(&e.path()))
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum())
}

fn revision(meta: &fs::Metadata) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec()
    )
}

#[derive(Deserialize)]
struct Entry {
    path: std::path::PathBuf,
    revision: String,
}

// Track confirmed GSR saves only. Imports, edited exports and unrelated videos
// can count toward the budget but are never candidates for automatic removal.
pub fn saved(data: &Path, path: &Path, limit: u64) -> Result<usize, String> {
    let _guard = CLEANUP.lock().map_err(|_| "Cleanup unavailable")?;
    let dir = path.parent().ok_or("Missing clip folder")?;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || !path.is_absolute() || !supported(path) {
        return Err("Invalid capture path".into());
    }
    let db = database(data)?;
    let key = sql_text(path.to_str().ok_or("Invalid capture name")?);
    db_query(
        &db,
        &format!(
            "CREATE TABLE IF NOT EXISTS captures (path TEXT PRIMARY KEY,revision TEXT NOT NULL); INSERT OR REPLACE INTO captures VALUES({key},'{}');",
            revision(&meta)
        ),
    )?;
    if limit == 0 {
        return Ok(0);
    }
    let mut total = usage(dir)?;
    if total <= limit {
        return Ok(0);
    }
    let rows = db_query(
        &db,
        &format!(
            "SELECT c.path,c.revision FROM captures c LEFT JOIN clips ON clips.path=c.path WHERE c.path!={key} AND coalesce(clips.favorite,0)=0 ORDER BY c.rowid;"
        ),
    )?;
    if rows.trim().is_empty() {
        return Ok(0);
    }
    let mut count = 0;
    for entry in serde_json::from_str::<Vec<Entry>>(&rows).map_err(|e| e.to_string())? {
        if total <= limit {
            break;
        }
        if entry.path.parent() != Some(dir) || !supported(&entry.path) {
            continue;
        }
        let Ok(current) = fs::symlink_metadata(&entry.path) else {
            continue;
        };
        if !current.is_file() || revision(&current) != entry.revision {
            continue;
        }
        let name = sql_text(entry.path.to_str().ok_or("Invalid capture name")?);
        if !Command::new("gio")
            .arg("trash")
            .arg(&entry.path)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err(
                "Could not move old recordings to Trash. Check GIO and the clip folder.".into(),
            );
        }
        db_query(
            &db,
            &format!(
                "BEGIN;DELETE FROM captures WHERE path={name}; DELETE FROM clips WHERE path={name}; DELETE FROM clip_edits WHERE path={name}; DELETE FROM clip_games WHERE path={name}; COMMIT;"
            ),
        )?;
        total = total.saturating_sub(current.len());
        count += 1;
    }
    Ok(count)
}

#[test]
fn quota_protects_latest_favorites_imports_and_replacements() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("db");
    let file = |name: &str| {
        let path = root.path().join(name);
        fs::write(&path, b"sample").unwrap();
        path
    };
    let favorite = file("star.mp4");
    saved(&data, &favorite, 0).unwrap();
    db_query(
        &database(&data).unwrap(),
        &format!(
            "INSERT INTO clips VALUES({},6,0,1,1);",
            sql_text(favorite.to_str().unwrap())
        ),
    )
    .unwrap();
    let replaced = file("replaced.mp4");
    saved(&data, &replaced, 0).unwrap();
    fs::write(&replaced, b"changed").unwrap();
    file("import.mp4");
    assert_eq!(saved(&data, &file("new.mp4"), 1).unwrap(), 0);
    assert_eq!(usage(root.path()).unwrap(), 25);
}
