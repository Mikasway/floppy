//! What the game in front looks like, on the screen of its box: the card is looked at when the
//! shelf's menu opens, never on the shelf at rest.

use super::*;

impl App {
    pub(super) fn previews_of(&self, cart: Option<&Cart>) -> Vec<PathBuf> {
        match (&self.root, cart) {
            // A child has no menu, so nothing to look for.
            (Some(root), Some(cart)) if !self.kid_locked() => {
                slot_store::previews(root, cart.platform, &cart.stem)
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn open_preview(&mut self) {
        let pictures = self.previews_of(self.selected_cart());
        if pictures.is_empty() {
            // Gone since the menu opened.
            self.shelf_has_preview = false;
            return self.refuse();
        }
        self.booklet = Some((slot_ui::Booklet::of_preview(pictures.len()), pictures, None));
    }
}
