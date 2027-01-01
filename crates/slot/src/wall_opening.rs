//! A crate of the wall opens: its games come up in a few pictures, then the shelf it stands for is
//! in front. A press before that is for the shelf: it opens at once, and the press goes to it.

use super::*;

/// How far up the games are in each picture, after the one they rest in.
const RISES: [i32; 2] = [16, 32];
const PICTURE_S: f32 = 0.09;

#[derive(Default)]
pub(super) struct WallOpening {
    /// Since when, in seconds.
    since: Option<f32>,
}

impl WallOpening {
    /// How far the games of the crate picked are up.
    pub(super) fn rise(&self) -> i32 {
        self.since.map_or(0, |s| RISES[((s / PICTURE_S) as usize).min(RISES.len() - 1)])
    }

    pub(super) fn stop(&mut self) {
        self.since = None;
    }
}

impl App {
    pub(super) fn start_wall_opening(&mut self) {
        self.collection_wall.opening.since = Some(0.0);
        if self.state.reduced_motion {
            self.end_wall_opening();
        }
    }

    pub(super) fn wall_opening_tick(&mut self, dt: f32) {
        if let Some(since) = &mut self.collection_wall.opening.since {
            *since += dt;
            if *since >= PICTURE_S * RISES.len() as f32 {
                self.end_wall_opening();
            }
        }
    }

    fn end_wall_opening(&mut self) {
        self.collection_wall.opening.stop();
        self.land_on_wall_tile();
    }

    /// Whether the crate that opens took `action`: the release of the press that opens it says
    /// nothing, any other is for its shelf.
    pub(super) fn wall_opening_input(&mut self, action: Action) -> bool {
        if self.collection_wall.opening.since.is_none() {
            return false;
        }
        if !matches!(action, Action::GbaUp(_) | Action::MenuChordUp(_) | Action::RewindStop | Action::FfStop) {
            self.end_wall_opening();
            self.apply(action);
        }
        true
    }
}
