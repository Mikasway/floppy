//! The analog sticks as a PlayStation game reads them.
//!
//! The kernel reports each axis in its own range; the core wants -32768..32767 with the rest
//! position at 0. Each axis's range is asked of the kernel once, when its device opens, and a
//! small dead zone around the centre keeps a stick at rest from drifting the camera.

use std::fs::File;

use super::evdev::{Keymap, ABS_X, ABS_Y};

/// The right stick, on the BaseOS devices that have one (RG35XXH, RG40XXH).
const ABS_RSX: u16 = 0x04;
const ABS_RSY: u16 = 0x05;
const DEAD: i32 = 2600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    min: i32,
    max: i32,
}

impl Range {
    pub fn new(min: i32, max: i32) -> Range {
        Range { min, max }
    }

    /// `raw` on -32768..32767, centred, with the dead zone taken out.
    pub fn scale(self, raw: i32) -> i16 {
        let half = (i64::from(self.max) - i64::from(self.min)) / 2;
        if half <= 0 {
            return 0;
        }
        let centre = (i64::from(self.max) + i64::from(self.min)) / 2;
        let v = ((i64::from(raw) - centre) * 32767 / half).clamp(-32768, 32767) as i32;
        let out = match v {
            v if v.abs() <= DEAD => 0,
            v => (v - v.signum() * DEAD) * 32767 / (32767 - DEAD),
        };
        out.clamp(-32768, 32767) as i16
    }
}

/// Each stick axis one device reports: its code, which slot of the four it fills, its range.
pub struct Axes(Vec<(u16, usize, Range)>);

impl Axes {
    pub fn of(keymap: Keymap, file: &File) -> Axes {
        let [lx, ly] = keymap.stick_axes();
        let mut wanted = vec![(lx, 0), (ly, 1)];
        if keymap == Keymap::BaseOs {
            wanted.extend([(ABS_RSX, 2), (ABS_RSY, 3)]);
        } else {
            debug_assert_eq!([lx, ly], [ABS_X, ABS_Y]);
        }
        Axes(
            wanted
                .into_iter()
                .filter_map(|(code, slot)| range_of(file, code).map(|r| (code, slot, r)))
                .filter(|(_, _, r)| r.max > r.min)
                .collect(),
        )
    }

    pub fn from(axes: Vec<(u16, usize, Range)>) -> Axes {
        Axes(axes)
    }

    pub fn feed(&self, code: u16, raw: i32, into: &std::sync::atomic::AtomicU64) {
        let Some(&(_, slot, range)) = self.0.iter().find(|(c, _, _)| *c == code) else {
            return;
        };
        let v = u64::from(range.scale(raw) as u16) << (16 * slot);
        let mask = !(0xffffu64 << (16 * slot));
        let _ = into.fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |p| Some((p & mask) | v),
        );
    }
}

pub fn unpack(packed: u64) -> [i16; 4] {
    std::array::from_fn(|i| (packed >> (16 * i)) as u16 as i16)
}

#[cfg(target_os = "linux")]
pub(super) fn range_of(file: &File, code: u16) -> Option<Range> {
    use std::os::fd::AsRawFd;
    // EVIOCGABS(code): _IOR('E', 0x40 + code, struct input_absinfo), six i32s.
    let request = (2u64 << 30) | (24u64 << 16) | (u64::from(b'E') << 8) | (0x40 + u64::from(code));
    let mut info = [0i32; 6];
    let ok = unsafe { libc::ioctl(file.as_raw_fd(), request as _, info.as_mut_ptr()) };
    (ok == 0).then(|| Range::new(info[1], info[2]))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn range_of(_file: &File, _code: u16) -> Option<Range> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_reads_centred_with_its_rest_taken_out() {
        let r = Range::new(0, 4095);
        assert_eq!(r.scale(2047), 0);
        assert_eq!(r.scale(2100), 0, "a stick at rest drifted");
        assert_eq!(r.scale(4095), 32767);
        assert_eq!(r.scale(0), -32767);
        let s = Range::new(-32768, 32767);
        assert_eq!(s.scale(32767), 32767);
        assert!(s.scale(16000) > 12000);
    }

    #[test]
    fn each_axis_fills_its_own_slot() {
        let axes = Axes::from(vec![(2, 0, Range::new(-100, 100)), (5, 3, Range::new(-100, 100))]);
        let packed = std::sync::atomic::AtomicU64::new(0);
        axes.feed(2, 100, &packed);
        axes.feed(5, -100, &packed);
        axes.feed(9, 100, &packed);
        assert_eq!(unpack(packed.into_inner()), [32767, 0, 0, -32767]);
    }
}
