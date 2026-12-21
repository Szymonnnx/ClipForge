pub mod filmstrip;

use serde::{Deserialize, Serialize};

use std::{
    ffi::OsString,
    fmt, fs, io,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportMode {
    Fast,
    Exact,
}

impl ExportMode {
    pub const ALL: &'static [Self] = &[Self::Fast, Self::Exact];
}

impl fmt::Display for ExportMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Fast => "Fast · keyframes",
            Self::Exact => "Exact · re-encode",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportQuality {
    High,
    Balanced,
    Small,
}

impl ExportQuality {
    pub const ALL: &'static [Self] = &[Self::High, Self::Balanced, Self::Small];

    fn crf(self) -> &'static str {
        match self {
            Self::High => "18",
            Self::Balanced => "23",
            Self::Small => "28",
        }
    }
}

impl fmt::Display for ExportQuality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::High => "High quality",
            Self::Balanced => "Balanced",
            Self::Small => "Smaller file",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Editor {
    pub source: PathBuf,
    pub duration: f64,
    pub position: f64,
    pub start: f64,
    pub end: f64,
    pub scrubbing: bool,
    pub expanded_preview: bool,
    pub filmstrip: filmstrip::Filmstrip,
    pub mode: ExportMode,
    pub quality: ExportQuality,
    pub name: String,
}

impl Editor {
    pub fn new(source: PathBuf, duration: f64) -> Self {
        let duration = if duration.is_finite() {
            duration.max(0.0)
        } else {
            0.0
        };
        let name = format!(
            "{} - edited",
            source.file_stem().unwrap_or_default().to_string_lossy()
        );
        Self {
            source,
            duration,
            position: 0.0,
            start: 0.0,
            end: duration,
            scrubbing: false,
            expanded_preview: false,
            filmstrip: filmstrip::Filmstrip::Waiting,
            mode: ExportMode::Exact,
            quality: ExportQuality::High,
            name,
        }
    }

    pub fn set_duration(&mut self, duration: f64) {
        if !duration.is_finite() || duration <= 0.0 {
            return;
        }
        let was_full = (self.end - self.duration).abs() < 0.01;
        self.duration = duration;
        self.position = self.position.clamp(0.0, duration);
        let gap = duration.min(0.1);
        self.start = self.start.clamp(0.0, duration - gap);
        self.end = if was_full {
            duration
        } else {
            self.end.clamp(self.start + gap, duration)
        };
    }

    pub fn set_start(&mut self, start: f64) {
        self.start = start.clamp(0.0, (self.end - self.duration.min(0.1)).max(0.0));
    }

    pub fn set_end(&mut self, end: f64) {
        self.end = end.clamp(
            (self.start + self.duration.min(0.1)).min(self.duration),
            self.duration,
        );
    }

    pub fn edit_settings(&self, volume: u8) -> EditSettings {
        EditSettings {
            start: self.start,
            end: self.end,
            mode: self.mode,
            quality: self.quality,
            volume,
            name: self.name.clone(),
        }
    }

    pub fn restore(&mut self, settings: &EditSettings) -> u8 {
        self.set_start(settings.start);
        self.set_end(settings.end);
        self.mode = settings.mode;
        self.quality = settings.quality;
        self.name = settings.name.clone();
        settings.volume.min(100)
    }

