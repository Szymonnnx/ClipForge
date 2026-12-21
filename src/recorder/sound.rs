use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
};

#[derive(Clone, Copy)]
pub enum Cue {
    ReplayStart,
    ClipSaved,
    LongStart,
    LongStop,
}

pub fn play(cache: &Path, cue: Cue) {
    let (name, bytes): (&str, &[u8]) = match cue {
        Cue::ReplayStart => (
            "replay-start.wav",
            include_bytes!("../../assets/sounds/replay-start.wav"),
        ),
        Cue::ClipSaved => (
            "clip-saved.wav",
            include_bytes!("../../assets/sounds/clip-saved.wav"),
        ),
        Cue::LongStart => (
            "long-start.wav",
            include_bytes!("../../assets/sounds/long-start.wav"),
        ),
        Cue::LongStop => (
            "long-stop.wav",
            include_bytes!("../../assets/sounds/long-stop.wav"),
        ),
    };
    let folder = cache.join("sounds");
    let _ = thread::Builder::new()
        .name("clipforge-sound".into())
        .spawn(move || {
            if fs::create_dir_all(&folder).is_err() {
                return;
            }
            let path = folder.join(name);
            if !fs::read(&path).is_ok_and(|content| content == bytes)
                && fs::write(&path, bytes).is_err()
            {
                return;
            }
            let result = Command::new("timeout")
                .args(["3s", "pw-play"])
                .arg(&path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !result.is_ok_and(|status| status.success()) {
                let _ = Command::new("timeout")
                    .args(["3s", "paplay"])
                    .arg(path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        });
}
