//! The one place a phone can take, and what the phone in it presses. One number holds all of it:
//! the game reads it without ever waiting for the network.

use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};

/// A phone not heard for this long presses nothing.
pub(super) const RELEASE_MS: u32 = 350;
/// Not heard for this long, it has left: another may sit down.
pub(super) const GONE_MS: u32 = 2_000;

const UP_DOWN: u16 = 0b0011_0000;
const LEFT_RIGHT: u16 = 0b1100_0000;

/// Who sits (0 for nobody), when it was last heard, what it presses.
#[derive(Default)]
pub(super) struct Seat {
    now: AtomicU64,
    /// Pressed since the game last looked: a tap shorter than a frame still counts.
    tapped: AtomicU16,
}

fn pack(who: u16, heard: u32, mask: u16) -> u64 {
    u64::from(who) << 48 | u64::from(heard) << 16 | u64::from(mask)
}

fn unpack(seat: u64) -> (u16, u32, u16) {
    ((seat >> 48) as u16, (seat >> 16) as u32, seat as u16)
}

impl Seat {
    fn change(&self, to: impl Fn(u16, u32, u16) -> Option<u64>) -> bool {
        let step = |seat| {
            let (who, heard, mask) = unpack(seat);
            to(who, heard, mask)
        };
        self.now.fetch_update(Ordering::SeqCst, Ordering::SeqCst, step).is_ok()
    }

    /// Sits `who` down at `now`. False while another is there.
    pub(super) fn take(&self, who: u16, now: u32) -> bool {
        self.change(|there, heard, _| {
            let free = there == 0 || now.saturating_sub(heard) >= GONE_MS;
            free.then(|| pack(who, now, 0))
        })
    }

    /// False once the place is no longer `who`'s.
    pub(super) fn press(&self, who: u16, mask: u16, now: u32) -> bool {
        // No real cross goes two opposite ways, and some games break on it.
        let mask = [UP_DOWN, LEFT_RIGHT]
            .into_iter()
            .fold(mask, |m, both| if m & both == both { m & !both } else { m });
        let still = self.change(|there, _, _| (there == who).then(|| pack(who, now, mask)));
        if still {
            self.tapped.fetch_or(mask, Ordering::SeqCst);
        }
        still
    }

    pub(super) fn leave(&self, who: u16) {
        self.change(|there, _, _| (there == who).then_some(0));
    }

    /// What the phone presses, for the next frame: `None` without one.
    pub(super) fn pressed(&self, now: u32) -> Option<u16> {
        let (who, heard, mask) = unpack(self.now.load(Ordering::SeqCst));
        let tapped = self.tapped.swap(0, Ordering::SeqCst);
        let quiet = now.saturating_sub(heard);
        if who == 0 || quiet >= GONE_MS {
            return None;
        }
        // A tap the other way since the last frame gives way to what is held now.
        let mut all = mask | tapped;
        for both in [UP_DOWN, LEFT_RIGHT] {
            if all & both == both {
                all = all & !both | mask & both;
            }
        }
        Some(if quiet >= RELEASE_MS { 0 } else { all })
    }

    pub(super) fn taken(&self, now: u32) -> bool {
        let (who, heard, _) = unpack(self.now.load(Ordering::SeqCst));
        who != 0 && now.saturating_sub(heard) < GONE_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_phone_lets_go_of_everything_before_half_a_second() {
        let seat = Seat::default();
        assert!(seat.take(1, 0) && seat.press(1, 0x101, 1000));
        assert_eq!(seat.pressed(1000 + RELEASE_MS - 1), Some(0x101));
        assert_eq!(seat.pressed(1000 + RELEASE_MS), Some(0), "held by a silent phone");
        const { assert!(RELEASE_MS < 450) };
        assert_eq!(seat.pressed(1000 + GONE_MS), None);
    }

    #[test]
    fn one_phone_at_a_time_and_the_next_when_it_has_left() {
        let seat = Seat::default();
        assert!(seat.take(1, 0));
        assert!(!seat.take(2, GONE_MS - 1), "two phones");
        assert!(seat.take(2, GONE_MS));
        assert!(!seat.press(1, 1, GONE_MS), "the first one still plays");
        seat.leave(1);
        assert!(seat.taken(GONE_MS), "the first one put the second out");
        seat.leave(2);
        assert_eq!(seat.pressed(GONE_MS), None);
        assert!(seat.take(3, GONE_MS));
    }

    #[test]
    fn a_tap_between_two_frames_is_seen_once() {
        let seat = Seat::default();
        seat.take(1, 0);
        seat.press(1, 0x100, 5);
        seat.press(1, 0, 9);
        assert_eq!((seat.pressed(16), seat.pressed(32)), (Some(0x100), Some(0)));
    }

    #[test]
    fn opposite_ways_never_reach_the_game() {
        let seat = Seat::default();
        seat.take(1, 0);
        seat.press(1, 0xf1, 1);
        assert_eq!(seat.pressed(2), Some(1));
        seat.press(1, 0x40, 3);
        seat.press(1, 0x80, 4);
        assert_eq!(seat.pressed(5), Some(0x80), "left tapped, then right held");
    }
}
