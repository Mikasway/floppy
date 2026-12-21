//! Shelf editing: games checked on the shelf (Select held), for Visibility to hide or show.

use slot_input::Millis;
use slot_store::{Platform, Recent};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub shelf: usize,
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Selecting {
        checked: Vec<Recent>,
        seat: Option<Seat>,
    },
}

impl Edit {
    pub fn selecting() -> Edit {
        Edit::Selecting {
            checked: Vec::new(),
            seat: None,
        }
    }

    pub fn toggle(&mut self, game: Recent) {
        let Edit::Selecting { checked, .. } = self;
        match checked.iter().position(|g| *g == game) {
            Some(at) => {
                checked.remove(at);
            }
            None => checked.push(game),
        }
    }

    pub fn is_checked(&self, platform: Platform, stem: &str) -> bool {
        let Edit::Selecting { checked, .. } = self;
        checked
            .iter()
            .any(|g| g.platform == platform && g.stem == stem)
    }
}

pub const SOFT_JIGGLE_DEG: f32 = 1.6;
pub const SOFT_JIGGLE_MS: f32 = 420.0;

/// The gentle sway of a checked game.
pub fn soft_jiggle(t: Millis, phase: f32) -> f32 {
    SOFT_JIGGLE_DEG * ((t as f32 / SOFT_JIGGLE_MS + phase) * std::f32::consts::TAU).sin()
}
