//! Read a bounded envelope off the UI thread. Only the envelope is cached.
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const POINTS: usize = 4096;
const RATE: usize = 8000;
#[derive(Clone, Debug)]
pub struct Audio {
    pub tracks: usize,
    pub peaks: Vec<u8>,
}

pub fn analyze(
    path: &Path,
    cache: &Path,
    duration: f64,
    current: impl Fn() -> bool,
) -> Result<Audio, String> {
    if !duration.is_finite() || duration <= 0. {
        return Err("Video duration is unknown.".into());
    }
    let meta = path.metadata().map_err(|e| e.to_string())?;
    let mut hash = DefaultHasher::new();
    (
        path,
        meta.len(),
        meta.modified().ok(),
        duration.to_bits(),
        POINTS,
    )
        .hash(&mut hash);
    let folder = cache.join("waveforms");
    let file = folder.join(format!("{:016x}.bin", hash.finish()));
    if file
        .metadata()
        .is_ok_and(|m| m.len() == (POINTS + 1) as u64)
        && let Ok(bytes) = fs::read(&file)
        && bytes.len() == POINTS + 1
    {
        return Ok(Audio {
            tracks: bytes[0] as usize,
            peaks: bytes[1..].to_vec(),
        });
    }
    if !current() {
        return Err("Cancelled".into());
    }
    let probe = Command::new("timeout")
        .args([
            "-k",
            "1",
            "8",
            "ffprobe",
            "-protocol_whitelist",
            "file",
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if !probe.status.success() {
        return Err("Audio analysis failed".into());
    }
    let tracks = String::from_utf8_lossy(&probe.stdout)
        .lines()
        .filter(|s| s.trim().parse::<usize>().is_ok())
        .count();
    if tracks == 0 {
        return Ok(Audio {
            tracks,
            peaks: vec![],
        });
    }
    if !current() {
        return Err("Cancelled".into());
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-filter_complex_threads",
        "1",
        "-protocol_whitelist",
        "file",
        "-i",
    ])
    .arg(path);
    if tracks == 2 {
        cmd.args([
            "-filter_complex",
            "[0:a:0][0:a:1]amix=inputs=2:duration=longest[m]",
            "-map",
            "[m]",
        ]);
    } else {
        cmd.args(["-map", "0:a:0"]);
    }
    let mut child = cmd
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut buf = [0u8; 8192];
    let mut peaks = vec![0u8; POINTS];
    let mut pos = 0usize;
    let width = (duration * RATE as f64 / POINTS as f64).max(0.001);
    let mut pending = 0;
    let mut failed = false;
    if let Some(mut out) = child.stdout.take() {
        loop {
            if !current() {
                failed = true;
                break;
            }
            let n = match out.read(&mut buf[pending..]) {
                Ok(0) => break,
                Ok(n) => n + pending,
                Err(_) => {
                    failed = true;
                    break;
                }
            };
            for &sample in buf[..n].as_chunks::<2>().0 {
                let i = ((pos as f64 / width) as usize).min(POINTS - 1);
                let peak = (i16::from_le_bytes(sample).unsigned_abs() / 128).min(255) as u8;
                peaks[i] = peaks[i].max(peak);
                pos += 1;
            }
            pending = n % 2;
            if pending != 0 {
                buf[0] = buf[n - 1];
            }
        }
    }
    if failed {
        let _ = child.kill();
    }
    if !child.wait().is_ok_and(|s| s.success()) || failed || pos == 0 {
        return Err("Waveform unavailable".into());
    }
    if fs::create_dir_all(&folder).is_ok()
        && let Ok(mut temp) = tempfile::NamedTempFile::new_in(&folder)
        && temp.write_all(&[tracks.min(255) as u8]).is_ok()
        && temp.write_all(&peaks).is_ok()
    {
        let _ = temp.persist(file);
    }
    Ok(Audio { tracks, peaks })
}
