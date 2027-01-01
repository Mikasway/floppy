//! RetroArch's "Preemptive Frames", as slot. for Android plays them.
//!
//! The core keeps the state it had at the start of each of the last N real frames. Those N
//! frames all ran with the same buttons. When the buttons change, the core goes back N frames
//! and replays them with the new buttons before running the current one, so the game answers N
//! frames sooner. Nothing is guessed: every picture shown is a real frame, and the rollback only
//! happens when the buttons change.

use slot_retro::RetroCore;

use crate::second_pad::Pads;

/// At most two frames, as Run-Ahead.
pub const MAX_FRAMES: usize = 2;

#[derive(Default)]
pub struct Preempt {
    frames: usize,
    /// Oldest first starting at `head`; the buffers are reused.
    states: [Vec<u8>; MAX_FRAMES],
    head: usize,
    len: usize,
    /// The buttons every frame of the window ran with, before turbo.
    input: Option<u32>,
    /// Set once the core refused a state: the window stays off for this game.
    broken: bool,
}

impl Preempt {
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// A different size starts an empty window.
    pub fn set_frames(&mut self, frames: usize) {
        let frames = if self.broken { 0 } else { frames.min(MAX_FRAMES) };
        if frames != self.frames {
            self.frames = frames;
            self.clear();
        }
    }

    /// Forget the window after any jump in the game's timeline (a state loaded, rewind, reset)
    /// so a rollback never crosses it.
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.input = None;
    }

    /// True when a full window ran with other buttons than `input`.
    pub fn needs_rollback(&self, input: u32) -> bool {
        self.frames > 0 && self.len == self.frames && self.input.is_some_and(|ran| ran != input)
    }

    /// The state at the start of the `k`-th frame of the window, oldest first.
    pub fn state(&self, k: usize) -> &[u8] {
        &self.states[(self.head + k) % self.frames]
    }

    fn state_mut(&mut self, k: usize) -> &mut Vec<u8> {
        &mut self.states[(self.head + k) % self.frames]
    }

    /// The buffer for the state at the start of the frame about to run with `input`, the oldest
    /// frame dropped once the window is full.
    pub fn push(&mut self, input: u32) -> &mut Vec<u8> {
        self.input = Some(input);
        let slot = if self.len < self.frames {
            self.len += 1;
            (self.head + self.len - 1) % self.frames
        } else {
            let oldest = self.head;
            self.head = (self.head + 1) % self.frames;
            oldest
        };
        &mut self.states[slot]
    }

    fn give_up(&mut self, why: &str) {
        eprintln!("slot: preemptive frames off for this game: {why}");
        self.broken = true;
        self.frames = 0;
        self.clear();
    }

    /// Before each real frame that runs with `pads` (before turbo, at turbo phase
    /// `turbo_frame`): replay the window with the new buttons if they changed, then keep the
    /// state this frame starts from. The replayed frames' sound was already heard: it is dropped.
    pub fn before_frame(&mut self, core: &mut dyn RetroCore, pads: Pads, turbo_frame: u32) {
        let n = self.frames;
        if n == 0 {
            return;
        }
        if self.needs_rollback(pads.key()) {
            let first = turbo_frame.wrapping_sub(n as u32);
            if let Err(e) = core.unserialize(self.state(0)) {
                return self.give_up(&e.to_string());
            }
            for k in 0..n {
                if k > 0 {
                    match core.serialize() {
                        Ok(state) => *self.state_mut(k) = state,
                        Err(e) => return self.give_up(&e.to_string()),
                    }
                }
                let frame = first.wrapping_add(k as u32);
                core.set_frame_skip(true);
                pads.run(core, frame);
                let _ = core.take_audio();
            }
            self.input = Some(pads.key());
        }
        match core.serialize() {
            Ok(state) => *self.push(pads.key()) = state,
            Err(e) => self.give_up(&e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use slot_retro::ButtonMask;

    use super::*;

    fn one(first: u16) -> Pads {
        Pads { first: ButtonMask(first), second: None }
    }

    fn fill(p: &mut Preempt, input: u32, frame: u8) {
        *p.push(input) = vec![frame];
    }

    #[test]
    fn the_window_keeps_the_last_frames_oldest_first() {
        let mut p = Preempt::default();
        p.set_frames(2);
        fill(&mut p, 1, 10);
        assert!(!p.needs_rollback(2), "window not full yet");
        fill(&mut p, 1, 11);
        fill(&mut p, 1, 12);
        assert_eq!((p.state(0), p.state(1)), (&[11u8][..], &[12u8][..]));
        assert!(!p.needs_rollback(1));
        assert!(p.needs_rollback(2));
    }

    #[test]
    fn the_window_is_forgotten_on_clear_or_size_change() {
        let mut p = Preempt::default();
        p.set_frames(1);
        fill(&mut p, 1, 1);
        assert!(p.needs_rollback(2));
        p.clear();
        assert!(!p.needs_rollback(2));
        fill(&mut p, 1, 2);
        p.set_frames(1);
        assert!(p.needs_rollback(2), "the same size keeps the window");
        p.set_frames(2);
        assert!(!p.needs_rollback(2));
        p.set_frames(0);
        assert!(!p.needs_rollback(2));
        p.set_frames(9);
        assert_eq!(p.frames(), MAX_FRAMES);
    }

    #[test]
    fn a_button_change_replays_the_window_and_lands_on_the_same_frame() {
        let mut core = slot_retro::MockCore::new();
        let frame = |core: &mut slot_retro::MockCore| {
            u64::from_le_bytes(core.serialize().unwrap().try_into().unwrap())
        };
        let mut p = Preempt::default();
        p.set_frames(2);
        for f in 0..3 {
            p.before_frame(&mut core, one(1), f);
            core.run_frame(ButtonMask(1));
        }
        assert_eq!(frame(&mut core), 3);
        p.before_frame(&mut core, one(2), 3);
        assert_eq!(frame(&mut core), 3, "the replay ends where the game was");
        assert_eq!(p.state(0), &2u64.to_le_bytes()[..]);
        assert_eq!(p.state(1), &3u64.to_le_bytes()[..]);
        assert!(!p.needs_rollback(2), "the window now holds the new buttons");
        core.run_frame(ButtonMask(2));
        assert_eq!(frame(&mut core), 4);
    }

    #[test]
    fn a_refused_state_turns_the_window_off_for_the_game() {
        let mut p = Preempt::default();
        p.set_frames(2);
        p.give_up("test");
        assert_eq!(p.frames(), 0);
        p.set_frames(2);
        assert_eq!(p.frames(), 0, "it stays off until the next game");
    }
}
