//! Speaker-trained phrase matching. No vocabulary, transcription or raw audio storage.
//! One frame is 20 ms of 16 kHz mono PCM. Only voiced frames reach the filter bank.
use std::f32::consts::PI;

pub const SAMPLES: usize = 320;
const BANDS: usize = 20;
const BINS: usize = 64;
const MIN: usize = 22;
const MAX: usize = 130;
const GAP: usize = 24;
pub type Frame = [i8; 12];
pub type Phrase = Vec<Frame>;

pub struct Detector {
    noise: f32,
    silence: usize,
    span: usize,
    speech: Phrase,
    window: [f32; SAMPLES],
    filters: [(f32, usize, f32); BINS],
    cosine: [[f32; BANDS]; 12],
}

impl Detector {
    pub fn new() -> Self {
        Self {
            noise: 28.,
            silence: 0,
            span: 0,
            speech: Vec::new(),
            window: std::array::from_fn(|i| {
                0.5 - 0.5 * (2. * PI * i as f32 / SAMPLES as f32).cos()
            }),
            filters: std::array::from_fn(|i| {
                let hz = (i + 1) as f32 * 100.;
                let band = (1. + hz / 700.).ln() * (BANDS - 1) as f32 / (1. + 6500f32 / 700.).ln();
                (
                    2. * (2. * PI * hz / 16000.).cos(),
                    band as usize,
                    band.fract(),
                )
            }),
            cosine: std::array::from_fn(|n| {
                std::array::from_fn(|i| {
                    (PI * (n + 1) as f32 * (i as f32 + 0.5) / BANDS as f32).cos()
                })
            }),
        }
    }

    pub fn push(&mut self, samples: &[i16; SAMPLES]) -> Option<Phrase> {
        let rms =
            (samples.iter().map(|&s| f32::from(s).powi(2)).sum::<f32>() / SAMPLES as f32).sqrt();
        let voiced = rms > (self.noise * if self.span == 0 { 3.2 } else { 2. }).max(110.);
        if voiced {
            self.silence = 0;
            self.span += 1;
            if self.span <= MAX {
                let f = self.features(samples);
                self.speech.push(f);
            } else {
                // A long conversation must end before a new command can start.
                self.noise += (rms.min(1200.) - self.noise) * 0.02;
            }
        } else {
            if self.span == 0 {
                self.noise += (rms - self.noise) * 0.05;
                return None;
            }
            self.silence += 1;
            self.span += 1;
            if self.silence >= GAP {
                let length = self.span - self.silence;
                self.span = 0;
                let mut phrase = std::mem::take(&mut self.speech);
                if length <= MAX && phrase.len() >= MIN {
                    // Center each coefficient to reduce microphone coloration.
                    for k in 0..12 {
                        let mean = phrase.iter().map(|f| i32::from(f[k])).sum::<i32>()
                            / phrase.len() as i32;
                        for f in &mut phrase {
                            f[k] = f[k].saturating_sub(mean as i8);
                        }
                    }
                    // A steady tone carries no useful speech pattern.
                    if phrase
                        .iter()
                        .filter(|frame| frame.iter().any(|x| x.unsigned_abs() >= 4))
                        .count()
                        >= MIN / 2
                    {
                        return Some(phrase);
                    }
                }
            }
        }
        None
    }

    fn features(&self, pcm: &[i16; SAMPLES]) -> Frame {
        let mut signal = [0.; SAMPLES];
        let mut last = 0.;
        for (i, &sample) in pcm.iter().enumerate() {
            let value = f32::from(sample);
            signal[i] = (value - 0.95 * last) * self.window[i];
            last = value;
        }
        let mut energy = [0f32; BANDS];
        // Goertzel filters with triangular weights on a mel frequency scale.
        for &(coeff, index, fraction) in &self.filters {
            let (mut prev, mut older) = (0., 0.);
            for &sample in &signal {
                let next = sample + coeff * prev - older;
                older = prev;
                prev = next;
            }
            let power = prev * prev + older * older - coeff * prev * older;
            energy[index] += power * (1. - fraction);
            energy[index + 1] += power * fraction;
        }
        let floor = energy.iter().copied().fold(0., f32::max) * 0.0001 + 1.;
        let log = energy.map(|e| (e + floor).ln());
        self.cosine.map(|row| {
            let sum = row.iter().zip(log).map(|(x, y)| x * y).sum::<f32>();
            (sum * 2.).round().clamp(-100., 100.) as i8
        })
    }
}

// Banded dynamic time warping tolerates variations in the speaker's pace.
// Two rows keep the working set independent of the number of templates.
pub fn distance(a: &[Frame], b: &[Frame]) -> f32 {
    let (n, m) = (a.len(), b.len());
    if !(MIN..=MAX).contains(&n) || !(MIN..=MAX).contains(&m) || n.min(m) * 3 < n.max(m) * 2 {
        return f32::INFINITY;
    }
    let mut prev = [f32::INFINITY; MAX + 1];
    let mut row = prev;
    prev[0] = 0.;
    let norm = |f: &Frame| {
        f.iter()
            .map(|&x| f32::from(x).powi(2))
            .sum::<f32>()
            .max(1.)
            .sqrt()
    };
    let mut norms = [0.; MAX];
    for (j, f) in b.iter().enumerate() {
        norms[j] = norm(f);
    }
    for (i, x) in a.iter().enumerate() {
        let nx = norm(x);
        row.fill(f32::INFINITY);
        let mid = i * m / n;
        let width = m / 5;
        for j in mid.saturating_sub(width)..(mid + width + 1).min(m) {
            let dot = x
                .iter()
                .zip(b[j])
                .map(|(&l, r)| i32::from(l) * i32::from(r))
                .sum::<i32>() as f32;
            let cost = 1. - dot / (nx * norms[j]);
            row[j + 1] = (prev[j] + 2. * cost).min(row[j].min(prev[j + 1]) + cost + 0.09);
        }
        std::mem::swap(&mut row, &mut prev);
    }
    prev[m] / (n + m) as f32
}

pub const REPEATS: usize = 3;

pub fn valid(profile: &[Phrase]) -> bool {
    profile.len() == REPEATS && profile.iter().all(|p| (MIN..=MAX).contains(&p.len()))
}

pub fn consistent(p: &[Phrase]) -> bool {
    valid(p) && (0..REPEATS).all(|i| distance(&p[i], &p[(i + 1) % REPEATS]) < 0.34)
}

use crate::config::Sensitivity;
// Calibrate once per listening session. A save needs at least two matches.
pub fn matcher(profile: &[Phrase], sensitivity: Sensitivity) -> impl Fn(&[Frame]) -> bool + '_ {
    let spread = if valid(profile) {
        (0..REPEATS)
            .map(|i| distance(&profile[i], &profile[(i + 1) % REPEATS]))
            .fold(0., f32::max)
    } else {
        f32::INFINITY
    };
    let limit = match sensitivity {
        Sensitivity::Strict => (spread * 1.09).clamp(0.082, 0.255),
        Sensitivity::Balanced => (spread * 1.24).clamp(0.096, 0.35),
        Sensitivity::Relaxed => (spread * 1.36).clamp(0.11, 0.375),
    };
    move |phrase| {
        if !spread.is_finite() {
            return false;
        }
        let mut scores: [f32; REPEATS] = std::array::from_fn(|i| distance(&profile[i], phrase));
        scores.sort_by(f32::total_cmp);
        scores[1] < limit && (sensitivity != Sensitivity::Strict || scores[2] < limit * 1.25)
    }
}
