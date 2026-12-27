//! How loud the music is from its lows to its highs, for the player's bars: worked out from the
//! very sound given to the ring, before its volume.

use std::f32::consts::PI;

/// From the lows to the highs, each as wide to the ear as the next.
pub const BANDS: usize = 18;
/// The height of a full bar.
pub const FULL: u8 = 8;

pub type Bars = [u8; BANDS];

/// The sound looked at each time: 43 ms at 48 kHz, enough to part the lows.
const WINDOW: usize = 2048;
const LOW_HZ: f32 = 60.0;
const HIGH_HZ: f32 = 14_000.0;
/// What each square of a bar stands for, and what music loses from one band to the next.
const DB: f32 = 6.0;
const TILT_DB: f32 = 0.7;
/// Squares a bar comes down by in a second.
const FALL: f32 = 12.0;

pub struct Levels {
    hz: f32,
    /// The last of the sound, both sides in one, as a ring.
    last: Vec<f32>,
    at: usize,
    /// The window's shape, and the turns of the transform.
    shape: Vec<f32>,
    turns: Vec<(f32, f32)>,
    up: [f32; BANDS],
}

impl Levels {
    pub fn new(hz: u32) -> Levels {
        let turn = |i: usize| 2.0 * PI * i as f32 / WINDOW as f32;
        Levels {
            hz: hz.max(1) as f32,
            last: vec![0.0; WINDOW],
            at: 0,
            shape: (0..WINDOW).map(|i| 0.5 - 0.5 * turn(i).cos()).collect(),
            turns: (0..WINDOW / 2).map(|i| (turn(i).cos(), -turn(i).sin())).collect(),
            up: [0.0; BANDS],
        }
    }

    /// The bars once `sound` is heard, left and right one after the other.
    pub fn hear(&mut self, sound: &[i16]) -> Bars {
        for frame in sound.chunks_exact(2) {
            self.last[self.at] = (f32::from(frame[0]) + f32::from(frame[1])) / 65_536.0;
            self.at = (self.at + 1) % WINDOW;
        }
        let down = FALL * (sound.len() / 2) as f32 / self.hz;
        let powers = self.powers();
        // A sine as loud as can be, shaped by the window, over the few steps it spreads on.
        let full = 1.5 * (WINDOW as f32 / 4.0).powi(2);
        let step = self.hz / WINDOW as f32;
        let edge = |i: usize| {
            let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f32 / BANDS as f32);
            ((hz / step) as usize).min(powers.len())
        };
        for (i, up) in self.up.iter_mut().enumerate() {
            let from = edge(i);
            let to = edge(i + 1).max(from + 1).min(powers.len());
            let power: f32 = powers[from.min(to)..to].iter().sum();
            let db = 10.0 * (power / full).max(1e-12).log10() + TILT_DB * i as f32;
            let now = (f32::from(FULL) + db / DB).clamp(0.0, f32::from(FULL));
            *up = now.max(*up - down);
        }
        self.up.map(|up| up.round() as u8)
    }

    /// The power at each step from nothing to half the rate.
    fn powers(&self) -> Vec<f32> {
        let bits = WINDOW.trailing_zeros();
        let mut wave = vec![(0.0f32, 0.0f32); WINDOW];
        for i in 0..WINDOW {
            let to = i.reverse_bits() >> (usize::BITS - bits);
            wave[to].0 = self.last[(self.at + i) % WINDOW] * self.shape[i];
        }
        let mut half = 1;
        while half < WINDOW {
            for start in (0..WINDOW).step_by(2 * half) {
                for i in 0..half {
                    let (c, s) = self.turns[i * (WINDOW / 2 / half)];
                    let (a, b) = (wave[start + i], wave[start + i + half]);
                    let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    wave[start + i] = (a.0 + b.0, a.1 + b.1);
                    wave[start + i + half] = (a.0 - b.0, a.1 - b.1);
                }
            }
            half *= 2;
        }
        wave[..WINDOW / 2].iter().map(|(re, im)| re * re + im * im).collect()
    }
}
