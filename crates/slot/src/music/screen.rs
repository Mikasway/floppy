//! What the keys do on the shelf of the tapes and in the list of a tape's tracks. L1 and R1 are
//! the wall's on the shelf, as on every other.

use slot_input::{Action, Btn, Millis};

use super::{Music, View};

/// Rows of the list on the screen: Left and Right turn as many.
pub const ROWS: usize = 6;

impl Music {
    /// Whether L1 and R1 are the player's here: they step through the tracks.
    pub fn keeps_shoulders(&self) -> bool {
        self.view == View::List || self.bad.is_some()
    }

    pub fn input(&mut self, action: Action, now: Millis) {
        let btn = match action {
            // Said twice, as the button and as what it is set to do: the second counts.
            Action::GbaDown(Btn::L1 | Btn::R1) => return,
            Action::GbaDown(btn) => btn,
            Action::ShelfLeft => Btn::Left,
            Action::ShelfRight => Btn::Right,
            Action::PreviousShelf => Btn::L1,
            Action::NextShelf => Btn::R1,
            _ => return,
        };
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
        }
    }

    fn shelf_key(&mut self, btn: Btn, now: Millis) {
        let last = self.albums().len().saturating_sub(1);
        match btn {
            Btn::Left => self.album = self.album.saturating_sub(1),
            Btn::Right => self.album = (self.album + 1).min(last),
            Btn::A => match self.here() {
                Some(_) => {
                    self.row = self.loaded_here().unwrap_or(0);
                    self.row_since = now;
                    self.view = View::List;
                }
                None if self.library.scanning().is_none() => self.library.stale(),
                None => {}
            },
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
            Btn::A if self.loaded_here() != Some(row) => self.load(album, row),
            Btn::A if self.playing() => {
                if let Some(loaded) = &mut self.loaded {
                    loaded.playing = false;
                }
            }
            Btn::A => self.play(),
            _ => {}
        }
        if self.row != row {
            self.row_since = now;
        }
    }

    /// The track in the player, when it is one of the tape in front.
    pub(super) fn loaded_here(&self) -> Option<usize> {
        let path = &self.loaded.as_ref()?.list.track().path;
        self.here()?.tracks.iter().position(|t| t.path == *path)
    }
}
