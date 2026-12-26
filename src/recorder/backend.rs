use crate::config::{Codec, Config, Paths, Quality, RecordingConfig, Resolution};
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const BACKEND: &str = "gpu-screen-recorder";
pub const AUTOMATIC: &str = "Automatic";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    size: Option<(u32, u32)>,
}

impl Source {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            size: None,
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.name.as_str(), self.size) {
            (super::display::ACTIVE, _) => formatter.write_str("Active display at capture start"),
            (AUTOMATIC, _) => formatter.write_str("Automatic (first display)"),
            ("portal", _) => formatter.write_str("Choose screen via desktop portal"),
            (name, Some((width, height))) => write!(formatter, "{name} · {width} × {height}"),
            (name, None) => write!(formatter, "{name} (unavailable)"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub label: String,
}

impl AudioDevice {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

impl fmt::Display for AudioDevice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

#[derive(Debug, Clone)]
pub struct Capabilities {
    pub version: String,
    pub vendor: String,
    pub model: String,
    pub sources: Vec<Source>,
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    codecs: Vec<String>,
}

impl Capabilities {
    pub fn encoder_for(&self, codec: Codec) -> Option<&'static str> {
        let (native, vulkan) = match codec {
            Codec::H264 => ("h264", "h264_vulkan"),
            Codec::Hevc => ("hevc", "hevc_vulkan"),
            Codec::Av1 => ("av1", "av1_vulkan"),
        };
        [native, vulkan]
            .into_iter()
            .find(|name| self.codecs.iter().any(|codec| codec == name))
    }

    pub fn supported_codecs(&self) -> Vec<Codec> {
        Codec::ALL
            .iter()
            .copied()
            .filter(|codec| self.encoder_for(*codec).is_some())
            .collect()
    }

    pub fn encoder_label(&self, codec: Codec) -> Option<String> {
        let encoder = self.encoder_for(codec)?;
        let technology = if encoder.ends_with("_vulkan") {
            "Vulkan Video"
        } else {
            match self.vendor.as_str() {
                "nvidia" => "NVENC",
                "amd" | "intel" => "VA-API",
                _ => "Hardware encoder",
            }
        };
        Some(format!("{codec} · {technology}"))
    }

    pub fn source(&self, selected: &str) -> Option<&Source> {
        if selected == AUTOMATIC {
            self.sources
                .iter()
                .find(|source| source.size.is_some())
                .or_else(|| self.sources.iter().find(|source| source.name == "portal"))
        } else {
            self.sources.iter().find(|source| source.name == selected)
        }
    }

    pub fn validate_recording(&self, config: &RecordingConfig) -> Result<(), String> {
        if self.encoder_for(config.codec).is_none() {
            return Err(format!(
                "{} hardware encoding is unavailable. Choose a supported codec in Advanced.",
                config.codec
            ));
        }
        if config.source != super::display::ACTIVE && self.source(&config.source).is_none() {
            return Err(
                "The selected monitor is unavailable. Choose a monitor in Recording.".into(),
            );
        }
        if config.system_audio
            && !self
                .outputs
                .iter()
                .any(|device| device.id == config.output_device)
        {
            return Err("Selected output device is unavailable. Choose the default output or refresh devices.".into());
        }
        if config.microphone
            && !self
                .inputs
                .iter()
                .any(|device| device.id == config.input_device)
        {
            return Err(
                "Selected microphone is unavailable. Choose the default input or refresh devices."
                    .into(),
            );
        }
        Ok(())
    }
}

pub(super) fn parse_info(version: String, output: &str) -> Capabilities {
    let mut info = Capabilities {
        version,
        vendor: "unknown".into(),
        model: "Unknown GPU".into(),
        sources: Vec::new(),
        outputs: vec![AudioDevice::new("default_output", "Default system audio")],
        inputs: vec![AudioDevice::new("default_input", "Default microphone")],
        codecs: Vec::new(),
    };
    let mut section = "";
    for line in output.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("section=") {
            section = name;
            continue;
        }
        match section {
            "gpu_info" => {
                if let Some(vendor) = line.strip_prefix("vendor|") {
                    info.vendor = vendor.to_owned();
                    info.model = match vendor {
                        "nvidia" => "NVIDIA",
                        "amd" => "AMD",
                        "intel" => "Intel",
                        _ => "Unknown GPU",
                    }
                    .into();
                }
            }
            "video_codecs" => {
                if matches!(
                    line,
                    "h264" | "hevc" | "av1" | "h264_vulkan" | "hevc_vulkan" | "av1_vulkan"
                ) {
                    info.codecs.push(line.to_owned());
                }
            }
            "capture_options" if line == "portal" => info.sources.push(Source {
                name: line.into(),
                size: None,
            }),
            "capture_options" => {
                if let Some((name, size)) = line.split_once('|')
                    && !name.is_empty()
                    && !name.starts_with('/')
                    && let Some((width, height)) = size.split_once('x')
                    && let (Ok(width), Ok(height)) = (width.parse::<u32>(), height.parse::<u32>())
                    && width > 0
                    && height > 0
                {
                    info.sources.push(Source {
                        name: name.into(),
                        size: Some((width, height)),
                    });
                }
            }
            _ => {}
        }
    }
    info
}