    pub fn request(&self, volume: u8) -> ExportRequest {
        ExportRequest {
            source: self.source.clone(),
            start: self.start,
            end: self.end,
            duration: self.duration,
            mode: self.mode,
            quality: self.quality,
            volume,
            name: self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditSettings {
    start: f64,
    end: f64,
    mode: ExportMode,
    quality: ExportQuality,
    volume: u8,
    name: String,
}

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub source: PathBuf,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub mode: ExportMode,
    pub quality: ExportQuality,
    pub volume: u8,
    pub name: String,
}

impl ExportRequest {
    pub fn validate(&self) -> Result<(), String> {
        if !self.start.is_finite()
            || !self.end.is_finite()
            || !self.duration.is_finite()
            || self.start < 0.0
            || self.end <= self.start
            || self.end > self.duration + 0.001
        {
            return Err("Choose a valid trim range.".into());
        }
        let name = self.name.trim();
        let stem = name.strip_suffix(".mp4").unwrap_or(name);
        if stem.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.chars().any(char::is_control)
        {
            return Err("Choose a valid export filename.".into());
        }
        if self.mode == ExportMode::Fast && self.volume != 100 {
            return Err("Choose Exact export to change audio volume.".into());
        }
        if self.volume > 100 {
            return Err("Volume must be between 0 and 100%.".into());
        }
        if !self.source.is_absolute() || !self.source.is_file() {
            return Err("The original clip is unavailable.".into());
        }
        Ok(())
    }

    fn args(&self, destination: &Path) -> Vec<OsString> {
        let mut args: Vec<OsString> = ["-nostdin", "-v", "error", "-y", "-ss"]
            .into_iter()
            .map(OsString::from)
            .collect();
        args.push(format!("{:.6}", self.start).into());
        args.push("-i".into());
        args.push(self.source.as_os_str().to_owned());
        args.extend([
            "-t".into(),
            format!("{:.6}", self.end - self.start).into(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a?".into(),
        ]);
        match self.mode {
            ExportMode::Fast => {
                args.extend(["-c", "copy", "-avoid_negative_ts", "make_zero"].map(OsString::from))
            }
            ExportMode::Exact => {
                args.extend(
                    [
                        "-c:v",
                        "libx264",
                        "-preset",
                        "veryfast",
                        "-crf",
                        self.quality.crf(),
                        "-pix_fmt",
                        "yuv420p",
                        "-c:a",
                        "aac",
                        "-b:a",
                        "192k",
                    ]
                    .map(OsString::from),
                );
                if self.volume != 100 {
                    args.extend([
                        OsString::from("-af"),
                        format!("volume={:.2}", f64::from(self.volume) / 100.0).into(),
                    ]);
                }
            }
        }
        args.extend([
            "-movflags".into(),
            "+faststart".into(),
            "-f".into(),
            "mp4".into(),
            destination.as_os_str().to_owned(),
        ]);
        args
    }
}

fn preceding_keyframe(source: &Path, requested: f64) -> Result<f64, String> {
    if requested == 0.0 {
        return Ok(0.0);
    }
    let result = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-skip_frame",
            "nokey",
            "-show_entries",
            "frame=best_effort_timestamp_time:format=start_time",
            "-of",
            "json",
        ])
        .arg(source)
        .output()
        .map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err("Cannot detect keyframes. Try Exact export.".into());
    }
    let info: serde_json::Value = serde_json::from_slice(&result.stdout)
        .map_err(|error| format!("Cannot read keyframes: {error}"))?;
    let origin = info["format"]["start_time"]
        .as_str()
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    info["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|frame| {
            frame["best_effort_timestamp_time"]
                .as_str()?
                .parse::<f64>()
                .ok()
        })
        .map(|timestamp| (timestamp - origin).max(0.0))
        .filter(|timestamp| timestamp.is_finite() && *timestamp <= requested + 0.000_001)
        .reduce(f64::max)
        .ok_or_else(|| "No earlier keyframe was found. Try Exact export.".into())
}

pub fn export(request: ExportRequest) -> Result<PathBuf, String> {
    let folder = request
        .source
        .parent()
        .ok_or("Missing clip folder.")?
        .to_owned();
    export_to(request, &folder)
}

pub fn export_with_picker(request: ExportRequest) -> Result<Option<PathBuf>, String> {
    request.validate()?;
    let folder = request.source.parent().ok_or("Missing clip folder.")?;
    let Some(folder) = crate::desktop::pick("Export MP4 to folder", Some(folder), false)? else {
        return Ok(None);
    };
    export_to(request, &folder).map(Some)
}

