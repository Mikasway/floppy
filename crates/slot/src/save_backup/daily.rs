//! The save as it was before the first game of the day: playing writes over it and keeps no copy.
//! Once a day at most, only when it is not the last copy already, and beside the launch, that goes
//! on without it after [`LIMIT`].
//!
//! The day is the one of the console's clock (UTC, as every copy is named). A clock that was
//! changed, back or on, gives another day, so another copy, dated after the last as any other. A
//! clock that starts again at the same date each time gives one day only: one copy till it is set.

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use slot_store::Cart;

use super::whole::{self, MOST};
use super::{copies, exclusive_paced, keep_and_check, pace, same_file};
use crate::backup_purge::purge;
use crate::persist::sav_name;
use crate::save_place::goes_back_to;
use crate::save_restore::list::{in_one_file, is_blank};
use crate::save_restore::{found, newest_first};
use crate::server::space::{space, Measure, RESERVE};
use crate::sync::files::{day, mtime_of};

/// Where a save goes before the first game of the day. On its own: no copy made for another
/// reason ever leaves to make room for these.
pub const PLAY: &str = "Backups/play";

/// How long a launch may wait, from when the game goes in.
pub const LIMIT: Duration = Duration::from_secs(2);

/// The copy being made while the game goes in.
pub struct DayCopy {
    /// Nothing ever comes: it closes when the copy is over.
    over: Receiver<()>,
    end: Instant,
}

impl DayCopy {
    /// `here` says whether the card is still the one slot started with: nothing goes on another.
    pub fn start(root: &Path, cart: &Cart, here: Result<()>) -> Option<DayCopy> {
        let end = Instant::now() + LIMIT;
        if let Err(e) = here {
            eprintln!("slot: copies: {} not kept before playing: {e}", cart.stem);
            return None;
        }
        let (open, over) = channel();
        let (root, cart) = (root.to_path_buf(), cart.clone());
        let work = move || {
            let _open = open;
            before_play(&root, &cart, end);
        };
        match std::thread::Builder::new().name("save-day-copy".into()).spawn(work) {
            Ok(_) => Some(DayCopy { over, end }),
            Err(e) => {
                eprintln!("slot: copies: none made before playing: {e}");
                None
            }
        }
    }

    /// To call before anything may write the save. Never past [`LIMIT`].
    pub fn wait(self) {
        let _ = self.over.recv_timeout(self.end.saturating_duration_since(Instant::now()));
    }
}

/// Makes the copy of the day, when one is due, or stops at `end`. Whatever happens, the save stays
/// as it is.
pub fn before_play(root: &Path, cart: &Cart, end: Instant) {
    let made = pace::within(end, || {
        let _one = exclusive_paced()?;
        keep(root, cart, space)
    });
    match made {
        Ok(false) => {}
        Ok(true) => eprintln!("slot: copies: {} kept before playing", cart.stem),
        Err(e) => eprintln!("slot: copies: {} not kept before playing: {e}", cart.stem),
    }
}

/// Whether a copy was made. For who holds [`super::exclusive`].
fn keep(root: &Path, cart: &Cart, measure: Measure) -> Result<bool> {
    if !in_one_file(cart.platform) {
        let game = whole::game_for(root, cart)?;
        let game = game.ok_or_else(|| Error::other("its image does not say which game it is"))?;
        return whole::keep_of_day(root, &game, measure);
    }
    let path = goes_back_to(root, cart.platform, &cart.stem, &sav_name(cart.platform, &cart.stem));
    let file = root.join(&path);
    let size = match fs::metadata(&file) {
        Ok(meta) => meta.len(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let last = copies(root, PLAY, &path).0.into_iter().max_by_key(|copy| copy.at);
    if last.is_some_and(|c| of_today(c.at, fs::metadata(&c.path).map_or(0, |m| mtime_of(&m)))) {
        return Ok(false);
    }
    if size > MOST {
        return Err(ErrorKind::FileTooLarge.into());
    }
    if is_blank(&file) {
        return Ok(false);
    }
    let mut all = found(root, cart).0;
    all.retain(|copy| copy.state.is_none());
    newest_first(&mut all);
    if all.first().is_some_and(|copy| same_file(&file, &copy.file).unwrap_or(false)) {
        return Ok(false);
    }
    if measure(root).without(RESERVE).is_some_and(|free| free < size) {
        return Err(ErrorKind::StorageFull.into());
    }
    pace::check()?;
    // One file: soon over, and left unchecked it would still be listed.
    pace::to_the_end(|| keep_and_check(root, PLAY, &path))?;
    purge(root, PLAY, &path);
    Ok(true)
}

/// Whether a copy dated `at`, whose file was written at `mtime`, is of this day. After a clock that
/// went back the date is one still to come; the file has the day it really was.
pub(super) fn of_today(at: u64, mtime: u64) -> bool {
    let today = day(super::now());
    [at, mtime].into_iter().any(|time| day(time) == today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::space::Space;

    /// A copy never takes the room a game needs to save.
    #[test]
    fn a_full_card_makes_none() {
        for (rom, sav) in [
            ("Games/GBA/Alpha.gba", "Saves/GBA/Alpha.sav"),
            ("Games/NEOGEO/mslug.neo", "Saves/NEOGEO/mslug.nv"),
        ] {
            let d = tempfile::tempdir().unwrap();
            for (path, bytes) in [(rom, "rom"), (sav, "played")] {
                let path = d.path().join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
            let cart = slot_store::scan(d.path()).unwrap().remove(0);
            fn with(free: u64) -> Space {
                Space { total: 1 << 30, free, largest: None }
            }
            let full = keep(d.path(), &cart, |_| with(RESERVE + 5)).unwrap_err();
            assert_eq!(full.kind(), ErrorKind::StorageFull, "{rom}");
            assert!(!d.path().join("Backups").exists(), "{rom}");
            assert!(keep(d.path(), &cart, |_| with(RESERVE + 6)).unwrap(), "{rom}");
            assert_eq!(fs::read(d.path().join(sav)).unwrap(), b"played", "{rom}");
        }
    }
}