/// Short-lived diagnostics are bounded and drain their output into temporary files.
fn run_diagnostic(
    program: &str,
    args: &[&str],
    limit: Duration,
    cancelled: &AtomicBool,
) -> Result<(ExitStatus, String, String), String> {
    let mut stdout = tempfile::tempfile().map_err(|error| error.to_string())?;
    let mut stderr = tempfile::tempfile().map_err(|error| error.to_string())?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().map_err(|error| error.to_string())?)
        .stderr(stderr.try_clone().map_err(|error| error.to_string())?)
        .spawn()
        .map_err(|error| format!("Cannot run {program}: {error}"))?;
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !cancelled.load(Ordering::Relaxed) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(80));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} diagnostic timed out or was cancelled."));
            }
        }
    };
    let read = |file: &mut File| -> io::Result<String> {
        file.rewind()?;
        let mut bytes = Vec::new();
        file.take(128 * 1024).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok((
        status,
        read(&mut stdout).map_err(|error| error.to_string())?,
        read(&mut stderr).map_err(|error| error.to_string())?,
    ))
}

fn diagnostic_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|line| line.to_ascii_lowercase().contains("error"))
        .or_else(|| text.lines().rev().find(|line| !line.trim().is_empty()))
        .unwrap_or("No diagnostic message was returned.")
        .chars()
        .take(500)
        .collect()
}