fn export_to(mut request: ExportRequest, folder: &Path) -> Result<PathBuf, String> {
    request.validate()?;
    if request.mode == ExportMode::Fast {
        request.start = preceding_keyframe(&request.source, request.start)?;
    }
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Choose an existing destination folder.".into());
    }
    let mut temporary =
        tempfile::NamedTempFile::new_in(folder).map_err(|error| error.to_string())?;
    let mut command = Command::new("ffmpeg");
    command
        .args(request.args(temporary.path()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let parent = std::process::id();
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(
                libc::PR_SET_PDEATHSIG,
                libc::SIGTERM as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            ) == -1
            {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let result = command
        .output()
        .map_err(|error| format!("Cannot run FFmpeg: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "Export failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    if fs::metadata(temporary.path())
        .map_err(|error| error.to_string())?
        .len()
        == 0
    {
        return Err("FFmpeg produced an empty file.".into());
    }
    let name = request.name.trim();
    let stem = name.strip_suffix(".mp4").unwrap_or(name);
    // Persist only after the export succeeds, and never replace an existing clip.
    for index in 0..10000 {
        let filename = if index == 0 {
            format!("{stem}.mp4")
        } else {
            format!("{stem} ({index}).mp4")
        };
        let destination = folder.join(filename);
        match temporary.persist_noclobber(&destination) {
            Ok(_) => return Ok(destination),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                temporary = error.file
            }
            Err(error) => return Err(error.error.to_string()),
        }
    }
    Err("Could not find an unused export filename.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip_duration(path: &Path) -> f64 {
        let duration = Command::new("ffprobe")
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
            .expect("ffprobe");
        assert!(duration.status.success());
        String::from_utf8_lossy(&duration.stdout)
            .trim()
            .parse::<f64>()
            .expect("duration")
    }

    fn peak_volume(path: &Path) -> f64 {
        let result = Command::new("ffmpeg")
            .args(["-nostdin", "-i"])
            .arg(path)
            .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
            .output()
            .expect("volume detection");
        assert!(result.status.success());
        String::from_utf8_lossy(&result.stderr)
            .lines()
            .find_map(|line| {
                line.split_once("max_volume: ")?
                    .1
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()
            })
            .expect("max volume")
    }

    #[test]
    fn constrained_trim_and_volume() {
        let mut editor = Editor::new(PathBuf::from("/tmp/sample.mp4"), 10.0);
        editor.set_start(11.0);
        assert!(editor.start < editor.end);
        editor.set_end(0.0);
        assert!(editor.end > editor.start);
        editor.set_duration(5.0);
        assert!(editor.end <= 5.0 && editor.start < editor.end);
    }
    #[test]
    fn exports_real_video_without_overwriting_source_or_export() {
        let temp = tempfile::tempdir().expect("tempdir");
        let source = temp.path().join("clip.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=15",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440",
                "-t",
                "3",
                "-c:v",
                "libx264",
                "-g",
                "15",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
            ])
            .arg(&source)
            .status()
            .expect("ffmpeg");
        assert!(status.success());
        let original = fs::read(&source).expect("source");
        let mut editor = Editor::new(source.clone(), 3.0);
        editor.start = 0.5;
        editor.end = 2.2;
        assert!(preceding_keyframe(&source, editor.start).expect("keyframe") < 0.01);
        editor.mode = ExportMode::Fast;
        let fast = export(editor.request(100)).expect("fast export");
        assert!(fast.is_file());
        editor.mode = ExportMode::Exact;
        let exact = export(editor.request(50)).expect("exact export");
        assert_ne!(fast, exact);
        assert_eq!(fs::read(&source).expect("original"), original);
        let duration = clip_duration(&exact);
        assert!((duration - 1.7).abs() < 0.15, "duration {duration}");
        assert!(clip_duration(&fast) > duration + 0.15);
        assert!(peak_volume(&exact) < peak_volume(&source) - 4.0);
        let external = temp.path().join("exports");
        fs::create_dir(&external).expect("export directory");
        let outside = export_to(editor.request(50), &external).expect("external export");
        assert_eq!(outside.parent(), Some(external.as_path()));
        assert!(outside.is_file());
        assert_eq!(fs::read(&source).unwrap(), original);
    }
}
