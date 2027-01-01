//! A quick state holds the screen still until the card has it: seconds for the Dreamcast's, of
//! 46 MB. There the screen says so first. And what came of it counts from the picture after, not
//! from the press: its time was over before anyone could read it.

use slot_input::Action;
use slot_store::Core;
use slot_ui::{Millis, Refusal, Toast};

use super::{App, Phase};

/// Pictures between what is said and the wait: the panel shows the first of them by then.
const SAID_FIRST: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StateWork {
    Save,
    LoadNewest,
    LoadSelected,
}

#[derive(Default)]
pub(super) struct SlowState {
    asked: Option<(StateWork, u8)>,
    /// When the outcome was said, until the next picture.
    said_at: Option<Millis>,
}

impl App {
    /// Does `work`, at once unless it takes long enough to be said first.
    pub(super) fn state_work(&mut self, work: StateWork) {
        self.finish_state_work();
        let said = match work {
            StateWork::Save => Toast::StateSaving,
            _ => Toast::StateLoading,
        };
        // What will be refused is refused at once.
        let goes = match work {
            StateWork::Save => true,
            StateWork::LoadNewest => self.may_load_state() && !self.entries().is_empty(),
            // The album also has the moments slot kept by itself.
            StateWork::LoadSelected => {
                self.may_load_state() && self.polaroids.as_ref().is_some_and(|p| p.selected().is_some())
            }
        };
        if self.core() != Core::Nodosumi || !goes {
            return self.do_state_work(work);
        }
        self.hud.toast(said, self.now());
        self.slow_state.asked = Some((work, SAID_FIRST));
    }

    /// Does what still waits for its picture: the game is about to be left, or slot to stop.
    pub(super) fn finish_state_work(&mut self) {
        if let Some((work, _)) = self.slow_state.asked.take() {
            self.hud.hush();
            self.do_state_work(work);
        }
    }

    /// The same before any action but those of the game itself, which plays on.
    pub(super) fn finish_state_work_before(&mut self, action: Action) {
        let released = matches!(
            action,
            Action::GbaUp(_) | Action::MenuChordUp(_) | Action::RewindStop | Action::FfStop
        );
        let plays = matches!(action, Action::GbaDown(_)) && matches!(self.phase, Phase::Playing { .. });
        if !released && !plays {
            self.finish_state_work();
        }
    }

    fn do_state_work(&mut self, work: StateWork) {
        match work {
            StateWork::Save => self.save_state(),
            StateWork::LoadNewest => self.load_newest(),
            StateWork::LoadSelected => self.load_selected(),
        }
        self.said_after_a_wait();
    }

    /// What was just said, or refused, counts from the next picture.
    pub(super) fn said_after_a_wait(&mut self) {
        self.slow_state.said_at = Some(self.now());
    }

    /// Once a picture, with the clock already on it.
    pub(super) fn step_state_work(&mut self) {
        if let Some(at) = self.slow_state.said_at.take() {
            let now = self.now();
            if self.hud.restamp(at, now) {
                self.refusal = Some(Refusal::started(now));
            }
        }
        match &mut self.slow_state.asked {
            Some((_, 0)) => self.finish_state_work(),
            Some((_, left)) => *left -= 1,
            None => {}
        }
    }
}
