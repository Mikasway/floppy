//! The labels another took the place of, copied to `Backups/labels` first and never deleted from
//! there: the page can put each back.

use std::io;
use std::path::{Path, PathBuf};

use slot_store::Cart;
use slot_ui::house_label::label_tag;

use super::{make, source};
use crate::save_backup::{copies, exclusive, from_root, keep_once};

pub const KEPT: &str = "Backups/labels";

/// Copies the label at `path`, unless that very copy is there. The caller holds [`exclusive`].
pub fn keep(root: &Path, path: &Path) -> io::Result<()> {
    let rel = from_root(root, path).ok_or_else(|| io::Error::other("not on the card"))?;
    keep_once(root, KEPT, &rel)
}

/// Before every label is fetched again: copies one that no source would give back, sent by the
/// player, made on the console or of unknown origin.
pub fn before_replacing(root: &Path, cart: &Cart) -> io::Result<()> {
    let path = cart.label.clone().unwrap_or_else(|| make::label_path(root, cart));
    let _one = exclusive();
    let label = match make::read_art(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        // One that does not read is copied as it is.
        read => read.unwrap_or_default(),
    };
    use source::Source::{Player, Title};
    let fetched = source::of(root, &label).is_some_and(|o| !matches!(o.source, Player | Title));
    // The ground of a logo may have been chosen by hand.
    match fetched && label_tag(&label).is_none() {
        true => Ok(()),
        false => keep(root, &path),
    }
}

/// The copies of a game's label, the newest first.
pub fn of(root: &Path, cart: &Cart) -> Vec<PathBuf> {
    let own = make::label_path(root, cart);
    let mut paths = vec![own.clone()];
    paths.extend(cart.label.clone().filter(|label| *label != own));
    let mut all: Vec<_> = paths
        .iter()
        .filter_map(|path| from_root(root, path))
        .flat_map(|rel| copies(root, KEPT, &rel).0)
        .collect();
    all.sort_by_key(|copy| std::cmp::Reverse(copy.at));
    all.into_iter().map(|copy| copy.path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_workers_tests::{cart, png_of};
    use slot_store::Platform;
    use source::Source;

    /// "Replace the pictures" on the console takes every game: what the player sent is copied,
    /// what a source gives back is not.
    #[test]
    fn a_replaced_label_is_copied_unless_a_source_has_it() {
        let d = tempfile::tempdir().unwrap();
        let size = (60, 40);
        let cart = cart(d.path(), Platform::Snes, 0, Some(size));
        let label = make::read_art(cart.label.as_deref().unwrap()).unwrap();
        assert_eq!(label, png_of(size));
        source::note(d.path(), &label, Source::LaunchBox, Some("us"));
        before_replacing(d.path(), &cart).unwrap();
        assert!(of(d.path(), &cart).is_empty());
        source::note(d.path(), &label, Source::Player, None);
        before_replacing(d.path(), &cart).unwrap();
        before_replacing(d.path(), &cart).unwrap();
        let copies = of(d.path(), &cart);
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read(&copies[0]).unwrap(), label);
    }
}
