//! Opens the text guide of the game being played, or of the one in front on the shelf. The card is
//! read on a thread of its own: a small guide is there at once, a slow card never holds the screen.

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;

use super::*;

/// What the screen waits for by itself: past it the guide opens when it comes.
const AT_ONCE: Duration = Duration::from_millis(150);

/// Where a guide was asked from: on the shelf or not, and the row.
type Place = (bool, Option<QuickRow>);

pub(super) struct GuideLoad {
    path: PathBuf,
    from: Place,
    lines: Receiver<std::io::Result<Vec<String>>>,
}

impl App {
    pub(super) fn guide_of(&self, cart: Option<&Cart>) -> Option<PathBuf> {
        let (root, cart) = (self.root.as_ref()?, cart?);
        slot_store::find_guide(root, cart.platform, &cart.stem)
    }

    fn guide_place(&self) -> Option<Place> {
        match self.phase {
            Phase::Playing { .. } => Some((false, self.in_game_menu)),
            Phase::QuickMenu { row } => Some((true, Some(row))),
            _ => None,
        }
    }

    pub(super) fn open_guide(&mut self) {
        let Some(from) = self.guide_place().filter(|_| !self.link_active()) else {
            return self.refuse();
        };
        if self.guide_load.as_ref().is_some_and(|load| load.from == from) {
            return;
        }
        let shelf = from.0;
        if self.reads_below() {
            return self.open_below(super::guide_below::Sheet::Text);
        }
        let cart = if shelf { self.selected_cart() } else { self.seated_cart() };
        let Some(path) = self.guide_of(cart) else {
            match shelf {
                true => self.shelf_has_guide = false,
                false => self.has_guide = false,
            }
            return self.refuse();
        };
        let (tx, lines) = channel();
        let file = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(slot_store::read_guide(&file));
        });
        self.guide_load = Some(GuideLoad { path, from, lines });
        self.take_guide(AT_ONCE);
    }

    /// Shows the guide asked for once it is read, unless the player has gone elsewhere since.
    fn take_guide(&mut self, wait: Duration) {
        let Some(load) = &self.guide_load else {
            return;
        };
        if self.guide_place() != Some(load.from) || self.link_active() {
            self.guide_load = None;
            return;
        }
        let read = match load.lines.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => return,
            Err(e) => Err(std::io::Error::other(e)),
            Ok(read) => read,
        };
        let Some(GuideLoad { path, from: (shelf, _), .. }) = self.guide_load.take() else {
            return;
        };
        let lines = match read {
            Ok(lines) => lines,
            Err(e) => {
                eprintln!("slot: guide: {}: {e}", path.display());
                self.hud.toast(Toast::GuideClosed, self.now());
                return self.refuse();
            }
        };
        let spot = self.root.as_ref().and_then(|root| slot_store::read_guide_spot(root, &path));
        let guide = Guide::new(lines, spot, self.canvas());
        self.show_guide(guide, Some(path), shelf);
    }

    /// Over the game, which is kept for the way back, or over the shelf's menu.
    pub(super) fn show_guide(&mut self, mut guide: Guide, path: Option<PathBuf>, shelf: bool) {
        // One guide is drawn at a time.
        self.shut_below();
        if !shelf {
            let Phase::Playing { cart } = &mut self.phase else {
                return;
            };
            let cart = std::mem::take(cart);
            self.states_from_menu = self.in_game_menu.take().is_some();
            self.phase = Phase::Polaroids { cart };
        }
        guide.set_hint_faces(self.guide_hint_faces.clone());
        if let Some((face, title)) = self.guide_help_face {
            guide.set_help_face(face, title);
        }
        self.guide = Some((guide, path));
    }

    /// The guide goes with the game or its menu, whatever took them away.
    pub(super) fn guide_tick(&mut self) {
        let over = matches!(self.phase, Phase::Polaroids { .. }) || self.guide_on_shelf();
        if self.guide.is_some() && !over {
            self.shut_guide();
        }
        self.take_guide(Duration::ZERO);
    }

    /// Whether the guide asked for is still being read.
    pub fn guide_coming(&self) -> bool {
        self.guide_load.is_some()
    }

    /// Whether the shelf's menu is on a row a guide opens over.
    pub(super) fn guide_on_shelf(&self) -> bool {
        matches!(self.phase, Phase::QuickMenu { row: QuickRow::GameGuide | QuickRow::ShelfDescription })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the shelf's menu, a guide asked for that the card has not given yet.
    fn waiting() -> (tempfile::TempDir, App, std::sync::mpsc::Sender<std::io::Result<Vec<String>>>) {
        let card = tempfile::tempdir().unwrap();
        let mut app = App::boot(card.path());
        app.phase = Phase::QuickMenu { row: QuickRow::GameGuide };
        let (tx, lines) = channel();
        let path = card.path().join("Guides/GBA/Emerald.txt");
        app.guide_load = Some(GuideLoad { path, from: app.guide_place().unwrap(), lines });
        app.guide_tick();
        assert!(app.guide.is_none() && app.guide_coming());
        (card, app, tx)
    }

    #[test]
    fn a_guide_slow_to_come_opens_when_it_does() {
        let (_card, mut app, tx) = waiting();
        tx.send(Ok(vec!["text".into()])).unwrap();
        app.guide_tick();
        assert!(app.guide.is_some() && !app.guide_coming());
    }

    #[test]
    fn a_guide_that_comes_after_the_player_left_does_not_open() {
        let (_card, mut app, tx) = waiting();
        app.phase = Phase::Shelf;
        tx.send(Ok(vec!["text".into()])).unwrap();
        app.guide_tick();
        assert!(app.guide.is_none() && !app.guide_coming());
        app.phase = Phase::QuickMenu { row: QuickRow::GameGuide };
        app.guide_tick();
        assert!(app.guide.is_none());
    }
}
