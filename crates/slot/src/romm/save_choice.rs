//! What becomes of a game's save when the server has one too. Nothing is read or written here.

use super::save_api::Version;
use super::save_book::Agreed;
use crate::save_backup::{blank, loses};
use crate::save_shelter::Print;

/// 2024-01-01: a console with an earlier date does not have the right one.
const EARLIEST: u64 = 1_704_067_200;
/// How far ahead of the server a date may be.
const AHEAD: u64 = 86_400;

/// The save on the card. One that holds nothing is as if there were none.
pub struct Here<'a> {
    pub sav: &'a [u8],
    pub print: Print,
    pub md5: String,
    /// When it was written, in unix seconds.
    pub at: u64,
}

/// What the dates and prints alone say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Nothing,
    /// The same on both sides: noted, for the next change to be told.
    Agreed,
    Send,
    /// The one there is needed to [`choose`].
    Fetch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Send,
    /// The one there takes the place of the one here, copied first.
    Take,
    /// The one here stays and is sent, the one there copied first.
    Keep,
}

/// `there` is the newest version on the server.
pub fn look(agreed: Option<&Agreed>, here: Option<&Here>, there: Option<&Version>) -> Look {
    let changed = here.is_some_and(|h| agreed.map(|a| a.print) != Some(h.print));
    let Some(there) = there else {
        return if changed { Look::Send } else { Look::Nothing };
    };
    let known = agreed.is_some_and(|a| a.save_id == there.id);
    let same = here.is_some_and(|h| h.md5 == there.md5);
    match (known, changed, same) {
        (true, false, true) => Look::Nothing,
        (_, _, true) => Look::Agreed,
        (true, true, _) => Look::Send,
        // Taken off this card.
        (true, false, _) if here.is_none() => Look::Nothing,
        _ => Look::Fetch,
    }
}

/// `theirs` is what `there` holds, and `now` the date of the server.
pub fn choose(
    agreed: Option<&Agreed>,
    here: Option<&Here>,
    there: &Version,
    theirs: &[u8],
    now: u64,
) -> Choice {
    let Some(here) = here else {
        return if blank(theirs) {
            Choice::Nothing
        } else {
            Choice::Take
        };
    };
    if loses(here.sav, theirs) {
        return Choice::Send;
    }
    if agreed.is_some_and(|a| a.print == here.print) {
        return Choice::Take;
    }
    let sound = |at: u64| (EARLIEST..=now.saturating_add(AHEAD)).contains(&at);
    match sound(there.at) && (!sound(here.at) || there.at > here.at) {
        true => Choice::Take,
        false => Choice::Keep,
    }
}
