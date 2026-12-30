//! Whether two consoles that run one machine still run the same one: every so often each takes a
//! print of its memory at the same frame, the joiner sends its own and the host compares. The
//! first difference is mended with the host's state, the second ends the link.

use crate::cable::MASK_WINDOW;

const KIND_PRINT: u8 = 4;
const KIND_RESTART: u8 = 5;
const KIND_SPLIT: u8 = 6;

/// Frames between two prints: two seconds.
pub const EVERY: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Same,
    /// The host sends its state again, and both go on from this frame.
    Restart(u64),
    /// They differ again: the link ends.
    Split,
}

/// What a packet of these says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Print(u64, u32),
    Restart(u64),
    Split,
}

fn framed(kind: u8, frame: u64) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(&frame.to_le_bytes());
    out
}

pub fn print_packet(frame: u64, print: u32) -> Vec<u8> {
    let mut out = framed(KIND_PRINT, frame);
    out.extend_from_slice(&print.to_le_bytes());
    out
}

pub fn restart_packet(frame: u64) -> Vec<u8> {
    framed(KIND_RESTART, frame)
}

pub fn split_packet() -> Vec<u8> {
    vec![KIND_SPLIT]
}

pub fn read(buf: &[u8]) -> Option<Said> {
    let frame = || Some(u64::from_le_bytes(buf.get(1..9)?.try_into().ok()?));
    match (*buf.first()?, buf.len()) {
        (KIND_PRINT, 13) => Some(Said::Print(
            frame()?,
            u32::from_le_bytes(buf[9..].try_into().ok()?),
        )),
        (KIND_RESTART, 9) => Some(Said::Restart(frame()?)),
        (KIND_SPLIT, 1) => Some(Said::Split),
        _ => None,
    }
}

/// One side's prints, and whether its one restart is spent.
#[derive(Default)]
pub struct SameMachine {
    mine: Option<(u64, u32)>,
    theirs: Option<(u64, u32)>,
    restarted: bool,
    split: bool,
}

impl SameMachine {
    pub fn due(frame: u64) -> bool {
        frame.is_multiple_of(EVERY)
    }

    pub fn mine(&mut self, frame: u64, print: u32) {
        self.mine = Some((frame, print));
    }

    pub fn theirs(&mut self, frame: u64, print: u32) {
        self.theirs = Some((frame, print));
    }

    /// Whether a restart at `to` is one the host may ask for, `now` being the frame here. Only
    /// one is taken.
    pub fn takes_restart(&mut self, to: u64, now: u64) -> bool {
        let near = to > now && to - now <= 2 * MASK_WINDOW;
        near && !std::mem::replace(&mut self.restarted, true)
    }

    pub fn split(&mut self) {
        self.split = true;
    }

    /// Asked by the host, `now` being its frame. A restart lands past every frame a mask still on
    /// its way can be for, so none is taken for one of after it.
    pub fn verdict(&mut self, now: u64) -> Verdict {
        if self.split {
            return Verdict::Split;
        }
        let (Some(mine), Some(theirs)) = (self.mine, self.theirs) else {
            return Verdict::Same;
        };
        if mine.0 != theirs.0 {
            return Verdict::Same;
        }
        (self.mine, self.theirs) = (None, None);
        if mine.1 == theirs.1 {
            return Verdict::Same;
        }
        if self.restarted {
            self.split = true;
            return Verdict::Split;
        }
        self.restarted = true;
        Verdict::Restart(now + MASK_WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_read_back_and_nothing_else_does() {
        assert_eq!(read(&print_packet(240, 7)), Some(Said::Print(240, 7)));
        assert_eq!(read(&restart_packet(9)), Some(Said::Restart(9)));
        assert_eq!(read(&split_packet()), Some(Said::Split));
        assert_eq!(read(&print_packet(240, 7)[..12]), None);
        assert_eq!(read(&crate::cable::ready_packet()), None);
        assert_eq!(read(&[]), None);
    }

    #[test]
    fn the_first_difference_restarts_and_the_second_splits() {
        let mut m = SameMachine::default();
        m.mine(120, 1);
        assert_eq!(m.verdict(121), Verdict::Same, "judged before the other side spoke");
        m.theirs(120, 1);
        assert_eq!(m.verdict(121), Verdict::Same);
        m.mine(240, 1);
        m.theirs(240, 2);
        assert_eq!(m.verdict(242), Verdict::Restart(242 + MASK_WINDOW));
        m.mine(960, 1);
        m.theirs(840, 2);
        assert_eq!(m.verdict(962), Verdict::Same, "prints of two frames were compared");
        m.theirs(960, 2);
        assert_eq!(m.verdict(962), Verdict::Split);
    }

    #[test]
    fn a_restart_is_taken_once_and_never_far_or_back() {
        let mut m = SameMachine::default();
        assert!(!m.takes_restart(u64::MAX, 100));
        assert!(!m.takes_restart(100, 100));
        assert!(m.takes_restart(100 + MASK_WINDOW, 97));
        assert!(!m.takes_restart(1300, 800));
    }
}
