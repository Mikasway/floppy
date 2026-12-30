//! What the keys do on the shelf of the tapes, in the list of a tape's tracks and in the player.
//! L1 and R1 are the wall's on the shelf, as on every other; elsewhere they are the buttons
//! themselves, whatever they are set to do on the wall.

use slot_input::{Action, Btn, Millis};
use slot_ui::music::{Repeat, COLUMNS};

use crate::buttons_here::Does;

use super::{Music, View};

/// Rows of the list on the screen: Left and Right turn as many.
pub const ROWS: usize = 4;
/// What Left and Right go back and forward by.
const SEEK_MS: i64 = 10_000;

impl Music {
    /// Whether L1 and R1 are the player's here: they step through the tracks.
    pub fn keeps_shoulders(&self) -> bool {
        self.view != View::Shelf || self.bad.is_some()
    }

    pub fn input(&mut self, action: Action, now: Millis) {
        let btn = match action {
            Action::GbaDown(btn) => btn,
            Action::ShelfLeft => Btn::Left,
            Action::ShelfRight => Btn::Right,
            _ => return,
        };
        self.shut();
        if self.bad.is_some() {
            match btn {
                Btn::A => self.go_on(),
                Btn::B => self.bad = None,
                _ => {}
            }
            return;
        }
        match self.view {
            View::Shelf => self.shelf_key(btn, now),
            View::List => self.list_key(btn, now),
            View::Player => self.player_key(btn, now),
        }
    }

    fn shelf_key(&mut self, btn: Btn, now: Millis) {
        let last = self.albums().len().saturating_sub(1);
        match btn {
            Btn::Left => self.album = self.album.saturating_sub(1),
            Btn::Right => self.album = (self.album + 1).min(last),
            Btn::Up if self.album >= COLUMNS => self.album -= COLUMNS,
            // The last row may be short of a tape under this one.
            Btn::Down if self.album / COLUMNS < last / COLUMNS => self.album = (self.album + COLUMNS).min(last),
            Btn::A => match self.here() {
                Some(_) => {
                    self.row = self.loaded_here().unwrap_or(0);
                    self.row_since = now;
                    self.view = View::List;
                }
                None if self.library.scanning().is_none() => self.library.stale(),
                None => {}
            },
            Btn::Start => self.open_player(),
            _ => {}
        }
    }

    fn list_key(&mut self, btn: Btn, now: Millis) {
        let Some(album) = self.here().cloned() else {
            return;
        };
        let (row, last) = (self.row, album.tracks.len() - 1);
        match btn {
            Btn::Up => self.row = if row == 0 { last } else { row - 1 },
            Btn::Down => self.row = if row == last { 0 } else { row + 1 },
            Btn::Left => self.row = row.saturating_sub(ROWS),
            Btn::Right => self.row = (row + ROWS).min(last),
            Btn::L1 => self.step(-1),
            Btn::R1 => self.step(1),
            Btn::B => self.view = View::Shelf,
            Btn::Start => self.open_player(),
            Btn::A if self.loaded_here() != Some(row) => {
                self.load(album, row, now);
                self.open_player();
            }
            Btn::A => self.play_or_pause(),
            _ => {}
        }
        if self.row != row {
            self.row_since = now;
        }
    }

    fn player_key(&mut self, btn: Btn, now: Millis) {
        match btn {
            Btn::A => self.play_or_pause(),
            Btn::Left => self.seek(-SEEK_MS),
            Btn::Right => self.seek(SEEK_MS),
            Btn::L1 => self.step(-1),
            Btn::R1 => self.step(1),
            Btn::X => self.toggle_shuffle(),
            Btn::Y => {
                self.repeat = match self.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                }
            }
            Btn::B => self.leave_player(now),
            Btn::Start => self.eject(now),
            _ => {}
        }
    }

    fn play_or_pause(&mut self) {
        match &mut self.loaded {
            Some(loaded) if loaded.playing => (loaded.playing, loaded.held) = (false, true),
            _ => self.play(),
        }
    }

    fn open_player(&mut self) {
        if self.loaded.is_some() {
            (self.came_from, self.view) = (self.view, View::Player);
        }
    }

    /// Back to the list its track is in, or to the shelf when its tape is gone from the card.
    fn leave_player(&mut self, now: Millis) {
        let dir = self.loaded.as_ref().map(|l| &l.list.album.dir);
        let tape = self.albums().iter().position(|a| Some(&a.dir) == dir);
        self.view = View::Shelf;
        if let Some(tape) = tape {
            self.album = tape;
            self.settle();
            self.row = self.loaded_here().unwrap_or(0);
            self.row_since = now;
            self.view = View::List;
        }
    }

    /// What the buttons do here, for the sheet that says so. Up and Down in the player are the
    /// wall's, which has the volume.
    pub fn buttons(&self) -> Vec<(Btn, Does)> {
        let turns = [(Btn::L1, Does::PreviousTrack), (Btn::R1, Does::NextTrack)];
        let player = self.loaded.as_ref().map(|_| (Btn::Start, Does::OpenPlayer));
        if self.bad.is_some() {
            return vec![(Btn::A, Does::NextTrack)];
        }
        match self.view {
            View::Shelf => {
                let a = match self.here() {
                    Some(_) => Some(Does::OpenTape),
                    None if self.library.scanning().is_none() => Some(Does::ReadMusic),
                    None => None,
                };
                a.map(|does| (Btn::A, does)).into_iter().chain(player).collect()
            }
            View::List => {
                // Without a track in the player they have nothing to step from.
                let turns = turns.into_iter().filter(|_| player.is_some());
                [(Btn::A, Does::PlayOrPause)].into_iter().chain(turns).chain(player).collect()
            }
            View::Player => [
                (Btn::A, Does::PlayOrPause),
                turns[0],
                turns[1],
                (Btn::Left, Does::BackTenSeconds),
                (Btn::Right, Does::ForwardTenSeconds),
                (Btn::Down, Does::Quieter),
                (Btn::Up, Does::Louder),
                (Btn::X, Does::Shuffle),
                (Btn::Y, Does::Repeat),
                (Btn::Start, Does::TurnOffMusic),
            ]
            .to_vec(),
        }
    }

    /// The track in the player, when it is one of the tape in front.
    pub(super) fn loaded_here(&self) -> Option<usize> {
        let path = &self.loaded.as_ref()?.list.track().path;
        self.here()?.tracks.iter().position(|t| t.path == *path)
    }
}
