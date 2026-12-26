use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::Instant,
};

pub struct Performance {
    start: Instant,
    last: Instant,
    peak_recorder_kib: u64,
    peak_app_kib: u64,
    recorder_ticks: u64,
    app_start_ticks: u64,
    gpu_memory: Arc<Mutex<MemorySnapshot>>,
}
#[derive(Default)]
struct MemorySnapshot {
    global: Vec<u64>,
    app: Option<u64>,
    recorder: Option<u64>,
}

fn frame_buffer(report: &str, pid: u32) -> Option<u64> {
    report
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            fields.next()?.parse::<u32>().ok()?;
            if fields.next()?.parse::<u32>().ok()? != pid {
                return None;
            }
            fields.next()?;
            fields.next()?.parse::<u64>().ok()
        })
        .reduce(|a, b| a + b)
}

#[test]
fn gpu_memory_is_per_pid_and_missing_is_unknown() {
    let report =
        "# gpu pid type fb ccpm command\n0 55 G 86 0 gsr\n0 45 G - - other\n1 55 G 15 0 gsr";
    assert_eq!(frame_buffer(report, 55), Some(101));
    assert_eq!(frame_buffer(report, 45), None);
}

fn memory(pid: u32) -> u64 {
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmRSS:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

fn ticks(pid: u32) -> u64 {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let (_, fields) = stat.rsplit_once(") ")?;
            let mut fields = fields.split_whitespace().skip(11);
            Some(fields.next()?.parse::<u64>().ok()? + fields.next()?.parse::<u64>().ok()?)
        })
        .unwrap_or(0)
}

impl Performance {
    pub fn new(pid: u32, nvidia: bool) -> Self {
        let now = Instant::now();
        let gpu_memory = Arc::new(Mutex::new(MemorySnapshot::default()));
        if nvidia {
            let target = gpu_memory.clone();
            let _ = std::thread::Builder::new()
                .name("clipforge-vram-sample".into())
                .spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if let Ok(result) = Command::new("timeout")
                        .args([
                            "3s",
                            "nvidia-smi",
                            "--query-gpu=memory.used",
                            "--format=csv,noheader,nounits",
                        ])
                        .output()
                        && result.status.success()
                        && let Ok(mut sample) = target.lock()
                    {
                        sample.global = String::from_utf8_lossy(&result.stdout)
                            .lines()
                            .filter_map(|line| line.trim().parse().ok())
                            .collect();
                    }
                    if let Ok(out) = Command::new("timeout")
                        .args(["3s", "nvidia-smi", "pmon", "-s", "m", "-c", "1"])
                        .output()
                        && out.status.success()
                        && let Ok(mut snapshot) = target.lock()
                    {
                        let text = String::from_utf8_lossy(&out.stdout);
                        snapshot.app = frame_buffer(&text, std::process::id());
                        snapshot.recorder = frame_buffer(&text, pid);
                    }
                });
        }
        Self {
            start: now,
            last: now,
            peak_recorder_kib: 0,
            peak_app_kib: 0,
            recorder_ticks: 0,
            app_start_ticks: ticks(std::process::id()),
            gpu_memory,
        }
    }
    pub fn sample(&mut self, pid: u32) {
        if self.last.elapsed().as_secs() < 1 {
            return;
        }
        self.last = Instant::now();
        self.peak_recorder_kib = self.peak_recorder_kib.max(memory(pid));
        self.peak_app_kib = self.peak_app_kib.max(memory(std::process::id()));
        self.recorder_ticks = self.recorder_ticks.max(ticks(pid));
    }
    pub fn report(&self, cache: &Path) {
        if self.peak_recorder_kib == 0 {
            return;
        }
        let seconds = self.start.elapsed().as_secs_f64();
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let app_ticks = ticks(std::process::id()).saturating_sub(self.app_start_ticks);
        let gpu = self.gpu_memory.lock().ok();
        let result = serde_json::json!({
            "clipforge_average_cpu_percent_one_core":app_ticks as f64/hz/seconds.max(0.001)*100.0,
            "duration_seconds":seconds,
            "gpu_total_vram_used_mib_snapshot": gpu.as_ref().map(|m|&m.global),
            "clipforge_framebuffer_mb_snapshot":gpu.as_ref().and_then(|m|m.app),
            "recorder_framebuffer_mb_snapshot":gpu.as_ref().and_then(|m|m.recorder),
            "recorder_peak_sampled_rss_mib":self.peak_recorder_kib as f64/1024.0,
            "clipforge_peak_sampled_rss_mib":self.peak_app_kib as f64/1024.0,
            "recorder_average_cpu_percent_one_core":self.recorder_ticks as f64/hz/seconds.max(0.001)*100.0,
        });
        if fs::create_dir_all(cache).is_ok()
            && let Ok(temp) = tempfile::NamedTempFile::new_in(cache)
            && serde_json::to_writer_pretty(temp.as_file(), &result).is_ok()
        {
            let _ = temp.persist(cache.join("performance.json"));
        }
    }
}

pub fn last_report(cache: &Path) -> Option<String> {
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(cache.join("performance.json")).ok()?).ok()?;
    let sample = |key: &str, unit: &str| {
        report[key]
            .as_f64()
            .map_or_else(|| "—".into(), |v| format!("{v:.1}{unit}"))
    };
    let line = |name: &str| {
        format!(
            "{} CPU   ·   {} RAM   ·   {} VRAM",
            sample(&format!("{name}_average_cpu_percent_one_core"), "%"),
            sample(&format!("{name}_peak_sampled_rss_mib"), " MiB"),
            sample(&format!("{name}_framebuffer_mb_snapshot"), " MiB")
        )
    };
    Some(format!(
        "MangoClips     {}\nRecorder      {}",
        line("clipforge"),
        line("recorder")
    ))
}

#[test]
fn report_preserves_unknown_measurements() {
    let dir = tempfile::tempdir().unwrap();
    assert!(last_report(dir.path()).is_none());
    fs::write(dir.path().join("performance.json"),r#"{"recorder_framebuffer_mb_snapshot":120,"clipforge_framebuffer_mb_snapshot":null,"clipforge_average_cpu_percent_one_core":0.41}"#).unwrap();
    let report = last_report(dir.path()).unwrap();
    assert!(
        report.contains("0.4% CPU")
            && report.contains("— VRAM")
            && report.contains("120.0 MiB VRAM")
    );
}
