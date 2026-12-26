use semver::Version;
use serde::Deserialize;
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const API: &str = "https://api.github.com/repos/Szymonnnx/ClipForge/releases/latest";
const RELEASES: &str = "https://github.com/Szymonnnx/ClipForge/releases";
const LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Default, Debug, Clone)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Update),
    Installing,
    Installed,
    Failed(String),
}
#[derive(Clone, Debug)]
pub struct Update {
    pub version: Version,
    asset: Option<Asset>,
}
#[derive(Clone, Debug, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

fn target() -> Option<(PathBuf, &'static str)> {
    if !cfg!(target_arch = "x86_64") || std::env::var_os("CLIPFORGE_FLATPAK").is_some() {
        return None;
    }
    let (path, suffix) = if let Some(path) = std::env::var_os("CLIPFORGE_APPIMAGE") {
        (PathBuf::from(path), "x86_64.AppImage")
    } else {
        let path = std::env::current_exe().ok()?;
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let portable = path.file_name()?.to_str()?.starts_with("MangoClips-")
            && path.file_name()?.to_str()?.ends_with("-linux-x86_64");
        if !portable && path != home.join(".local/bin/mangoclips") {
            return None;
        }
        (path, "linux-x86_64")
    };
    let meta = path.symlink_metadata().ok()?;
    if !path.is_absolute()
        || !meta.is_file()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o6022 != 0
        || meta.nlink() != 1
    {
        return None;
    }
    if suffix == "x86_64.AppImage" && !is_appimage(&path) {
        return None;
    }
    Some((path, suffix))
}
fn is_appimage(path: &Path) -> bool {
    let mut header = [0; 11];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok()
        && &header[..4] == b"\x7fELF"
        && &header[8..] == b"AI\x02"
}
fn digest(asset: &Asset) -> Option<&str> {
    asset
        .digest
        .as_deref()?
        .strip_prefix("sha256:")
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn select(bytes: &[u8], current: &Version, suffix: Option<&str>) -> Result<State, String> {
    let release: Release =
        serde_json::from_slice(bytes).map_err(|_| "Unexpected GitHub response.")?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .ok_or("Unknown release tag.")?,
    )
    .map_err(|_| "Invalid release version.")?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err("Expected a stable release.".into());
    }
    if version <= *current {
        return Ok(State::Current);
    }
    let asset = suffix.and_then(|s| {
        release.assets.into_iter().find(|a| {
            a.name == format!("MangoClips-{version}-{s}")
                && (1..=LIMIT).contains(&a.size)
                && digest(a).is_some()
        })
    });
    Ok(State::Available(Update { version, asset }))
}

fn curl() -> Command {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "5",
        "--max-redirs",
        "4",
    ]);
    cmd
}
pub fn due(cache: &Path) -> bool {
    cache
        .join("release-check")
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|t| t >= Duration::from_secs(86400))
}
pub fn check(cache: &Path) -> Result<State, String> {
    let output = curl()
        .args(["--max-time", "12", "--max-filesize", "1048576", API])
        .output()
        .map_err(|_| "Install curl to check for updates.")?;
    if !output.status.success() {
        return Err("Could not reach GitHub. Try again later.".into());
    }
    let state = select(
        &output.stdout,
        &Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?,
        target().map(|(_, s)| s),
    )?;
    let _ = fs::create_dir_all(cache);
    if let Ok(temp) = tempfile::NamedTempFile::new_in(cache) {
        let _ = temp.persist(cache.join("release-check"));
    }
    Ok(state)
}

fn verify(path: &Path, asset: &Asset) -> Result<(), String> {
    let expected = digest(asset).ok_or("Missing release checksum.")?;
    if fs::metadata(path).map_err(|e| e.to_string())?.len() != asset.size {
        return Err("Incomplete download.".into());
    }
    let output = Command::new("sha256sum")
        .stdin(fs::File::open(path).map_err(|e| e.to_string())?)
        .output()
        .map_err(|_| "sha256sum is required.")?;
    if !output.status.success() || !output.stdout.starts_with(expected.as_bytes()) {
        return Err("Checksum mismatch. Update cancelled.".into());
    }
    Ok(())
}
impl Update {
    pub fn installable(&self) -> bool {
        self.asset.is_some()
    }
    pub fn apply(&self) -> Result<State, String> {
        let Some(asset) = &self.asset else {
            let status = Command::new("xdg-open")
                .arg(format!("{RELEASES}/tag/v{}", self.version))
                .status()
                .map_err(|e| e.to_string())?;
            return if status.success() {
                Ok(State::Available(self.clone()))
            } else {
                Err("Could not open GitHub.".into())
            };
        };
        let (path, suffix) = target().ok_or("Use GitHub Releases to update this installation.")?;
        if asset.name != format!("MangoClips-{}-{suffix}", self.version) {
            return Err("Unexpected package.".into());
        }
        let tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid installation path.")?)
                .map_err(|e| e.to_string())?;
        let status = curl()
            .args([
                "-L",
                "--max-time",
                "120",
                "--max-filesize",
                &asset.size.to_string(),
                "--output",
            ])
            .arg(tmp.path())
            .arg(format!(
                "{RELEASES}/download/v{}/{}",
                self.version, asset.name
            ))
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Download failed. Current version kept.".into());
        }
        if suffix == "x86_64.AppImage" && !is_appimage(tmp.path()) {
            return Err("Invalid AppImage. Current version kept.".into());
        }
        replace(tmp, &path, asset)?;
        Ok(State::Installed)
    }
}

fn replace(tmp: tempfile::NamedTempFile, path: &Path, asset: &Asset) -> Result<(), String> {
    verify(tmp.path(), asset)?;
    let mode = path.metadata().map_err(|e| e.to_string())?.mode() & 0o755;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_versions_and_exact_asset_only() {
        let data=serde_json::json!({"tag_name":"v0.10.0","draft":false,"prerelease":false,"assets":[{"name":"MangoClips-0.10.0-linux-x86_64","size":10,"digest":format!("sha256:{}","a".repeat(64))}]}).to_string();
        let check = |s: &str, target| select(s.as_bytes(), &Version::new(0, 3, 0), target);
        assert!(
            matches!(check(&data,Some("linux-x86_64")),Ok(State::Available(u)) if u.installable())
        );
        assert!(matches!(check(&data,None),Ok(State::Available(u)) if !u.installable()));
        assert!(
            matches!(check(&data.replace("sha256","bad"),Some("linux-x86_64")),Ok(State::Available(u)) if !u.installable())
        );
        assert!(matches!(
            check(&data.replace("0.10.0", "0.2.1"), None),
            Ok(State::Current)
        ));
        assert!(check(&data.replace("0.10.0", "0.4.0-beta"), None).is_err());
    }
    #[test]
    fn install_replaces_only_a_verified_download() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mangoclips");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let asset = Asset {
            name: String::new(),
            size: 3,
            digest: Some(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            ),
        };
        for data in [b"bad", b"abc"] {
            let tmp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            fs::write(tmp.path(), data).unwrap();
            assert_eq!(replace(tmp, &path, &asset).is_ok(), data == b"abc");
            assert_eq!(
                fs::read(&path).unwrap(),
                if data == b"abc" { b"abc" } else { b"old" }
            );
            assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn rejects_corrupted_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("download");
        let asset = Asset {
            name: String::new(),
            size: 3,
            digest: Some(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            ),
        };
        fs::write(&path, b"abc").unwrap();
        verify(&path, &asset).unwrap();
        fs::write(&path, b"abd").unwrap();
        assert!(verify(&path, &asset).is_err());
    }
}
