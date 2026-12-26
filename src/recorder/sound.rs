use std::{
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    ReplayStart,
    ClipSaved,
    LongStart,
    LongStop,
}

impl Cue {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::ReplayStart, "Replay ready"),
        (Self::ClipSaved, "Clip saved"),
        (Self::LongStart, "Recording started"),
        (Self::LongStop, "Recording saved"),
    ];
    fn builtin(self) -> &'static [u8] {
        match self {
            Self::ReplayStart => include_bytes!("../../assets/sounds/replay-start.wav"),
            Self::ClipSaved => include_bytes!("../../assets/sounds/clip-saved.wav"),
            Self::LongStart => include_bytes!("../../assets/sounds/long-start.wav"),
            Self::LongStop => include_bytes!("../../assets/sounds/long-stop.wav"),
        }
    }
}

fn pcm(bytes: &[u8]) -> bool {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return false;
    }
    let mut chunks = &bytes[12..];
    let mut rate = 0;
    let mut samples = 0;
    while let Some(header) = chunks.get(..8) {
        let n = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let Some(data) = chunks.get(8..8 + n) else {
            return false;
        };
        match &header[..4] {
            b"fmt " if n >= 16 && rate == 0 => {
                let channels = u16::from_le_bytes([data[2], data[3]]);
                let hz = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
                let bits = u16::from_le_bytes([data[14], data[15]]);
                if data[..2] != [1, 0]
                    || !(1..=2).contains(&channels)
                    || !(8000..=96000).contains(&hz)
                    || !matches!(bits, 8 | 16 | 24 | 32)
                {
                    return false;
                }
                rate = hz as usize * channels as usize * bits as usize / 8;
            }
            b"data" => samples += n,
            _ => {}
        }
        chunks = chunks.get(8 + n + n % 2..).unwrap_or_default();
    }
    samples > 0 && samples * 2 <= rate * 5
}

pub fn load(path: &Path) -> Result<Vec<u8>, String> {
    let error = "Choose a local PCM WAV up to 2.5 seconds and 2 MiB.";
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
    {
        return Err(error.into());
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| e.to_string())?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 2097152)
    {
        return Err(error.into());
    }
    let mut bytes = Vec::new();
    file.take(2097153)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2097152 || !pcm(&bytes) {
        return Err(error.into());
    }
    Ok(bytes)
}

pub fn play(cue: Cue, custom: Option<PathBuf>) {
    let _ = thread::Builder::new()
        .name("mangoclips-sound".into())
        .spawn(move || {
            let audio = custom.as_deref().and_then(|path| load(path).ok());
            let Ok(mut file) = tempfile::Builder::new().suffix(".wav").tempfile() else {
                return;
            };
            if file
                .write_all(audio.as_deref().unwrap_or_else(|| cue.builtin()))
                .is_err()
            {
                return;
            }
            for player in ["pw-play", "paplay"] {
                if Command::new("timeout")
                    .args(["-k", "1s", "3s", player])
                    .arg(file.path())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    return;
                }
            }
            tracing::warn!(?cue, "Could not play notification sound");
        });
}

#[test]
fn accepts_short_wav_and_rejects_invalid_files() {
    for (cue, _) in Cue::ALL {
        assert!(pcm(cue.builtin()));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cue.wav");
    std::fs::write(&path, Cue::ClipSaved.builtin()).unwrap();
    assert!(load(&path).is_ok());
    std::fs::write(&path, b"RIFF????WAVEdata").unwrap();
    assert!(load(&path).is_err());
    assert!(load(Path::new("relative.wav")).is_err());
}
