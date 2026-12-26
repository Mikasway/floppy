//! The copies of a game's save, as the console lists them, and the one the player picks given
//! back. Those of a save of several files are in [`folders`].

use std::fs;
use std::io::{ErrorKind, Result};
use std::path::Path;

use slot_store::{Cart, Platform};

use super::folders::{self, Why};
use super::{found, goes_to, newest_first, put_back, room, Kept};
use crate::persist::read_save_file;
use crate::save_backup::{blank, exclusive, same_file};
use crate::server::on_card;
use crate::server::space::{space, Measure, RESERVE};
use crate::sync::files::{mtime_of, MAX_FILE};

/// Whether all of a game's save there is one file: given back from copies made file by file, a
/// save of several could be made of two.
pub fn in_one_file(platform: Platform) -> bool {
    !matches!(platform, Platform::NeoGeo | Platform::Psp | Platform::Port)
}

#[derive(Debug, Default)]
pub struct Listed {
    /// When the save in place was written, `None` without one.
    pub here: Option<u64>,
    /// The newest first. Neither one that is in place already, nor a blank, nor one twice.
    pub copies: Vec<Kept>,
    /// Why there is no copy to list and never will be.
    pub why: Option<Why>,
}

pub fn list(root: &Path, cart: &Cart) -> Listed {
    let _one = exclusive();
    if !in_one_file(cart.platform) {
        return folders::list(root, cart);
    }
    let (mut all, whole) = found(root, cart);
    if !whole {
        eprintln!("slot: copies: not all of Backups reads, some may be missing from the list");
    }
    all.retain(|copy| copy.state.is_none() && !is_blank(&copy.file));
    newest_first(&mut all);
    let mut copies: Vec<Kept> = Vec::new();
    for copy in all {
        let there = root.join(goes_to(root, cart, &copy));
        let same = |file: &Path| same_file(&copy.file, file).unwrap_or(false);
        if !same(&there) && !copies.iter().any(|c| same(&c.file)) {
            copies.push(copy);
        }
    }
    let sav = format!("Saves/{}/{}.sav", cart.platform.dir_name(), cart.stem);
    let sav = crate::save_place::goes_back_to(root, cart.platform, &cart.stem, &sav);
    let here = fs::metadata(root.join(sav)).ok().filter(|m| m.len() > 0);
    Listed { here: here.map(|m| mtime_of(&m)), copies, why: None }
}

/// One that does not read is listed: only giving it back says so.
pub(crate) fn is_blank(file: &Path) -> bool {
    match fs::metadata(file) {
        Ok(m) if m.len() == 0 => true,
        Ok(m) if m.len() <= MAX_FILE => read_save_file(file).is_ok_and(|sav| blank(&sav)),
        _ => false,
    }
}

/// Puts the copy `id` of [`list`] in place. Failed, the card is as it was.
pub fn give_back(root: &Path, cart: &Cart, id: &str) -> Result<()> {
    give_back_in(root, cart, id, space)
}

fn give_back_in(root: &Path, cart: &Cart, id: &str, measure: Measure) -> Result<()> {
    let _one = exclusive();
    if !in_one_file(cart.platform) {
        return folders::give_back(root, cart, id, measure);
    }
    let (all, _) = found(root, cart);
    let copy = all.iter().find(|c| c.id == id && c.state.is_none());
    let copy = copy.ok_or(ErrorKind::NotFound)?;
    let path = goes_to(root, cart, copy);
    let names: Vec<&str> = path.split('/').collect();
    let dest = on_card(root, &names)?;
    let need = room(root, cart, copy, &path)?;
    if same_file(&copy.file, &dest).unwrap_or(false) {
        return Ok(());
    }
    if measure(root).without(RESERVE).is_some_and(|free| free < need) {
        return Err(ErrorKind::StorageFull.into());
    }
    put_back(root, cart, copy, &path, &dest)?;
    eprintln!("slot: copies: {path} given back from {}", copy.id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_backup::{RESTORE, WEB};
    use crate::server::space::Space;

    #[test]
    fn a_card_without_the_room_changes_nothing() {
        const SAV: &str = "Saves/GBA/Alpha.sav";
        let d = tempfile::tempdir().unwrap();
        let copy = format!("{WEB}/2026-01-02/{SAV}");
        for (path, bytes) in [("Games/GBA/Alpha.gba", "rom"), (SAV, "played"), (&copy, "before")] {
            let path = d.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let cart = slot_store::scan(d.path()).unwrap().remove(0);
        let id = list(d.path(), &cart).copies[0].id.clone();
        fn with(free: u64) -> Space {
            Space { total: 1 << 30, free, largest: None }
        }
        let full = give_back_in(d.path(), &cart, &id, |_| with(RESERVE + 11)).unwrap_err();
        assert_eq!(full.kind(), ErrorKind::StorageFull);
        assert_eq!(fs::read(d.path().join(SAV)).unwrap(), b"played");
        assert!(!d.path().join(RESTORE).exists());
        give_back_in(d.path(), &cart, &id, |_| with(RESERVE + 12)).unwrap();
        assert_eq!(fs::read(d.path().join(SAV)).unwrap(), b"before");
    }

    /// The page put the same one there meanwhile: nothing to write, and nothing to take back.
    #[test]
    fn one_that_is_in_place_already_touches_nothing() {
        const SAV: &str = "Saves/GBA/Alpha.sav";
        const RESUMED: &str = "States/GBA/mgba/Alpha/resume.state";
        let d = tempfile::tempdir().unwrap();
        let copy = format!("{WEB}/2026-01-02/{SAV}");
        for (path, bytes) in [
            ("Games/GBA/Alpha.gba", "rom"),
            (SAV, "before"),
            (&copy, "before"),
            (RESUMED, "moment"),
        ] {
            let path = d.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let cart = slot_store::scan(d.path()).unwrap().remove(0);
        give_back(d.path(), &cart, &format!("web/2026-01-02/{SAV}")).unwrap();
        assert_eq!(fs::read(d.path().join(RESUMED)).unwrap(), b"moment");
        assert!(!d.path().join(RESTORE).exists());
    }
}
