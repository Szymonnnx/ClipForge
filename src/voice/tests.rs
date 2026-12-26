use super::*;
use std::io::{Seek, Write};

fn replay(input: &[u8], mode: Mode, profile: &[Phrase]) -> Vec<Event> {
    replay_with(input, mode, profile, Sensitivity::Balanced)
}
fn replay_with(
    input: &[u8],
    mode: Mode,
    profile: &[Phrase],
    sensitivity: Sensitivity,
) -> Vec<Event> {
    let mut pipe = tempfile::tempfile().unwrap();
    pipe.write_all(input).unwrap();
    pipe.rewind().unwrap();
    let (tx, mut rx) = mpsc::unbounded();
    let result = listen(
        &mut pipe,
        mode,
        profile,
        sensitivity,
        &AtomicBool::new(false),
        &tx,
    );
    if mode != Mode::Game {
        result.unwrap();
    }
    drop(tx);
    let mut events = vec![];
    while let Ok(event) = rx.try_recv() {
        if let Event::Level(level) = event {
            assert_ne!(mode, Mode::Game);
            assert!(level <= 100);
        } else {
            events.push(event);
        }
    }
    events
}

fn pattern(speed: usize, reverse: bool) -> Vec<u8> {
    let mut out = vec![0; SAMPLES * 2 * 10];
    let mut tones = [320., 890., 2600., 1180., 420., 3800.];
    if reverse {
        tones.reverse();
    }
    for hz in tones {
        for t in 0..speed * SAMPLES {
            let wave = (t as f32 * std::f32::consts::TAU * hz / 16000.).sin();
            out.extend_from_slice(&((wave * 3200.) as i16).to_le_bytes());
        }
    }
    out.resize(out.len() + SAMPLES * 2 * 32, 0);
    out
}

#[test]
fn learns_tests_and_debounces_without_a_microphone() {
    let input = [pattern(8, false), pattern(9, false), pattern(10, false)].concat();
    let events = replay(&input, Mode::Train, &[]);
    let [
        Event::Ready,
        Event::Sample(1),
        Event::Sample(2),
        Event::Trained(profile),
    ] = events.as_slice()
    else {
        panic!("training failed")
    };
    assert!(matches!(
        replay(&pattern(11, false), Mode::Test, profile).as_slice(),
        [Event::Ready, Event::Tested(true)]
    ));
    assert!(matches!(
        replay(&pattern(9, true), Mode::Test, profile).as_slice(),
        [Event::Ready, Event::Tested(false)]
    ));
    assert!(matches!(
        replay(&input, Mode::Game, profile).as_slice(),
        [Event::Ready, Event::Trigger]
    ));
    assert!(matches!(
        replay(&vec![0; 32000], Mode::Game, profile).as_slice(),
        [Event::Ready]
    ));
}

#[test]
fn rejects_monitors_and_incomplete_patterns() {
    assert_eq!(source_name("default_input").unwrap(), "@DEFAULT_SOURCE@");
    assert_eq!(
        source_name("device:alsa_input.usb").unwrap(),
        "alsa_input.usb"
    );
    for name in [
        "default_output",
        "device:alsa_output.monitor",
        "device:@DEFAULT_MONITOR@",
        "device:",
    ] {
        assert!(source_name(name).is_err());
    }
    assert!(!valid(&[]));
    assert!(!valid(&[vec![], vec![], vec![]]));
    assert!(!detect::matcher(&[], Sensitivity::Balanced)(&[]));
}

#[test]
fn cancelled_workers_cannot_trigger_a_save() {
    let mut state = State::default();
    let stop = Arc::new(AtomicBool::new(false));
    state.worker = Some(Worker {
        mode: Mode::Game,
        stop: stop.clone(),
    });
    let id = state.serial;
    assert!(state.accepts(id));
    state.stop();
    assert!(stop.load(Ordering::Acquire));
    assert!(!state.accepts(id));
}

#[test]
#[ignore = "optional synthetic PCM speech fixtures, see README"]
fn speech_fixtures() {
    let dir = std::env::var_os("MANGOCLIPS_VOICE_FIXTURES").expect("supply test fixture directory");
    let dir = std::path::PathBuf::from(dir);
    let raw = |n: usize| std::fs::read(dir.join(format!("{n}.raw"))).unwrap();
    let input = [raw(0), raw(1), raw(2)].concat();
    let events = replay(&input, Mode::Train, &[]);
    let Some(Event::Trained(profile)) = events.last() else {
        panic!("training failed")
    };
    for n in 3..18 {
        for sensitivity in Sensitivity::ALL {
            let events = replay_with(&raw(n), Mode::Game, profile, *sensitivity);
            let matched = events.iter().any(|e| matches!(e, Event::Trigger));
            println!("{sensitivity} fixture {n} matched {matched}");
            if matches!(n, 6..=12 | 15 | 16) {
                assert!(!matched, "{sensitivity} file {n}");
            }
            if *sensitivity == Sensitivity::Balanced && n != 13 {
                assert_eq!(matched, matches!(n, 3..=5 | 14 | 17), "file {n}");
            }
        }
    }
}

#[test]
fn rejects_a_sustained_tone_and_checks_all_sensitivities() {
    let mut d = Detector::new();
    let tone = std::array::from_fn(|i| if i % 16 < 8 { 2048 } else { -2048 });
    for frame in std::iter::repeat_n(tone, 50).chain(std::iter::repeat_n([0; SAMPLES], 30)) {
        assert!(d.push(&frame).is_none());
    }
    let input = [pattern(8, false), pattern(9, false), pattern(10, false)].concat();
    let events = replay(&input, Mode::Train, &[]);
    let Some(Event::Trained(profile)) = events.last() else {
        panic!("no profile")
    };
    for s in Sensitivity::ALL {
        assert!(detect::matcher(profile, *s)(&profile[0]));
        assert!(
            !replay_with(&pattern(9, true), Mode::Game, profile, *s)
                .iter()
                .any(|e| matches!(e, Event::Trigger))
        );
    }
}
