use serde::{Deserialize, Serialize};
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub clips: PathBuf,
    pub runtime: PathBuf,
}

impl Paths {
    pub fn discover() -> io::Result<Self> {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| io::Error::other("HOME is not an absolute path"))?;

        let data = xdg_dir("XDG_DATA_HOME", home.join(".local/share")).join("clipforge");
        let runtime = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join("clipforge"))
            .unwrap_or_else(|| data.join("run"));

        Ok(Self {
            config: xdg_dir("XDG_CONFIG_HOME", home.join(".config")).join("clipforge/config.json"),
            data,
            cache: xdg_dir("XDG_CACHE_HOME", home.join(".cache")).join("clipforge"),
            clips: home.join("Videos/ClipForge"),
            runtime,
        })
    }
}

fn xdg_dir(variable: &str, fallback: PathBuf) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(fallback)
}

macro_rules! options {
    ($name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(match self {
                    $(Self::$variant => $label),+
                })
            }
        }
    };
}

options!(Resolution {
    P720 => "720p",
    P1080 => "1080p",
    P1440 => "1440p",
    Native => "Native",
});

options!(Codec {
    H264 => "H.264",
    Hevc => "HEVC",
    Av1 => "AV1",
});

options!(Quality {
    Medium => "Medium",
    High => "High",
    VeryHigh => "Very high",
    Ultra => "Ultra",
});

pub const REPLAY_LENGTHS: &[u16] = &[15, 30, 60, 90, 120, 180, 300];
pub const FRAME_RATES: &[u16] = &[30, 60, 120];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingConfig {
    pub replay_seconds: u16,
    pub resolution: Resolution,
    pub fps: u16,
    pub codec: Codec,
    pub quality: Quality,
    pub system_audio: bool,
    pub system_volume: u8,
    pub mic_volume: u8,
    pub microphone: bool,
    pub separate_audio_tracks: bool,
    pub output_device: String,
    pub input_device: String,
    pub source: String,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            replay_seconds: 60,
            resolution: Resolution::P1080,
            fps: 60,
            codec: Codec::H264,
            quality: Quality::High,
            system_audio: true,
            system_volume: 100,
            mic_volume: 100,
            microphone: false,
            separate_audio_tracks: false,
            output_device: "default_output".into(),
            input_device: "default_input".into(),
            source: "Automatic".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub notifications: bool,
    pub gaming_mode: bool,
    pub storage_gb: u16,
    pub cleanup: bool,
    pub hover_enabled: bool,
    pub background: bool,
    pub autostart: bool,
    pub minimize_to_tray: bool,
    pub save_hotkey: String,
    // New binding uses a separate key so old F9 preferences are not repurposed.
    pub long_hotkey: String,
    pub auto_replay: bool,
    pub recording_sounds: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            notifications: true,
            gaming_mode: true,
            storage_gb: 0,
            cleanup: false,
            hover_enabled: true,
            background: false,
            autostart: false,
            minimize_to_tray: false,
            save_hotkey: "F8".into(),
            long_hotkey: "Ctrl+F8".into(),
            auto_replay: true,
            recording_sounds: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub clips_directory: String,
    #[serde(default)]
    pub recording: RecordingConfig,
    #[serde(default)]
    pub preferences: Preferences,
}

impl Config {
    pub fn defaults(paths: &Paths) -> Self {
        Self {
            clips_directory: paths.clips.to_string_lossy().into_owned(),
            recording: RecordingConfig::default(),
            preferences: Preferences::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let path = Path::new(&self.clips_directory);
        if !path.is_absolute() || self.clips_directory.contains('\0') {
            return Err("Clip directory must be an absolute path.".into());
        }
        if self.recording.system_volume > 100 || self.recording.mic_volume > 100 {
            return Err("Recording volume must be between 0 and 100%.".into());
        }
        if !REPLAY_LENGTHS.contains(&self.recording.replay_seconds) {
            return Err("Unsupported replay length.".into());
        }
        if !FRAME_RATES.contains(&self.recording.fps) {
            return Err("Unsupported frame rate.".into());
        }

        let save = self.preferences.save_hotkey.trim();
        let toggle = self.preferences.long_hotkey.trim();
        if [save, toggle]
            .iter()
            .any(|key| key.split('+').any(|part| part.trim().is_empty()))
            || crate::hotkeys::matches(save, toggle)
        {
            return Err("Choose two distinct, non-empty shortcuts.".into());
        }
        if save.chars().any(char::is_control) || toggle.chars().any(char::is_control) {
            return Err("Shortcuts cannot contain control characters.".into());
        }

        Ok(())
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Cannot read settings: {error}")),
        };

        let config: Self = serde_json::from_slice(&data)
            .map_err(|error| format!("Cannot parse settings: {error}"))?;
        config.validate()?;
        Ok(Some(config))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        match fs::metadata(&self.clips_directory) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err("Clip directory points to an existing file.".into());
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(format!("Cannot access clip directory: {error}"));
            }
            _ => {}
        }
        let directory = path.parent().ok_or("Invalid settings path.")?;
        fs::create_dir_all(directory).map_err(|error| error.to_string())?;

        // Write beside the target so the final rename is atomic.
        let mut file =
            tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        serde_json::to_writer_pretty(&mut file, self).map_err(|error| error.to_string())?;
        file.write_all(b"\n").map_err(|error| error.to_string())?;
        file.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        file.persist(path).map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(root: &Path) -> Paths {
        Paths {
            config: root.join("config.json"),
            data: root.join("data"),
            cache: root.join("cache"),
            clips: root.join("Videos/ClipForge"),
            runtime: root.join("run"),
        }
    }

    #[test]
    fn default_recording_is_safe() {
        let config = RecordingConfig::default();
        assert_eq!(config.replay_seconds, 60);
        assert_eq!(config.resolution, Resolution::P1080);
        assert_eq!(config.fps, 60);
        assert_eq!(config.codec, Codec::H264);
        assert!(!config.microphone);
    }

    #[test]
    fn saves_and_reloads_preference_changes() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let paths = paths(temp.path());
        let mut config = Config::defaults(&paths);
        assert_eq!(Config::load(&paths.config), Ok(None));
        config.save(&paths.config).expect("initial save");
        config.recording.fps = 120;
        config.recording.source = "HDMI-A-1".into();
        config.preferences.notifications = false;
        config.save(&paths.config).expect("update settings");
        assert_eq!(Config::load(&paths.config), Ok(Some(config)));
    }

    #[test]
    fn rejects_invalid_directory_without_overwriting_settings() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let paths = paths(temp.path());
        let original = Config::defaults(&paths);
        original.save(&paths.config).expect("initial save");
        let mut invalid = original.clone();
        invalid.clips_directory = "relative/path".into();
        assert!(invalid.save(&paths.config).is_err());
        assert_eq!(Config::load(&paths.config), Ok(Some(original)));
    }

    #[test]
    fn shortcuts_cannot_alias_each_other() {
        let mut config = Config::defaults(&paths(Path::new("/tmp")));
        assert!(config.validate().is_ok());
        for key in ["Control + f8", "CTRL+F8", "Ctrl++F8"] {
            config.preferences.save_hotkey = key.into();
            assert!(config.validate().is_err());
        }
    }

    #[test]
    fn invalid_json_is_reported() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let paths = paths(temp.path());
        fs::write(&paths.config, b"{").expect("write corrupt settings");
        assert!(Config::load(&paths.config).is_err());
    }
}
