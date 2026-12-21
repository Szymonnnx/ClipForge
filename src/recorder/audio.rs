//! Adjust only PulseAudio-compatible recording streams belonging to our GSR child.
use crate::config::RecordingConfig;
use serde_json::Value;
use std::process::Command;

fn pactl(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("timeout")
        .args(["2s", "pactl"])
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

fn levels(pid: u32, c: &RecordingConfig, sources: &[Value], streams: &[Value]) -> Vec<(u64, u8)> {
    let owner = pid.to_string();
    streams
        .iter()
        .filter_map(|s| {
            if s["properties"]["application.process.id"].as_str() != Some(&owner) {
                return None;
            }
            let source = sources
                .iter()
                .find(|src| src["index"].as_u64().is_some() && src["index"] == s["source"])?;
            let monitor = source["name"].as_str()?.ends_with(".monitor");
            let volume = match monitor {
                true if c.system_audio => c.system_volume,
                false if c.microphone => c.mic_volume,
                _ => return None,
            };
            Some((s["index"].as_u64()?, volume))
        })
        .collect()
}

pub fn apply(pid: u32, c: &RecordingConfig) -> bool {
    let list = |name| -> Option<Vec<Value>> {
        serde_json::from_slice(&pactl(&["-f", "json", "list", name])?).ok()
    };
    let (Some(sources), Some(streams)) = (list("sources"), list("source-outputs")) else {
        return false;
    };
    let changes = levels(pid, c, &sources, &streams);
    changes.len() == usize::from(c.system_audio) + usize::from(c.microphone)
        && changes.iter().all(|(index, volume)| {
            pactl(&[
                "set-source-output-volume",
                &index.to_string(),
                &format!("{volume}%"),
            ])
            .is_some()
        })
}

#[test]
fn only_our_streams_are_adjusted() {
    use serde_json::json;
    let c = RecordingConfig {
        system_volume: 55,
        mic_volume: 80,
        microphone: true,
        ..Default::default()
    };
    let sources = [
        json!({"index":8,"name":"speakers.monitor"}),
        json!({"index":9,"name":"mic"}),
    ];
    let stream = |pid: &str, i: u64| json!({"index":i+1,"source":i,"properties":{"application.process.id":pid}});
    assert_eq!(
        levels(
            42,
            &c,
            &sources,
            &[stream("43", 8), stream("42", 8), stream("42", 9)]
        ),
        vec![(9, 55), (10, 80)]
    );
}
