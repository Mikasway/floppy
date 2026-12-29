//! The mechanical clicks of the buttons, made here from nothing: a small keyboard switch, whose
//! snap is a burst of noise and whose body is a tone that dies at once.

use slot_input::Btn;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Click {
    /// The cross and the shoulder buttons.
    Move,
    /// A and the other buttons that do something.
    Press,
    /// B: the way back, the lowest of the three.
    Back,
}

impl Click {
    /// The click of a button, none for the ones that change the sound itself.
    pub fn of(btn: Btn) -> Option<Click> {
        match btn {
            Btn::Up | Btn::Down | Btn::Left | Btn::Right | Btn::L1 | Btn::R1 | Btn::L2 | Btn::R2 => {
                Some(Click::Move)
            }
            Btn::A | Btn::X | Btn::Y | Btn::Start | Btn::Select => Some(Click::Press),
            Btn::B => Some(Click::Back),
            _ => None,
        }
    }

    /// In stereo, as `Sfx::render`.
    pub fn render(self, sample_rate: u32) -> Vec<i16> {
        // The body's tone in Hz, how long it rings in seconds, and the peak.
        let (tone, ring, peak) = match self {
            Click::Move => (1900.0, 0.004, 0.22),
            Click::Press => (1300.0, 0.007, 0.32),
            Click::Back => (850.0, 0.008, 0.32),
        };
        let rate = sample_rate as f32;
        let frames = (rate * ring * 8.0) as usize;
        let mut noise = 0x2545_f491_u32;
        let mut out = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f32 / rate;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
            // A quarter of a millisecond to rise and a straight end, for no step at either side.
            let rise = (t / 0.000_25).min(1.0);
            let fall = 1.0 - i as f32 / frames as f32;
            let snap = hiss * (-t / 0.000_8).exp() * 0.5;
            let body = (std::f32::consts::TAU * tone * t).sin() * (-t / ring).exp() * 0.5;
            let s = ((snap + body) * rise * fall * peak * f32::from(i16::MAX)) as i16;
            out.extend([s, s]);
        }
        out
    }
}
