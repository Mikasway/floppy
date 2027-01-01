//! Achievements evaluated on the emulator's thread, in the core's own memory: the way for a
//! console whose memory is too big to copy at each frame (2 MB on PlayStation, 32 on PSP). A
//! pointer is followed in the very frame it was written, so nothing read is ever out of date.
//!
//! The evaluator's thread still does all that takes time. It activates the definitions and hands
//! them over as [`Order`]s, and gets back what happened as [`Control`]s, whose queue never blocks
//! and keeps them before the game's end.
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::runtime::Runtime;
use crate::{network, Control};

/// Whether `console` is evaluated here instead of on snapshots of its memory.
pub(crate) fn reads_in_place(console: u32) -> bool {
    matches!(console, 12 | 18 | 40 | 41)
}

pub(crate) enum Order {
    /// Evaluate these too, and take the rich presence from them.
    Follow(Box<Runtime>),
    /// Stop evaluating these achievements.
    Forget(Vec<u32>),
}

/// What the screens show of the game: the same as the evaluator reads in its own [`Runtime`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    pub challenges: Vec<u32>,
    pub measured: Option<(u32, String)>,
    pub presence: String,
}

/// The evaluator's side: where it sends the orders of the game played, and what it last heard.
pub(crate) struct Remote {
    pub orders: mpsc::Sender<Order>,
    pub seen: Seen,
    pub heard: Instant,
}

impl Remote {
    pub fn new(orders: mpsc::Sender<Order>) -> Self {
        Self {
            orders,
            seen: Seen::default(),
            heard: Instant::now(),
        }
    }

    /// The progress to show: gone 2 s after it changed, as in a [`Runtime`], in pause too.
    pub fn measured(&self) -> Option<(u32, &str)> {
        self.seen
            .measured
            .as_ref()
            .filter(|_| self.heard.elapsed() < Duration::from_secs(2))
            .map(|(id, text)| (*id, text.as_str()))
    }
}

/// The emulator's side, for one game.
pub(crate) struct Live {
    orders: mpsc::Receiver<Order>,
    generation: u64,
    /// The set, then what the server changed in it during the game.
    runtimes: Vec<Runtime>,
    timeline: Option<u64>,
    seen: Seen,
    looked: Instant,
    presence_at: Option<Instant>,
    blind: bool,
}

impl Live {
    pub fn new(generation: u64) -> (mpsc::Sender<Order>, Self) {
        let (sender, orders) = mpsc::channel();
        let live = Self {
            orders,
            generation,
            runtimes: Vec::new(),
            timeline: None,
            seen: Seen::default(),
            looked: Instant::now(),
            presence_at: None,
            blind: false,
        };
        (sender, live)
    }

    /// One frame. `regions` are the core's memory in RetroAchievements' address space, the main
    /// one first. A new `timeline` (a state loaded, a rewind, a reset) starts every count again.
    /// True when the worker was told something, and is to be woken.
    pub fn frame(
        &mut self,
        regions: &[(u32, &[u8])],
        timeline: u64,
        tell: &mpsc::Sender<Control>,
    ) -> bool {
        for order in self.orders.try_iter() {
            match order {
                Order::Follow(runtime) => self.runtimes.push(*runtime),
                Order::Forget(ids) => {
                    for runtime in &mut self.runtimes {
                        ids.iter().for_each(|id| runtime.deactivate(*id));
                    }
                }
            }
        }
        if self.runtimes.is_empty() {
            return false;
        }
        if regions.first().is_none_or(|(_, bytes)| bytes.is_empty()) {
            // The frames until memory is back are not seen: nothing counted before them holds.
            self.timeline = None;
            return !std::mem::replace(&mut self.blind, true)
                && tell.send(Control::Blind(self.generation)).is_ok();
        }
        if self.timeline != Some(timeline) {
            self.runtimes.iter_mut().for_each(Runtime::reset);
            self.timeline = Some(timeline);
        }
        let mut told = false;
        for runtime in &mut self.runtimes {
            let earned = runtime.frame_direct(regions);
            if earned.is_empty() {
                continue;
            }
            let ids = earned.to_vec();
            ids.iter().for_each(|id| runtime.deactivate(*id));
            let earned = Control::Earned {
                generation: self.generation,
                ids,
                earned_at: network::now(),
            };
            told |= tell.send(earned).is_ok();
        }
        if self.looked.elapsed() >= Duration::from_millis(100) {
            self.looked = Instant::now();
            told |= self.look(tell);
        }
        told
    }

    fn look(&mut self, tell: &mpsc::Sender<Control>) -> bool {
        let old = self
            .presence_at
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1));
        let presence = match self.runtimes.last_mut() {
            Some(newest) if old => {
                self.presence_at = Some(Instant::now());
                newest.presence_direct()
            }
            _ => self.seen.presence.clone(),
        };
        let measured = self.runtimes.iter().find_map(Runtime::measured);
        let seen = Seen {
            challenges: self.runtimes.iter().flat_map(Runtime::challenges).collect(),
            measured: measured.map(|(id, text)| (id, text.to_owned())),
            presence,
        };
        if seen == self.seen {
            return false;
        }
        self.seen = seen.clone();
        tell.send(Control::Seen(self.generation, seen)).is_ok()
    }
}
