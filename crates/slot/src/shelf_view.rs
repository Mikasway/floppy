//! The shelf shown as a list: when it is, what its buttons do there and what its rows say.

use slot_store::{label_tags, ShelfView};

use super::*;
use crate::search::{place, Row};

impl App {
    /// How the shelf in front is to be shown, a menu over it or not.
    pub fn shelf_view(&self) -> ShelfView {
        self.state.shelf_views.get(&self.shelf_key())
    }

    pub(super) fn step_shelf_view(&mut self, right: bool) {
        let (key, to) = (self.shelf_key(), self.shelf_view().step(right));
        self.state.shelf_views.set(&key, to);
        self.persist();
    }

    /// The views of the shelves that are gone leave with the next write of the settings.
    pub(super) fn forget_gone_views(&mut self) {
        let there: HashSet<String> = self.shelves.iter().map(|(rack, _)| self.rack_key(*rack)).collect();
        self.state.shelf_views.keep(|key| there.contains(key));
    }

    /// The buttons are the list's: up and down for a game, left and right for a letter.
    /// Games are checked on the cartridges, whatever the view.
    pub(super) fn in_list(&self) -> bool {
        self.edit.is_none()
            && !self.moving()
            && !self.on_music()
            && !self.shelf().carts.is_empty()
            && self.shelf_view() == ShelfView::List
    }

    pub(super) fn in_grid(&self) -> bool {
        self.edit.is_none()
            && !self.moving()
            && !self.on_music()
            && !self.shelf().carts.is_empty()
            && self.shelf_view() == ShelfView::Grid
    }

    pub(super) fn grid_shown(&self) -> bool {
        matches!(self.phase, Phase::Shelf)
            && self.core_picker_shown().is_none()
            && self.ds_parted().is_none()
            && self.in_grid()
    }

    pub(super) fn step_grid(&mut self, step: isize) {
        let shelf = self.shelf_mut();
        let next = (shelf.index as isize + step).rem_euclid(shelf.carts.len() as isize);
        shelf.select(next as usize);
    }

    pub(super) fn step_grid_row(&mut self, down: bool) {
        let shelf = self.shelf_mut();
        shelf.select(slot_ui::shelf_grid_step(shelf.carts.len(), shelf.index, down));
    }

    fn shown_as_grid(&self, at: usize) -> bool {
        self.state.shelf_views.get(&self.rack_key(self.shelves[at].0)) == ShelfView::Grid
    }

    /// The games a shelf shows when it is in front: a page of its grid, else what its row has on
    /// the screen.
    pub(super) fn games_shown(&self, at: usize) -> Vec<usize> {
        let shelf = &self.shelves[at].1;
        match self.shown_as_grid(at) {
            true => slot_ui::shelf_grid_window(shelf.carts.len(), shelf.index).collect(),
            false => shelf.on_screen(),
        }
    }

    /// The games of the grid's pages next to the one of the shelf in front, none on a row.
    pub(super) fn grid_beside(&self) -> Vec<usize> {
        if !self.shown_as_grid(self.shelf_at) {
            return Vec::new();
        }
        slot_ui::shelf_grid_beside(self.shelf().carts.len(), self.shelf().index).into_iter().flatten().collect()
    }

    /// `reach` games around the one chosen, or on a grid its page then those beside.
    pub(super) fn games_near(&self, reach: i32) -> Vec<usize> {
        if !self.grid_shown() {
            return self.shelf().around(reach);
        }
        let mut near = self.games_shown(self.shelf_at);
        for i in self.grid_beside() {
            if !near.contains(&i) {
                near.push(i);
            }
        }
        near
    }

    pub(super) fn draw_grid(&self, out: &mut Vec<Draw>) {
        let shelf = self.shelf();
        let gift = |i: usize| self.gifts.holds(shelf.carts[i].platform, &shelf.carts[i].stem);
        slot_ui::draw_shelf_grid(self.canvas(), shelf, self.shelf_shake(), &gift, out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
    }

    /// The list is on the screen: not while a cartridge moves, nor under the core picker.
    pub fn list_shown(&self) -> bool {
        matches!(self.phase, Phase::Shelf)
            && self.core_picker_shown().is_none()
            && self.ds_parted().is_none()
            && self.in_list()
    }

    /// How many games the list has, and the one chosen, when it is on the screen.
    pub fn list_place(&self) -> Option<(usize, usize)> {
        self.list_shown().then(|| (self.shelf().carts.len(), self.shelf().index))
    }

    /// The rows from `start`. Under the name, why the game is there when Sort By says it, else its
    /// console on a shelf of several; then the region and what else its file says.
    pub fn list_rows(&self, start: usize, len: usize) -> Vec<Row> {
        let mixed = !matches!(self.shelves[self.shelf_at].0, Rack::Of(_));
        let row = |cart: &Cart| Row {
            title: slot_ui::label_text(cart),
            place: {
                let console = if mixed { cart.platform.name() } else { "" };
                let why = self.reason_of(cart);
                place(why.as_deref().unwrap_or(console), &label_tags(cart.name()))
            },
        };
        self.shelf().carts.iter().skip(start).take(len).map(row).collect()
    }

    pub fn set_shelf_list_faces(&mut self, faces: slot_ui::ShelfListFaces) {
        *self.shelf_list = faces;
    }

    pub(crate) fn scroll_shelf_titles(&self) -> bool {
        !self.state.reduced_motion
    }

    pub(super) fn draw_shelf_list(&self, out: &mut Vec<Draw>) {
        slot_ui::draw_shelf_list(
            self.canvas(),
            &self.shelf_list,
            self.shelf(),
            self.quick_menu_faces.as_ref().map(|q| q.name_pointer),
            self.shelf_shake(),
            self.scroll_shelf_titles().then(|| self.now()),
            out,
        );
        draw_empty_slot(self.canvas(), self.slot_faces, out);
    }
}
