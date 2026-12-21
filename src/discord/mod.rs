mod auth;
mod rpc;

pub use auth::connect;
use iced::widget::image::Handle;
pub use rpc::Presence;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

// Public Discord Application ID intentionally shared by the developer; never a secret.
pub const APPLICATION_ID: &str = "1584556406818869330";
const AVATAR_SIZE: u32 = 64;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
}

impl User {
    pub fn display_name(&self) -> &str {
        self.global_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.username)
    }
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub user: User,
    pub avatar: Option<Handle>,
}

fn avatar_path(user: &User) -> Option<String> {
    let avatar = user.avatar.as_ref()?;
    if user.id.is_empty()
        || !user.id.bytes().all(|b| b.is_ascii_digit())
        || avatar.is_empty()
        || !avatar
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    Some(format!("discord-avatar-{}-{avatar}.rgba", user.id))
}

fn pixels(bytes: Vec<u8>) -> Option<Handle> {
    if bytes.len() == (AVATAR_SIZE * AVATAR_SIZE * 4) as usize {
        Some(Handle::from_rgba(AVATAR_SIZE, AVATAR_SIZE, bytes))
    } else {
        None
    }
}

pub fn load(data: &Path) -> Option<Profile> {
    let user: User =
        serde_json::from_slice(&fs::read(data.join("discord-profile.json")).ok()?).ok()?;
    let avatar = avatar_path(&user)
        .and_then(|path| fs::read(data.join(path)).ok())
        .and_then(pixels);
    Some(Profile { user, avatar })
}

pub fn presence_enabled(data: &Path) -> bool {
    fs::read_to_string(data.join("discord-presence")).is_ok_and(|value| value.trim() == "true")
}

pub fn save_presence(data: &Path, enabled: bool) -> Result<(), String> {
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(data).map_err(|e| e.to_string())?;
    file.write_all(if enabled { b"true" } else { b"false" })
        .map_err(|e| e.to_string())?;
    file.persist(data.join("discord-presence"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn disconnect(data: &Path) -> Result<(), String> {
    if let Some(profile) = load(data)
        && let Some(path) = avatar_path(&profile.user)
    {
        let _ = fs::remove_file(data.join(path));
    }
    match fs::remove_file(data.join("discord-profile.json")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn download_avatar(user: &User, data: &Path) -> Option<Handle> {
    let cache = data.join(avatar_path(user)?);
    if let Some(handle) = fs::read(&cache).ok().and_then(pixels) {
        return Some(handle);
    }
    let url = format!(
        "https://cdn.discordapp.com/avatars/{}/{}.png?size=64",
        user.id,
        user.avatar.as_ref()?
    );
    let result = Command::new("curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--max-time",
            "8",
            "--max-filesize",
            "1048576",
            "--proto",
            "=https",
            &url,
        ])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "1",
            "-i",
            "pipe:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=64:64",
            "-pix_fmt",
            "rgba",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let write = ffmpeg.stdin.take()?.write_all(&result.stdout);
    let result = ffmpeg.wait_with_output().ok()?;
    if write.is_err()
        || !result.status.success()
        || result.stdout.len() != (AVATAR_SIZE * AVATAR_SIZE * 4) as usize
    {
        return None;
    }
    let mut rgba = result.stdout;
    for y in 0..AVATAR_SIZE {
        for x in 0..AVATAR_SIZE {
            let distance =
                ((x as f32 + 0.5 - 32.0).powi(2) + (y as f32 + 0.5 - 32.0).powi(2)).sqrt();
            rgba[((y * AVATAR_SIZE + x) * 4 + 3) as usize] =
                ((32.0 - distance).clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    let _ = fs::write(&cache, &rgba);
    pixels(rgba)
}

pub fn save_profile(data: &Path, user: User) -> Result<Profile, String> {
    if user.id.is_empty()
        || !user.id.bytes().all(|b| b.is_ascii_digit())
        || user.username.is_empty()
    {
        return Err("Discord returned an invalid profile.".into());
    }
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let avatar = download_avatar(&user, data);
    let mut file = tempfile::NamedTempFile::new_in(data).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut file, &user).map_err(|e| e.to_string())?;
    file.persist(data.join("discord-profile.json"))
        .map_err(|e| e.to_string())?;
    Ok(Profile { user, avatar })
}
