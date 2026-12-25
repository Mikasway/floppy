//! A game's save around a link: written and copied as the link begins, written again as it
//! ends, and whether the card then holds it.

use std::path::Path;

use slot_input::Millis;
use slot_store::Platform;

use crate::backup_purge;
use crate::card_log::CardWrites;
use crate::held_saves::{HeldSaves, Job};
use crate::persist;
use crate::save_backup;

/// Where the save a link began with is copied, within the bounds of every copy.
pub const BACKUPS: &str = "Backups/link";

/// How often the save is checked while linked: what is traded is on the other console at once.
pub const LINK_AUTOSAVE_MS: Millis = 5_000;

/// Writes the save and the resume state as a link begins and copies the card's save to
/// [`BACKUPS`]. The card's save then: `None` with none, or when this console's own did not
/// reach it. A copy that fails never stops the link.
pub fn begin(job: Job, held: &HeldSaves, card: &CardWrites) -> Option<Vec<u8>> {
    let (root, platform, stem) = (job.root.clone(), job.platform, job.stem.clone());
    // A core that gave no save may have one the card has not.
    let gave = job.sav.is_some();
    let written = held.write(job, card);
    let name = persist::sav_name(platform, &stem);
    {
        let _one = save_backup::exclusive();
        let kept = held
            .card_in()
            .and_then(|()| save_backup::keep_once(&root, BACKUPS, &name));
        match kept {
            Ok(()) => backup_purge::purge(&root, BACKUPS, &name),
            Err(e) => eprintln!("slot: link: no copy of the save of {stem} kept: {e}"),
        }
    }
    on_card(&root, platform, &stem).filter(|_| gave && written.ok)
}

/// Whose game the core ran as a link ended.
pub enum Game<'a> {
    /// This console's own.
    Own,
    /// The host's, on the joiner of a cable link: the card's save when the link began.
    Hosts { before: Option<&'a [u8]> },
    /// A host whose core is no longer trusted: nobody can vouch for its save.
    Unknown,
}

/// Writes the save and the resume state as a link ends. Whether the save is known to be safe.
pub fn end(job: Job, game: Game, held: &HeldSaves, card: &CardWrites) -> bool {
    let (root, platform, stem) = (job.root.clone(), job.platform, job.stem.clone());
    let sav = job.sav.clone();
    let written = held.write(job, card);
    let ending = match game {
        Game::Own => Ending::Own {
            ok: written.ok,
            sav: sav.as_deref(),
        },
        Game::Hosts { before } => Ending::Joined { before },
        Game::Unknown => return false,
    };
    // A save still waiting for the card is not on it.
    held.is_empty() && safe(ending, on_card(&root, platform, &stem).as_deref())
}

fn on_card(root: &Path, platform: Platform, stem: &str) -> Option<Vec<u8>> {
    persist::read_sav(root, platform, stem).unwrap_or_else(|e| {
        eprintln!("slot: link: the save of {stem} does not read back: {e}");
        None
    })
}

/// What a link's end left of the save.
pub enum Ending<'a> {
    /// The game was this console's: whether its last write landed, and the save it wrote.
    Own { ok: bool, sav: Option<&'a [u8]> },
    /// The game was the host's: the card's save when the link began.
    Joined { before: Option<&'a [u8]> },
}

/// Whether the save read back from the card is the one this console should have. A game with
/// no save, one that never saved, or a save nobody could check is never called safe.
pub fn safe(ending: Ending, on_card: Option<&[u8]>) -> bool {
    let kept = match ending {
        Ending::Own { ok: false, .. } => return false,
        Ending::Own { sav, .. } => sav,
        Ending::Joined { before } => before,
    };
    matches!((kept, on_card), (Some(kept), Some(there)) if !save_backup::blank(kept) && kept == there)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAV: &[u8] = &[7; 32];
    const OTHER: &[u8] = &[8; 32];

    fn own(ok: bool, sav: Option<&[u8]>) -> Ending<'_> {
        Ending::Own { ok, sav }
    }

    #[test]
    fn a_save_written_and_read_back_the_same_is_safe() {
        assert!(safe(own(true, Some(SAV)), Some(SAV)));
    }

    #[test]
    fn a_save_the_card_refused_or_holds_otherwise_is_not_called_safe() {
        assert!(!safe(own(false, Some(SAV)), Some(SAV)), "the write failed");
        assert!(!safe(own(true, Some(SAV)), Some(OTHER)), "another save");
        assert!(!safe(own(true, Some(SAV)), None), "nothing on the card");
    }

    #[test]
    fn a_game_with_no_save_says_nothing_of_one() {
        assert!(!safe(own(true, None), None));
        assert!(!safe(own(true, None), Some(SAV)));
        assert!(!safe(own(true, Some(&[])), Some(&[])));
        assert!(
            !safe(own(true, Some(&[0; 64])), Some(&[0; 64])),
            "never saved"
        );
        assert!(!safe(own(true, Some(&[0xff; 64])), Some(&[0xff; 64])));
        assert!(!safe(Ending::Joined { before: None }, None));
    }

    #[test]
    fn a_joiner_is_safe_only_with_the_save_it_began_with() {
        assert!(safe(Ending::Joined { before: Some(SAV) }, Some(SAV)));
        assert!(!safe(Ending::Joined { before: Some(SAV) }, Some(OTHER)));
        assert!(!safe(Ending::Joined { before: Some(SAV) }, None));
        assert!(!safe(Ending::Joined { before: None }, Some(SAV)));
    }
}
