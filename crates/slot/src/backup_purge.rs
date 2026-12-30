//! Keeps the copies set aside from filling the card: of each save, the newest [`KEPT`]
//! stay, and the first of each of the last [`KEPT`] days it changed. A console gone wrong may
//! send any number in one day: that first one is the save from before.

use std::path::Path;

use crate::persist::read_save_file;
use crate::save_backup::{blank, copies, from_root, Copy};
use crate::save_choice::store::Named;

pub const KEPT: usize = 10;

/// Takes away the other copies of `path` (from the root of the card) under `under`. None goes
/// while the card's own save cannot be read, nor the last that is known to hold one, nor one the
/// player is still to choose or not ([`crate::save_choice`]).
pub fn purge(root: &Path, under: &str, path: &str) {
    let own = root.join(path);
    // A state has no shape to know a blank one by, and may be too big to read for nothing.
    // Nor has a file no save comes near in size.
    let len = std::fs::metadata(&own).map_or(0, |m| m.len());
    let is_state = path.starts_with("States/") || len > crate::sync::files::MAX_FILE;
    let any = |file: &Path| std::fs::metadata(file).ok().map(|m| m.len() > 0);
    // Notes, or a list, all taken away: an empty file is what the player left.
    let is_text = path.starts_with("Notes/")
        || ["Config/status.txt", "Config/visibility.txt", "Config/played.txt"].contains(&path);
    let there = match is_state {
        _ if is_text => own.is_file(),
        true => any(&own) == Some(true),
        false => read_save_file(&own).is_ok_and(|sav| !sav.is_empty()),
    };
    if looks_like_a_copy(root, path) || !there {
        return;
    }
    let (mut all, whole) = copies(root, under, path);
    if !whole {
        eprintln!("slot: {under}: not all of it reads, no copy of {path} removed");
        return;
    }
    all.sort_by_key(|c| std::cmp::Reverse(c.at));
    let (kept, mut old) = sort_out(all);
    if old.is_empty() {
        return;
    }
    let named = match Named::read(root) {
        Ok(named) => named,
        Err(e) => {
            eprintln!("slot: {under}: no copy of {path} removed, one may be waited for: {e}");
            return;
        }
    };
    old.retain(|c| from_root(root, &c.path).is_some_and(|copy| !named.has(&copy)));
    let is_blank = |c: &Copy| match is_state {
        true => any(&c.path).map(|any| !any),
        false => read_save_file(&c.path).ok().map(|sav| blank(&sav)),
    };
    let holds = |c: &Copy| is_blank(c) == Some(false);
    // With no save known among the kept ones, the newest that holds one stays too.
    let safe = old.is_empty() || kept.iter().any(holds);
    let spared = if safe {
        None
    } else {
        old.iter().position(holds)
    };
    for (i, copy) in old.iter().enumerate() {
        let goes = match spared {
            Some(at) => i != at,
            None => safe || is_blank(copy) == Some(true),
        };
        if !goes {
            continue;
        }
        let name = copy.path.display();
        match std::fs::remove_file(&copy.path) {
            Ok(()) => {
                eprintln!("slot: {name}: old copy removed");
                drop_empty_dirs(&copy.path, &root.join(under));
            }
            Err(e) => eprintln!("slot: {name}: old copy not removed: {e}"),
        }
    }
}

/// The ones that stay and the ones that may go, from copies sorted newest first.
fn sort_out(all: Vec<Copy>) -> (Vec<Copy>, Vec<Copy>) {
    let days: Vec<String> = all.iter().map(|c| c.day.clone()).collect();
    let (mut kept, mut old) = (Vec::new(), Vec::new());
    let mut seen = 0;
    for (i, copy) in all.into_iter().enumerate() {
        if i == 0 || days[i - 1] != days[i] {
            seen += 1;
        }
        let first = days.get(i + 1) != Some(&days[i]);
        match i < KEPT || (first && seen <= KEPT) {
            true => kept.push(copy),
            false => old.push(copy),
        }
    }
    (kept, old)
}

/// A name another console chose may be the one a copy of another save has.
fn looks_like_a_copy(root: &Path, path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(before, end)| {
        let numbered = !end.is_empty() && end.bytes().all(|b| b.is_ascii_digit());
        // `DATA.1` is a name of its own, with no `DATA` beside it.
        numbered && (Path::new(before).extension().is_some() || root.join(before).exists())
    })
}

/// The folders left empty above `file`, up to `under` and not `under` itself.
pub(crate) fn drop_empty_dirs(file: &Path, under: &Path) {
    for dir in file.ancestors().skip(1).take_while(|d| *d != under) {
        // Refused while anything is in it.
        if std::fs::remove_dir(dir).is_err() {
            return;
        }
    }
}
