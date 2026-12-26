use iced::widget::image::Handle;
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::Path,
    process::Command,
};

pub const COUNT: usize = 10;
pub const WIDTH: u32 = 160;
pub const HEIGHT: u32 = 90;
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

#[derive(Debug, Clone, Default)]
pub enum Filmstrip {
    #[default]
    Waiting,
    Loading,
    Ready(Vec<Handle>),
    Failed(String),
}

#[cfg(test)]
fn load(path: &Path, cache: &Path, duration: f64) -> Result<Vec<Handle>, String> {
    load_while(path, cache, duration, || true)
}

pub fn load_while(
    path: &Path,
    cache: &Path,
    duration: f64,
    current: impl Fn() -> bool,
) -> Result<Vec<Handle>, String> {
    load_range(path, cache, 0., duration, current)
}
pub fn load_range(
    path: &Path,
    cache: &Path,
    offset: f64,
    duration: f64,
    current: impl Fn() -> bool,
) -> Result<Vec<Handle>, String> {
    if !duration.is_finite() || duration <= 0.0 {
        return Err("Video duration is unknown.".into());
    }
    if !current() {
        return Ok(vec![]);
    }
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    let mut hash = DefaultHasher::new();
    (
        path,
        metadata.len(),
        metadata.modified().ok(),
        duration.to_bits(),
        COUNT,
        WIDTH,
        HEIGHT,
    )
        .hash(&mut hash);
    // Keep using the original cache for the full strip. Avoid filling disk
    // with an unbounded number of playhead-specific zoom windows.
    if offset != 0. {
        offset.to_bits().hash(&mut hash);
    }
    let cache = cache.join("filmstrips");
    let target = cache.join(format!("{:016x}.rgba", hash.finish()));
    let cached = fs::read(&target)
        .ok()
        .filter(|bytes| bytes.len() == FRAME_BYTES * COUNT);
    let bytes = if let Some(bytes) = cached {
        bytes
    } else {
        let mut bytes = Vec::with_capacity(FRAME_BYTES * COUNT);
        for index in 0..COUNT {
            if !current() {
                return Ok(vec![]);
            }
            let time = offset + duration * (index as f64 + 0.5) / COUNT as f64;
            let output = Command::new("ffmpeg")
                .args(["-nostdin", "-v", "error", "-threads", "1", "-ss", &format!("{time:.6}"), "-i"])
                .arg(path)
                .args(["-map", "0:v:0", "-frames:v", "1", "-filter_threads", "1", "-vf", "scale=160:90:force_original_aspect_ratio=decrease,pad=160:90:(ow-iw)/2:(oh-ih)/2,setsar=1", "-pix_fmt", "rgba", "-threads", "1", "-f", "rawvideo", "pipe:1"])
                .output()
                .map_err(|error| format!("FFmpeg: {error}"))?;
            if !output.status.success() || output.stdout.len() != FRAME_BYTES {
                // A video may end before the container's reported duration (e.g. longer audio).
                if output.status.success() && output.stdout.is_empty() && !bytes.is_empty() {
                    bytes.extend_from_within(bytes.len() - FRAME_BYTES..);
                    continue;
                }
                return Err(format!(
                    "Could not decode timeline frame {}: {}",
                    index + 1,
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            bytes.extend(output.stdout);
        }
        if offset == 0.
            && fs::create_dir_all(&cache).is_ok()
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(&cache)
            && temp.write_all(&bytes).is_ok()
        {
            let _ = temp.persist(target);
        }
        bytes
    };
    let bytes = bytes::Bytes::from(bytes);
    Ok((0..COUNT)
        .map(|i| {
            Handle::from_rgba(
                WIDTH,
                HEIGHT,
                bytes.slice(i * FRAME_BYTES..(i + 1) * FRAME_BYTES),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_reuses_filmstrip() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let clip = temp.path().join("sample.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=10",
                "-t",
                "2",
                "-c:v",
                "mpeg4",
            ])
            .arg(&clip)
            .status()
            .expect("FFmpeg");
        assert!(status.success());
        let visits = std::cell::Cell::new(0);
        let cancelled = load_while(&clip, temp.path(), 2.0, || {
            visits.set(visits.get() + 1);
            visits.get() < 3
        })
        .unwrap();
        assert!(cancelled.is_empty());
        assert!(!temp.path().join("filmstrips").exists());
        assert_eq!(load(&clip, temp.path(), 2.0).expect("frames").len(), COUNT);
        let directory = temp.path().join("filmstrips");
        let cache = fs::read_dir(&directory)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let modified = fs::metadata(&cache).unwrap().modified().unwrap();
        let frames = fs::read(&cache).unwrap();
        assert_ne!(
            &frames[..FRAME_BYTES],
            &frames[FRAME_BYTES..2 * FRAME_BYTES]
        );
        assert_eq!(load(&clip, temp.path(), 2.0).unwrap().len(), COUNT);
        assert_eq!(fs::metadata(&cache).unwrap().modified().unwrap(), modified);
    }
}
