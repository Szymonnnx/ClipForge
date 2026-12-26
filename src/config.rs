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

        let configs = xdg_dir("XDG_CONFIG_HOME", home.join(".config"));
        let data_root = xdg_dir("XDG_DATA_HOME", home.join(".local/share"));
        // Keep existing libraries, game history and settings in place on upgrade.
        let legacy = !configs.join("mangoclips/config.json").exists()
            && (configs.join("clipforge/config.json").exists()
                || data_root.join("clipforge").is_dir());
        let folder = if legacy { "clipforge" } else { "mangoclips" };
        let data = data_root.join(folder);
        let runtime = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join("clipforge"))
            .unwrap_or_else(|| data.join("run"));

        Ok(Self {
            config: configs.join(folder).join("config.json"),
            data,
            cache: xdg_dir("XDG_CACHE_HOME", home.join(".cache")).join(folder),
            clips: home.join(if legacy {
                "Videos/ClipForge"
            } else {
                "Videos/MangoClips"
            }),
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

options!(Sensitivity {
    Strict => "Strict",
    Balanced => "Balanced",
    Relaxed => "Relaxed",
});

options!(OverlaySize { Compact => "Compact", Normal => "Standard", Large => "Large" });
impl OverlaySize {
    pub fn width(self) -> usize {
        match self {
            Self::Compact => 320,
            Self::Normal => 384,
            Self::Large => 480,
        }
    }
}
options!(OverlayTime { Short => "2 seconds", Normal => "3.2 seconds", Long => "5 seconds" });
impl OverlayTime {
    pub fn ms(self) -> u64 {
        match self {
            Self::Short => 2000,
            Self::Normal => 3200,
            Self::Long => 5000,
        }
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Overlay {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
    Desktop,
}
impl Overlay {
    pub const ALL: &[Self] = &[
        Self::BottomRight,
        Self::BottomLeft,
        Self::TopRight,
        Self::TopLeft,
        Self::Desktop,
    ];
    pub fn left(self) -> bool {
        matches!(self, Self::BottomLeft | Self::TopLeft)
    }
    pub fn top(self) -> bool {
        matches!(self, Self::TopRight | Self::TopLeft)
    }
}
impl std::fmt::Display for Overlay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BottomRight => "Bottom right",
            Self::BottomLeft => "Bottom left",
            Self::TopRight => "Top right",
            Self::TopLeft => "Top left",
            Self::Desktop => "System notifications only",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub voice_enabled: bool,
    pub sensitivity: Sensitivity,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub voice_profile: Vec<crate::voice::Phrase>,
    pub steam_art: bool,
    pub profiles: std::collections::BTreeMap<String, ReplayProfile>,
    pub notifications: bool,
    pub overlay: Overlay,
    pub overlay_size: OverlaySize,
    pub overlay_time: OverlayTime,
    pub game_alerts: bool,
    pub replay_alerts: bool,
    pub custom_sounds: [Option<PathBuf>; 4],
    pub check_updates: bool,
    pub gaming_mode: bool,
    pub reduce_motion: bool,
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
            voice_enabled: false,
            sensitivity: Sensitivity::Balanced,
            voice_profile: Vec::new(),
            steam_art: false,
            profiles: Default::default(),
            notifications: true,
            overlay: Overlay::BottomRight,
            overlay_size: OverlaySize::Normal,
            overlay_time: OverlayTime::Normal,
            game_alerts: true,
            replay_alerts: true,
            custom_sounds: Default::default(),
            check_updates: false,
            gaming_mode: true,
            reduce_motion: false,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayProfile {
    pub seconds: u16,
    pub fps: u16,
}

impl Config {
    pub fn defaults(paths: &Paths) -> Self {
        Self {
            clips_directory: paths.clips.to_string_lossy().into_owned(),
            recording: RecordingConfig::default(),
            preferences: Preferences::default(),
        }
    }

    pub fn replay_profile(&self, id: Option<&str>) -> ReplayProfile {
        id.and_then(|key| self.preferences.profiles.get(key))
            .copied()
            .unwrap_or(ReplayProfile {
                seconds: self.recording.replay_seconds,
                fps: self.recording.fps,
            })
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

        if self
            .preferences
            .profiles
            .values()
            .any(|p| !REPLAY_LENGTHS.contains(&p.seconds) || !FRAME_RATES.contains(&p.fps))
        {
            return Err("Invalid game replay profile.".into());
        }
        let p = &self.preferences;
        if (p.voice_enabled || !p.voice_profile.is_empty())
            && !crate::voice::valid(&p.voice_profile)
        {
            return Err("Train the voice command before enabling it.".into());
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
            clips: root.join("Videos/MangoClips"),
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
    fn profile_is_local_to_one_game() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths(root.path());
        let mut c = Config::defaults(&paths);
        assert!(!c.preferences.steam_art && !c.preferences.check_updates);
        let profile = ReplayProfile {
            seconds: 90,
            fps: 30,
        };
        c.preferences.profiles.insert("steam:7".into(), profile);
        c.save(&paths.config).unwrap();
        let mut c = Config::load(&paths.config).unwrap().unwrap();
        assert_eq!(c.replay_profile(Some("steam:7")), profile);
        assert_eq!(c.replay_profile(Some("steam:8")), c.replay_profile(None));
        c.preferences.profiles.get_mut("steam:7").unwrap().fps = 0;
        assert!(c.validate().is_err());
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
        config.preferences.overlay = Overlay::TopLeft;
        config.preferences.overlay_size = OverlaySize::Large;
        config.preferences.overlay_time = OverlayTime::Short;
        config.preferences.game_alerts = false;
        config.preferences.replay_alerts = false;
        config.preferences.sensitivity = Sensitivity::Strict;
        config.preferences.custom_sounds[1] = Some(temp.path().join("clip.wav"));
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
    fn voice_requires_an_explicit_opt_in_and_three_examples() {
        let temp = tempfile::tempdir().unwrap();
        let paths = paths(temp.path());
        let mut config = Config::defaults(&paths);
        assert!(!config.preferences.voice_enabled && config.preferences.voice_profile.is_empty());
        let mut old = serde_json::to_value(&config).unwrap();
        old["preferences"]
            .as_object_mut()
            .unwrap()
            .remove("voice_enabled");
        let legacy: Config = serde_json::from_value(old).unwrap();
        assert_eq!(legacy, config);
        config.preferences.voice_enabled = true;
        assert!(config.validate().is_err());
        config.preferences.voice_profile = vec![vec![[6; 12]; 50]; 3];
        config.save(&paths.config).unwrap();
        assert_eq!(Config::load(&paths.config).unwrap(), Some(config.clone()));
        config.preferences.voice_enabled = false;
        config.preferences.voice_profile.clear();
        config.save(&paths.config).unwrap();
        assert!(
            !fs::read_to_string(paths.config)
                .unwrap()
                .contains("voice_profile")
        );
    }

    #[test]
    fn invalid_json_is_reported() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let paths = paths(temp.path());
        fs::write(&paths.config, b"{").expect("write corrupt settings");
        assert!(Config::load(&paths.config).is_err());
    }
}
