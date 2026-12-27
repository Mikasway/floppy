//! The order of a collection, set on its shelf: Select held takes the game in front, left and right
//! move it, A puts it down and B puts it back where it was.

use slot_store::{move_in_collection, Beside};

use super::*;
use crate::auto_collections::AutoKind;
use crate::editing::Edit;

/// How far the game in hand is held above the others, and how much bigger.
const LIFT: f32 = 14.0;
const GROWN: f32 = 1.08;

impl App {
    /// The collection of the player's in front, when it has an order to change.
    pub(super) fn ordered_collection(&self) -> Option<&str> {
        let Rack::Auto(i) = self.shelves[self.shelf_at].0 else {
            return None;
        };
        match &self.auto.shelf(i)?.kind {
            AutoKind::Collection(name) if self.shelf().carts.len() > 1 => Some(name),
            _ => None,
        }
    }

    pub(super) fn moving(&self) -> bool {
        matches!(self.edit, Some(Edit::Moving { .. }))
    }

    pub(super) fn take_game(&mut self) {
        let from = self.shelf().index;
        if let Some(game) = self.selected_game() {
            self.shelf_mut().release_hold();
            self.edit = Some(Edit::Moving { game, from });
        }
    }

    pub(super) fn moving_input(&mut self, action: Action) {
        let Some(Edit::Moving { game, from }) = self.edit.clone() else {
            return;
        };
        // The shelf was put up again under the hand: there is nothing in it any more.
        if self.selected_game().as_ref() != Some(&game) {
            return self.end_edit();
        }
        let (at, last) = (self.shelf().index, self.shelf().carts.len() - 1);
        match action {
            Action::ShelfLeft | Action::GbaDown(Btn::Left) if at > 0 => {
                self.shelf_mut().carry(-1);
            }
            Action::ShelfRight | Action::GbaDown(Btn::Right) if at < last => {
                self.shelf_mut().carry(1);
            }
            Action::GbaDown(Btn::A) => self.put_down(&game, from),
            Action::GbaDown(Btn::B) => self.let_go(&game),
            _ => {}
        }
    }

    /// Beside the game it went past last: one that is hidden there keeps its own place.
    fn put_down(&mut self, game: &Recent, from: usize) {
        let at = self.shelf().index;
        let (side, by) = match at.cmp(&from) {
            std::cmp::Ordering::Equal => return self.let_go(game),
            std::cmp::Ordering::Greater => (Beside::After, at - 1),
            std::cmp::Ordering::Less => (Beside::Before, at + 1),
        };
        let by = self.shelf().carts.get(by).map(|c| Recent { platform: c.platform, stem: c.stem.clone() });
        if let (Some(by), Some(name), Some(root)) = (by, self.ordered_collection(), &self.root) {
            let put = (self.held_saves.card_in()).and_then(|()| move_in_collection(root, name, game, side, &by));
            self.collection_written(put);
        }
        self.let_go(game);
    }

    /// The shelf in the order the collection has, the game still in front.
    fn let_go(&mut self, game: &Recent) {
        self.end_edit();
        self.install_auto();
        let at = self.shelf().carts.iter().position(|c| c.platform == game.platform && c.stem == game.stem);
        if let Some(at) = at.filter(|at| *at != self.shelf().index) {
            self.shelf_mut().select(at);
        }
        self.note_shelf();
    }

    /// Where the game in hand is drawn: up from the row, and still while the others go past.
    pub(super) fn in_hand(&self) -> (f32, f32, f32) {
        (self.shelf().drift(), -LIFT, GROWN)
    }

    /// Cancel and Put Down, for the dark footer and the light one.
    pub fn set_moving_faces(&mut self, faces: [[(TexId, u32); 2]; 2]) {
        self.moving_faces = Some(faces);
    }

    pub(super) fn draw_moving_legends(&self, out: &mut Vec<Draw>) {
        if let Some(faces) = self.moving_faces {
            let [cancel, put] = faces[self.light() as usize];
            self.draw_side_legend(cancel, false, self.legend_y(), out);
            self.draw_side_legend(put, true, self.legend_y(), out);
        }
    }
}