pub fn probe(cancelled: &AtomicBool) -> Result<Capabilities, String> {
    let (status, version, _) =
        run_diagnostic(BACKEND, &["--version"], Duration::from_secs(3), cancelled).map_err(
            |error| format!("{error}. Install GPU Screen Recorder from your distribution."),
        )?;
    if !status.success() {
        return Err("GPU Screen Recorder could not report its version.".into());
    }
    let (_, help, errors) =
        run_diagnostic(BACKEND, &["--help"], Duration::from_secs(3), cancelled)?;
    if !help.contains("-ipc") && !errors.contains("-ipc") {
        return Err("GPU Screen Recorder is too old for replay IPC. Update it first.".into());
    }

    let (status, output, errors) =
        run_diagnostic(BACKEND, &["--info"], Duration::from_secs(15), cancelled)?;
    if !status.success() {
        tracing::warn!(%errors, "GPU Screen Recorder detection failed");
        return Err(format!(
            "GPU detection failed: {}",
            diagnostic_line(&errors)
        ));
    }
    let mut info = parse_info(version.trim().into(), &output);
    // The DRM card is reported by the backend. PCI enumeration is optional.
    if let Some(card) = output
        .lines()
        .find_map(|line| line.strip_prefix("card_path|"))
        && let Some(card) = Path::new(card).file_name()
        && let Ok(device) = fs::read_link(Path::new("/sys/class/drm").join(card).join("device"))
        && let Some(slot) = device.file_name().and_then(|name| name.to_str())
        && let Ok((status, output, _)) =
            run_diagnostic("lspci", &["-s", slot], Duration::from_secs(2), cancelled)
        && status.success()
        && let Some((_, model)) = output.lines().next().and_then(|line| line.split_once(": "))
    {
        info.model = model.trim().into();
    }
    if info.supported_codecs().is_empty() {
        tracing::warn!(%errors, "No supported hardware video encoders");
        return Err(if errors.trim().is_empty() {
            "No compatible H.264, HEVC or AV1 hardware encoder was reported.".into()
        } else {
            format!(
                "No supported hardware encoder: {}",
                diagnostic_line(&errors)
            )
        });
    }
    if info.sources.is_empty() {
        return Err("No monitor or desktop portal was reported by GPU Screen Recorder.".into());
    }
    if let Ok((status, devices, _)) = run_diagnostic(
        BACKEND,
        &["--list-audio-devices"],
        Duration::from_secs(4),
        cancelled,
    ) && status.success()
    {
        for line in devices.lines() {
            if let Some((name, label)) = line.split_once('|') {
                let name = name.strip_prefix("device:").unwrap_or(name);
                if name.starts_with("default_") || name.is_empty() {
                    continue;
                }
                let device = AudioDevice::new(format!("device:{name}"), label);
                if name.ends_with(".monitor") {
                    info.outputs.push(device);
                } else {
                    info.inputs.push(device);
                }
            }
        }
    }
    Ok(info)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveInfo {
    pub recording: RecordingConfig,
    pub source: String,
    pub encoder: String,
    pub output: PathBuf,
}

fn bitrate(config: &RecordingConfig, native_size: Option<(u32, u32)>) -> u32 {
    let (width, height) = match config.resolution {
        Resolution::P720 => (1280, 720),
        Resolution::P1080 => (1920, 1080),
        Resolution::P1440 => (2560, 1440),
        Resolution::Native => native_size.unwrap_or((1920, 1080)),
    };
    let base = match config.quality {
        Quality::Medium => 8_000.0,
        Quality::High => 16_000.0,
        Quality::VeryHigh => 24_000.0,
        Quality::Ultra => 32_000.0,
    };
    (base * f64::from(width) * f64::from(height) / (1920.0 * 1080.0) * f64::from(config.fps) / 60.0)
        .round()
        .clamp(2_000.0, 64_000.0) as u32
}

fn replay_arguments(
    config: &RecordingConfig,
    source: &Source,
    encoder: &str,
    output: &Path,
    socket: &Path,
) -> Vec<OsString> {
    let resolution = match config.resolution {
        Resolution::P720 => "1280x720",
        Resolution::P1080 => "1920x1080",
        Resolution::P1440 => "2560x1440",
        Resolution::Native => "0x0",
    };
    let mut args: Vec<OsString> = [
        "-w",
        &source.name,
        "-f",
        &config.fps.to_string(),
        "-s",
        resolution,
        "-k",
        encoder,
        "-encoder",
        "gpu",
        "-fallback-cpu-encoding",
        "no",
        "-c",
        "mp4",
        "-ac",
        "aac",
        "-bm",
        "cbr",
        "-q",
        &bitrate(config, source.size).to_string(),
        "-r",
        &config.replay_seconds.to_string(),
        "-replay-storage",
        "ram",
        "-restart-replay-on-save",
        "no",
        "-exclude-metadata",
        "yes",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();

    match (
        config.system_audio,
        config.microphone,
        config.separate_audio_tracks,
    ) {
        (true, true, true) => args
            .extend(["-a", &config.output_device, "-a", &config.input_device].map(OsString::from)),
        (true, true, false) => args.extend([
            OsString::from("-a"),
            OsString::from(format!("{}|{}", config.output_device, config.input_device)),
        ]),
        (true, false, _) => args.extend(["-a", &config.output_device].map(OsString::from)),
        (false, true, _) => args.extend(["-a", &config.input_device].map(OsString::from)),
        (false, false, _) => {}
    }
    args.extend([
        OsString::from("-o"),
        output.as_os_str().to_owned(),
        OsString::from("-ipc"),
        socket.as_os_str().to_owned(),
    ]);
    args
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    Replay,
    Long,
}

fn capture_arguments(
    config: &RecordingConfig,
    source: &Source,
    encoder: &str,
    output: &Path,
    socket: &Path,
    mode: CaptureMode,
) -> Vec<OsString> {
    let mut args = replay_arguments(config, source, encoder, output, socket);
    if mode == CaptureMode::Long {
        // GSR can write a full session and a rolling buffer using one hardware encoder.
        args.extend([OsString::from("-ro"), output.as_os_str().to_owned()]);
    }
    args
}

pub fn recording_for_mode(config: &RecordingConfig, mode: CaptureMode) -> RecordingConfig {
    let mut recording = config.clone();
    if mode == CaptureMode::Long {
        // Ctrl+F8 explicitly opts in to both audio sources for this session.
        recording.system_audio = true;
        recording.microphone = true;
        recording.separate_audio_tracks = false;
    }
    recording
}

pub struct Session {
    pub child: Child,
    pub info: ActiveInfo,
    log: PathBuf,
}

impl Session {
    pub fn spawn(
        config: &Config,
        caps: &Capabilities,
        paths: &Paths,
        socket: &Path,
        mode: CaptureMode,
    ) -> Result<Self, String> {
        config.validate()?;
        let mut recording = recording_for_mode(&config.recording, mode);
        if recording.source == super::display::ACTIVE {
            let detected = if caps.sources.iter().filter(|s| s.size.is_some()).count() == 1 {
                caps.sources
                    .iter()
                    .find(|s| s.size.is_some())
                    .map(|s| s.name.clone())
            } else {
                super::display::active()
            };
            recording.source=detected.filter(|name|caps.sources.iter().any(|s|s.size.is_some() && s.name==*name))
                .ok_or("Cannot identify the active monitor. Choose a display or the desktop portal in Recording.")?;
        }
        caps.validate_recording(&recording)?;
        let source = caps
            .source(&recording.source)
            .ok_or("Capture source unavailable.")?;
        let encoder = caps
            .encoder_for(recording.codec)
            .ok_or("Hardware encoder unavailable.")?;
        fs::create_dir_all(&config.clips_directory)
            .map_err(|error| format!("Cannot create clip folder: {error}"))?;
        let output =
            fs::canonicalize(&config.clips_directory).map_err(|error| error.to_string())?;
        fs::create_dir_all(&paths.cache).map_err(|error| error.to_string())?;
        let log = paths.cache.join("recorder.log");
        let stderr = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&log)
            .map_err(|error| format!("Cannot open recorder log: {error}"))?;
        let mut command = Command::new(BACKEND);
        command
            .args(capture_arguments(
                &recording, source, encoder, &output, socket, mode,
            ))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .process_group(0);

        if config.preferences.gaming_mode && caps.vendor == "amd" {
            command.args(["-low-power", "yes"]);
        }
        if source.name == "portal" {
            command.args([
                OsString::from("-restore-portal-session"),
                OsString::from("yes"),
                OsString::from("-portal-session-token-filepath"),
                paths.runtime.join("portal-session-token").into_os_string(),
            ]);
        }

        // GSR itself is unprivileged. Deliver SIGINT if the owning process dies.
        let parent = std::process::id();
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(
                    libc::PR_SET_PDEATHSIG,
                    libc::SIGINT as libc::c_ulong,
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
        let child = command
            .spawn()
            .map_err(|error| format!("Cannot start GPU Screen Recorder: {error}"))?;
        Ok(Self {
            child,
            info: ActiveInfo {
                recording: recording.clone(),
                source: source.name.clone(),
                encoder: caps
                    .encoder_label(recording.codec)
                    .unwrap_or_else(|| encoder.into()),
                output,
            },
            log,
        })
    }

    pub fn interrupt(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }
        // Only signal our own child. Its PID cannot be reused until it is reaped.
        if unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGINT) } == -1 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn diagnostic(&self) -> String {
        let read = (|| -> io::Result<String> {
            let mut file = File::open(&self.log)?;
            let length = file.metadata()?.len();
            file.seek(SeekFrom::Start(length.saturating_sub(8192)))?;
            let mut bytes = Vec::new();
            file.take(8192).read_to_end(&mut bytes)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        })();
        read.map(|text| diagnostic_line(&text))
            .unwrap_or_else(|error| error.to_string())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = self.interrupt();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "section=system_info\ndisplay_server|wayland\nsection=gpu_info\nvendor|nvidia\ncard_path|/dev/dri/card1\nsection=video_codecs\nh264_software\nh264_vulkan\nhevc\nsection=video_yuv444\nav1\nsection=capture_options\nDP-1|1920x1080\n/dev/video0|1280x720@10hz|yuyv\nportal\n";

    #[test]
    fn uses_actual_hardware_codecs_and_monitors() {
        let info = parse_info("6.2.3".into(), INFO);
        assert_eq!(info.encoder_for(Codec::H264), Some("h264_vulkan"));
        assert_eq!(info.encoder_for(Codec::Hevc), Some("hevc"));
        assert_eq!(info.encoder_for(Codec::Av1), None);
        assert_eq!(info.sources.len(), 2);
        assert_eq!(info.source(AUTOMATIC).expect("monitor").name, "DP-1");
    }

    #[test]
    fn long_mode_uses_one_encoder_and_explicit_audio() {
        let config = RecordingConfig::default();
        let recording = recording_for_mode(&config, CaptureMode::Long);
        assert!(recording.system_audio && recording.microphone && !recording.separate_audio_tracks);
        assert!(!recording_for_mode(&config, CaptureMode::Replay).microphone);
        let args = capture_arguments(
            &recording,
            &Source::named("DP-1"),
            "h264",
            Path::new("/tmp/clips"),
            Path::new("/tmp/gsr.sock"),
            CaptureMode::Long,
        );
        assert!(args.windows(2).any(|pair| pair == ["-ro", "/tmp/clips"]));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-a", "default_output|default_input"])
        );
        assert!(args.windows(2).any(|pair| pair == ["-encoder", "gpu"]));
    }

    #[test]
    fn default_capture_has_no_microphone_and_uses_hardware() {
        let info = parse_info("6.2.3".into(), INFO);
        let config = RecordingConfig::default();
        let args = replay_arguments(
            &config,
            info.source(AUTOMATIC).expect("monitor"),
            "h264_vulkan",
            Path::new("/tmp/Clip Forge"),
            Path::new("/tmp/gsr.sock"),
        );
        assert!(args.contains(&OsString::from("default_output")));
        assert!(
            !args
                .iter()
                .any(|arg| arg.to_string_lossy().contains("default_input"))
        );
        assert!(args.windows(2).any(|pair| pair == ["-r", "60"]));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-restart-replay-on-save", "no"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-fallback-cpu-encoding", "no"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-o", "/tmp/Clip Forge"])
        );
        assert_eq!(bitrate(&config, None), 16_000);
    }

    #[test]
    fn explicitly_selected_monitor_is_used_with_its_resolution_label() {
        let info = parse_info(
            "6.2.3".into(),
            &INFO.replace("DP-1|1920x1080", "DP-1|1920x1080\nHDMI-A-1|2560x1440"),
        );
        let settings = RecordingConfig {
            source: "HDMI-A-1".into(),
            ..RecordingConfig::default()
        };
        let source = info.source(&settings.source).expect("selected monitor");
        assert_eq!(source.to_string(), "HDMI-A-1 · 2560 × 1440");
        let args = replay_arguments(
            &settings,
            source,
            "h264_vulkan",
            Path::new("/tmp/clips"),
            Path::new("/tmp/gsr.sock"),
        );
        assert!(args.windows(2).any(|pair| pair == ["-w", "HDMI-A-1"]));
        assert!(info.source("DP-9").is_none());
    }

    #[test]
    fn microphone_is_explicit_and_tracks_follow_preference() {
        let info = parse_info("6.2.3".into(), INFO);
        let config = RecordingConfig {
            microphone: true,
            separate_audio_tracks: true,
            ..RecordingConfig::default()
        };
        let args = replay_arguments(
            &config,
            info.source(AUTOMATIC).expect("monitor"),
            "h264_vulkan",
            Path::new("/tmp/clips"),
            Path::new("/tmp/gsr.sock"),
        );
        assert!(args.windows(2).any(|pair| pair == ["-a", "default_output"]));
        assert!(args.windows(2).any(|pair| pair == ["-a", "default_input"]));
    }
}
