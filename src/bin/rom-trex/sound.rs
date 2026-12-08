//! Sound effects: the three sounds of the original game, synthesised.
//!
//! The audio register selects a 256 sample bank. Every frame the current bank is queued and
//! advanced through a "next bank" table (0 = silence), so a sound is a chain of banks.

const SAMPLE_RATE: f64 = 15360.0; // 256 samples per frame at 60 frames per second

#[derive(Default)]
struct Synth {
    samples: Vec<i8>,
    phase: f64,
    noise: u32,
}

impl Synth {
    /// Square wave sliding linearly from `f0` to `f1` with a decaying envelope.
    fn tone(&mut self, f0: f64, f1: f64, len: usize, amp: f64, decay: f64) -> &mut Self {
        for i in 0..len {
            let t = i as f64 / len as f64;
            self.phase = (self.phase + (f0 + (f1 - f0) * t) / SAMPLE_RATE).fract();
            let level = amp * (1.0 - decay * t);
            let value = if self.phase < 0.5 { level } else { -level };
            self.samples.push(value as i8);
        }
        self
    }

    fn noise(&mut self, len: usize, amp: f64) -> &mut Self {
        for i in 0..len {
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let level = amp * (1.0 - i as f64 / len as f64);
            let unit = ((self.noise >> 16) & 0xFF) as f64 / 127.5 - 1.0;
            self.samples.push((unit * level) as i8);
        }
        self
    }

    fn silence(&mut self, len: usize) -> &mut Self {
        self.samples.extend(std::iter::repeat_n(0, len));
        self
    }
}

pub struct Sounds {
    pub banks: Vec<[u8; 256]>,
    pub next: [u8; 256],
    pub press: u8,
    pub hit: u8,
    pub score: u8,
}

pub fn sounds() -> Sounds {
    let mut sounds = Sounds {
        banks: vec![[0; 256]],
        next: [0; 256],
        press: 0,
        hit: 0,
        score: 0,
    };

    let mut add = |synth: Synth| -> u8 {
        let first = sounds.banks.len();
        for chunk in synth.samples.chunks(256) {
            let mut bank = [0u8; 256];
            for (dst, &s) in bank.iter_mut().zip(chunk) {
                *dst = s as u8;
            }
            sounds.banks.push(bank);
        }
        let last = sounds.banks.len() - 1;
        assert!(last < 256);
        for n in first..last {
            sounds.next[n] = (n + 1) as u8;
        }
        first as u8
    };

    // Jump: a short rising blip.
    let mut synth = Synth::default();
    synth.tone(520.0, 980.0, 1280, 36.0, 0.6);
    let press = add(synth);

    // Crash: a burst of noise followed by a falling buzz.
    let mut synth = Synth::default();
    synth.noise(512, 48.0).tone(330.0, 90.0, 3072, 40.0, 0.8);
    let hit = add(synth);

    // Every 100 points: two quick beeps.
    let mut synth = Synth::default();
    synth
        .tone(880.0, 880.0, 1024, 34.0, 0.3)
        .silence(256)
        .tone(1320.0, 1320.0, 1792, 34.0, 0.5);
    let score = add(synth);

    sounds.press = press;
    sounds.hit = hit;
    sounds.score = score;
    sounds
}
