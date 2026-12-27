//! How each shelf is shown, shelf by shelf, as `slot.state` keeps it: `shelf_view=list gba`. A
//! shelf shown as cartridges has no line.

use std::collections::BTreeMap;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ShelfView {
    #[default]
    Carts,
    List,
    Grid,
}

impl ShelfView {
    pub const ALL: [ShelfView; 3] = [ShelfView::Carts, ShelfView::List, ShelfView::Grid];

    pub fn key(self) -> &'static str {
        match self {
            ShelfView::Carts => "carts",
            ShelfView::List => "list",
            ShelfView::Grid => "grid",
        }
    }

    pub fn parse(value: &str) -> Option<ShelfView> {
        ShelfView::ALL.into_iter().find(|v| v.key() == value)
    }

    pub fn step(self, right: bool) -> ShelfView {
        let n = ShelfView::ALL.len();
        let by = if right { 1 } else { n - 1 };
        let at = ShelfView::ALL.iter().position(|v| *v == self).unwrap_or(0);
        ShelfView::ALL[(at + by) % n]
    }
}

/// The shelves not shown as cartridges, by their key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShelfViews(BTreeMap<String, ShelfView>);

impl ShelfViews {
    pub fn get(&self, shelf: &str) -> ShelfView {
        self.0.get(shelf).copied().unwrap_or_default()
    }

    pub fn set(&mut self, shelf: &str, view: ShelfView) {
        // A key that is not one line would not be read again.
        if view == ShelfView::Carts || shelf.is_empty() || shelf.contains(char::is_control) {
            self.0.remove(shelf);
        } else {
            self.0.insert(shelf.to_string(), view);
        }
    }

    /// Takes what follows `shelf_view=`: the view, then the shelf's key to the end of the line, for
    /// a collection has spaces in its name. A line that does not read changes nothing.
    pub fn read(&mut self, value: &str) {
        if let Some((view, shelf)) = value.split_once(' ') {
            if let Some(view) = ShelfView::parse(view) {
                self.set(shelf, view);
            }
        }
    }

    /// Forgets the shelves that are gone, so the file does not grow for ever.
    pub fn keep(&mut self, there: impl Fn(&str) -> bool) {
        self.0.retain(|shelf, _| there(shelf));
    }

    pub fn lines(&self) -> String {
        self.0.iter().map(|(shelf, view)| format!("shelf_view={} {shelf}\n", view.key())).collect()
    }
}
