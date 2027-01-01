//! The labels another took the place of, copied to `Backups/labels` first and never deleted from
//! there: the page can put each back.

use std::io;
use std::path::{Path, PathBuf};

use slot_store::{listing, Cart, Platform};

use super::{covers, make};
use crate::save_backup::{copies_in, exclusive, from_root, keep_once};

pub const KEPT: &str = "Backups/labels";

fn folder(platform: Platform) -> PathBuf {
    Path::new("Labels").join(platform.dir_name())
}

/// Copies the label at `path`, unless that very copy is there. The caller holds [`exclusive`].
pub fn keep(root: &Path, path: &Path) -> io::Result<()> {
    let rel = from_root(root, path).ok_or_else(|| io::Error::other("not on the card"))?;
    keep_once(root, KEPT, &rel)
}

/// Copies the label the game has now, whatever the case of its name. False when it has none. The
/// caller holds [`exclusive`].
pub fn keep_current(root: &Path, cart: &Cart) -> io::Result<bool> {
    let dir = root.join(folder(cart.platform));
    match listing(&dir).get(&format!("{}.png", cart.stem).to_lowercase()) {
        Some(name) => keep(root, &dir.join(name)).map(|()| true),
        None => Ok(false),
    }
}

/// Puts a fetched label on a game. The time it took to come, the player may have chosen one: it
/// stays, unless the run replaces them all, and is then copied first. False when it stayed.
pub fn write(root: &Path, cart: &Cart, png: &[u8], replace: bool) -> io::Result<bool> {
    let path = make::label_path(root, cart);
    let _one = exclusive();
    // The very same one again: nothing is lost, so nothing is copied.
    let same = replace && std::fs::read(&path).is_ok_and(|now| now == png);
    if !same && keep_current(root, cart)? && !replace {
        return Ok(false);
    }
    make::write_replacing(&path, png)?;
    if replace {
        covers::retire_old_label(cart, &path);
    }
    Ok(true)
}

/// The copies of a game's label, the newest first.
pub fn of(root: &Path, cart: &Cart) -> Vec<PathBuf> {
    let mut all = named(root, cart.platform, &cart.stem);
    all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    all.into_iter().map(|(_, path)| path).collect()
}

fn named(root: &Path, platform: Platform, stem: &str) -> Vec<(u64, PathBuf)> {
    let name = format!("{stem}.png").to_lowercase();
    copies_in(root, KEPT, &folder(platform))
        .0
        .into_iter()
        .filter(|(of, _)| of.to_lowercase() == name)
        .map(|(_, copy)| (copy.at, copy.path))
        .collect()
}

/// A game renamed takes its copies along. One that cannot follow stays under the old name.
pub fn follow(root: &Path, platform: Platform, stem: &str, to: &str) {
    rename(named(root, platform, stem).into_iter().map(|(_, path)| path), stem, to);
}

pub(super) fn rename(copies: impl Iterator<Item = PathBuf>, stem: &str, to: &str) {
    for path in copies {
        // What follows the name: `.png`, or `.png.<seconds>`.
        let end = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.get(stem.len()..));
        let Some(new) = end.map(|end| path.with_file_name(format!("{to}{end}"))) else {
            continue;
        };
        if !new.exists() {
            if let Err(e) = std::fs::rename(&path, &new) {
                eprintln!("slot: a label's copy kept its old name: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_workers_tests::{cart, png_of};

    fn read(paths: &[PathBuf]) -> Vec<Vec<u8>> {
        paths.iter().map(|p| std::fs::read(p).unwrap()).collect()
    }

    /// The list of games without a label is made first: one chosen meanwhile stays.
    #[test]
    fn a_label_chosen_while_another_was_fetched_stays() {
        let d = tempfile::tempdir().unwrap();
        let mut game = cart(d.path(), Platform::Snes, 0, Some((60, 40)));
        let label = game.label.take().unwrap();
        assert!(!write(d.path(), &game, &png_of((70, 50)), false).unwrap());
        assert_eq!(std::fs::read(&label).unwrap(), png_of((60, 40)));
    }

    #[test]
    fn a_label_replaced_by_a_whole_run_is_copied_first() {
        let d = tempfile::tempdir().unwrap();
        let game = cart(d.path(), Platform::Snes, 0, Some((60, 40)));
        assert!(write(d.path(), &game, &png_of((70, 50)), true).unwrap());
        assert_eq!(read(&of(d.path(), &game)), [png_of((60, 40))]);
        // The same run again has nothing to save.
        assert!(write(d.path(), &game, &png_of((70, 50)), true).unwrap());
        assert_eq!(read(&of(d.path(), &game)), [png_of((60, 40))]);
        // Without a copy, it stays.
        std::fs::remove_dir_all(d.path().join("Backups")).unwrap();
        std::fs::write(d.path().join("Backups"), b"").unwrap();
        assert!(write(d.path(), &game, &png_of((80, 50)), true).is_err());
        assert_eq!(std::fs::read(make::label_path(d.path(), &game)).unwrap(), png_of((70, 50)));
    }

    #[test]
    fn copies_are_found_in_any_case_and_follow_a_rename() {
        let d = tempfile::tempdir().unwrap();
        let mut game = cart(d.path(), Platform::Snes, 0, Some((60, 40)));
        let label = game.label.take().unwrap();
        let upper = label.with_file_name(format!("{}.PNG", game.stem.to_uppercase()));
        std::fs::rename(&label, upper).unwrap();
        assert!(keep_current(d.path(), &game).unwrap());
        assert_eq!(of(d.path(), &game).len(), 1);
        follow(d.path(), Platform::Snes, &game.stem, "Beta");
        assert!(of(d.path(), &game).is_empty());
        game.stem = "Beta".into();
        assert_eq!(read(&of(d.path(), &game)), [png_of((60, 40))]);
    }
}
