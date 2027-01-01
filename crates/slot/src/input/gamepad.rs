//! A gamepad plugged into the console: which input nodes are one, and what its events press.
//!
//! What it says of itself is not trusted: unknown codes are dropped, axes are read within the
//! range the kernel gives, and opposite directions cancel out.

use std::path::Path;

use slot_retro::ButtonMask;

use super::evdev::{has_bit, Ev, ABS_HAT0X, ABS_HAT0Y, ABS_X, ABS_Y, EV_ABS, EV_KEY, EV_SYN};
use super::sticks::Range;

pub const BTN_JOYSTICK: u16 = 0x120;
pub const BTN_SOUTH: u16 = 0x130;
const BTN_MOUSE: u16 = 0x110;
const KEY_A: u16 = 30;
const SYN_DROPPED: u16 = 3;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RZ: u16 = 0x05;

const BUS_USB: &str = "0003";
const BUS_BLUETOOTH: &str = "0005";

/// How far a stick goes before it is a direction, on -32768..32767.
const TILT: i16 = 16000;

/// Whether the node at `device` (`/sys/class/input/eventN/device`) came by USB or Bluetooth.
pub fn external(device: &Path) -> bool {
    std::fs::read_to_string(device.join("id/bustype"))
        .is_ok_and(|bus| matches!(bus.trim(), BUS_USB | BUS_BLUETOOTH))
}

/// A gamepad by its capabilities. A keyboard, a mouse and a headset's buttons are not.
pub fn is_gamepad(device: &Path) -> bool {
    let cap = |file: &str| {
        std::fs::read_to_string(device.join("capabilities").join(file)).unwrap_or_default()
    };
    let keys = cap("key");
    if has_bit(&keys, KEY_A) || has_bit(&keys, BTN_MOUSE) {
        return false;
    }
    has_bit(&keys, BTN_SOUTH) || (has_bit(&keys, BTN_JOYSTICK) && has_bit(&cap("abs"), ABS_X))
}

/// Xbox pads: their driver names the left and top buttons the other way round, and gives the
/// triggers as axes.
pub fn is_xpad(device: &Path) -> bool {
    std::fs::read_link(device.join("device/driver"))
        .is_ok_and(|driver| driver.file_name().is_some_and(|name| name == "xpad"))
}

/// The buttons by their place on the pad, as libretro's: B at the bottom, A on the right.
fn button(code: u16, xpad: bool) -> u16 {
    match code {
        0x130 => ButtonMask::B,
        0x131 => ButtonMask::A,
        0x133 if xpad => ButtonMask::Y,
        0x134 if xpad => ButtonMask::X,
        0x133 => ButtonMask::X,
        0x134 => ButtonMask::Y,
        0x136 => ButtonMask::L,
        0x137 => ButtonMask::R,
        0x138 => ButtonMask::L2,
        0x139 => ButtonMask::R2,
        0x13a => ButtonMask::SELECT,
        0x13b => ButtonMask::START,
        0x13c => crate::second_pad::GUIDE,
        0x220 => ButtonMask::UP,
        0x221 => ButtonMask::DOWN,
        0x222 => ButtonMask::LEFT,
        0x223 => ButtonMask::RIGHT,
        // The plain USB pads with no driver of their own: numbered buttons, in this usual order.
        0x120 => ButtonMask::X,
        0x121 => ButtonMask::A,
        0x122 => ButtonMask::B,
        0x123 => ButtonMask::Y,
        0x124 => ButtonMask::L,
        0x125 => ButtonMask::R,
        0x126 => ButtonMask::L2,
        0x127 => ButtonMask::R2,
        0x128 => ButtonMask::SELECT,
        0x129 => ButtonMask::START,
        _ => 0,
    }
}

const ACROSS: u16 = ButtonMask::LEFT | ButtonMask::RIGHT;
const ALONG: u16 = ButtonMask::UP | ButtonMask::DOWN;

fn way(at: i32, back: u16, on: u16) -> u16 {
    match at.signum() {
        -1 => back,
        1 => on,
        _ => 0,
    }
}

/// What one gamepad holds down.
#[derive(Default)]
pub struct Gamepad {
    xpad: bool,
    ranges: Vec<(u16, Range)>,
    keys: u16,
    hat: u16,
    stick: u16,
    pulled: u16,
}

impl Gamepad {
    pub fn new(xpad: bool, ranges: Vec<(u16, Range)>) -> Gamepad {
        Gamepad {
            xpad,
            ranges,
            ..Gamepad::default()
        }
    }

    pub fn feed(&mut self, ev: Ev) {
        match ev.kind {
            EV_KEY => {
                let bit = button(ev.code, self.xpad);
                match ev.value {
                    0 => self.keys &= !bit,
                    1 => self.keys |= bit,
                    _ => {}
                }
            }
            EV_ABS => self.axis(ev.code, ev.value),
            // Events were lost, releases maybe among them.
            EV_SYN if ev.code == SYN_DROPPED => {
                (self.keys, self.hat, self.stick, self.pulled) = (0, 0, 0, 0);
            }
            _ => {}
        }
    }

    fn axis(&mut self, code: u16, value: i32) {
        let set = |held: &mut u16, of: u16, now: u16| *held = (*held & !of) | now;
        match code {
            ABS_HAT0X => {
                return set(&mut self.hat, ACROSS, way(value, ButtonMask::LEFT, ButtonMask::RIGHT));
            }
            ABS_HAT0Y => {
                return set(&mut self.hat, ALONG, way(value, ButtonMask::UP, ButtonMask::DOWN));
            }
            _ => {}
        }
        let Some((_, range)) = self.ranges.iter().find(|(c, _)| *c == code) else {
            return;
        };
        let at = range.scale(value);
        let tilt = i32::from(at > TILT) - i32::from(at < -TILT);
        match code {
            ABS_X => set(&mut self.stick, ACROSS, way(tilt, ButtonMask::LEFT, ButtonMask::RIGHT)),
            ABS_Y => set(&mut self.stick, ALONG, way(tilt, ButtonMask::UP, ButtonMask::DOWN)),
            ABS_Z if self.xpad => set(&mut self.pulled, ButtonMask::L2, way(i32::from(at > 0), 0, ButtonMask::L2)),
            ABS_RZ if self.xpad => set(&mut self.pulled, ButtonMask::R2, way(i32::from(at > 0), 0, ButtonMask::R2)),
            _ => {}
        }
    }

    pub fn mask(&self) -> ButtonMask {
        let mut held = self.keys | self.hat | self.stick | self.pulled;
        for both in [ACROSS, ALONG] {
            if held & both == both {
                held &= !both;
            }
        }
        ButtonMask(held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::evdev::{decode, EVENT_BYTES};

    /// The bytes the kernel gives, through the decoder the console reads with.
    fn feed(pad: &mut Gamepad, kind: u16, code: u16, value: i32) -> u16 {
        let mut bytes = [0u8; EVENT_BYTES];
        bytes[16..18].copy_from_slice(&kind.to_le_bytes());
        bytes[18..20].copy_from_slice(&code.to_le_bytes());
        bytes[20..].copy_from_slice(&value.to_le_bytes());
        pad.feed(decode(&bytes).unwrap());
        pad.mask().0
    }

    fn plain() -> Gamepad {
        Gamepad::new(false, vec![(ABS_X, Range::new(0, 255)), (ABS_Y, Range::new(0, 255))])
    }

    #[test]
    fn buttons_press_and_release_by_their_place() {
        let mut p = plain();
        assert_eq!(feed(&mut p, EV_KEY, 0x130, 1), ButtonMask::B);
        assert_eq!(feed(&mut p, EV_KEY, 0x131, 1), ButtonMask::B | ButtonMask::A);
        assert_eq!(feed(&mut p, EV_KEY, 0x130, 2), ButtonMask::B | ButtonMask::A, "a repeat");
        assert_eq!(feed(&mut p, EV_KEY, 0x130, 0), ButtonMask::A);
        assert_eq!(feed(&mut p, EV_KEY, 0x131, 0), 0);
        assert_eq!(feed(&mut p, EV_KEY, 0x129, 1), ButtonMask::START, "a numbered button");
    }

    #[test]
    fn an_xbox_pad_has_its_own_left_top_and_triggers() {
        let mut x = Gamepad::new(true, vec![(ABS_Z, Range::new(0, 1023))]);
        assert_eq!(feed(&mut x, EV_KEY, 0x133, 1), ButtonMask::Y);
        assert_eq!(feed(&mut plain(), EV_KEY, 0x133, 1), ButtonMask::X);
        assert_eq!(feed(&mut x, EV_ABS, ABS_Z, 1000), ButtonMask::Y | ButtonMask::L2);
        assert_eq!(feed(&mut x, EV_ABS, ABS_Z, 0), ButtonMask::Y);
    }

    #[test]
    fn the_cross_and_the_stick_both_steer_and_opposites_cancel() {
        let mut p = plain();
        assert_eq!(feed(&mut p, EV_ABS, ABS_X, 0), ButtonMask::LEFT);
        assert_eq!(feed(&mut p, EV_ABS, ABS_HAT0X, 1), 0, "left and right at once");
        assert_eq!(feed(&mut p, EV_ABS, ABS_X, 127), ButtonMask::RIGHT);
        assert_eq!(feed(&mut p, EV_ABS, ABS_HAT0X, 0), 0);
        assert_eq!(feed(&mut p, EV_ABS, ABS_HAT0Y, -1), ButtonMask::UP);
        assert_eq!(feed(&mut p, EV_ABS, ABS_HAT0Y, 0), 0);
        assert_eq!(feed(&mut p, EV_ABS, ABS_Y, 255), ButtonMask::DOWN);
    }

    #[test]
    fn whatever_it_announces_nothing_breaks_or_presses_by_mistake() {
        for (min, max) in [(0, 0), (5, -5), (i32::MIN, i32::MAX), (i32::MAX, i32::MIN)] {
            let mut p = Gamepad::new(true, vec![(ABS_X, Range::new(min, max)), (ABS_Z, Range::new(min, max))]);
            for value in [i32::MIN, -1, 0, 1, i32::MAX] {
                for code in [ABS_X, ABS_Z, ABS_HAT0X, ABS_HAT0Y, 0xffff] {
                    feed(&mut p, EV_ABS, code, value);
                }
            }
        }
        let mut p = plain();
        for code in (0..0x120).chain(0x12a..0x130).chain(0x224..0x2ff).chain([0xffff]) {
            assert_eq!(feed(&mut p, EV_KEY, code, 1), 0, "{code:#x} pressed something");
        }
        assert_eq!(feed(&mut p, EV_ABS, ABS_Z, 255), 0, "a stick taken for a trigger");
    }

    #[test]
    fn lost_events_let_everything_go() {
        let mut p = plain();
        feed(&mut p, EV_KEY, 0x130, 1);
        feed(&mut p, EV_ABS, ABS_HAT0Y, -1);
        assert_eq!(feed(&mut p, EV_SYN, SYN_DROPPED, 0), 0);
    }
}
