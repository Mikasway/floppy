//! A game asked for from the server that is on the card already, copied there by hand or before
//! links were noted: which one it is, and its link. A wrong one would send its save as that of
//! another game.

use std::io;
use std::path::Path;

use slot_store::Platform;

use super::card_alias::fold;
use super::links::{self, Link};
use super::save_book::Book;
use super::state_book;
use super::save_send::Games;

/// The game on the card that is the server's.
#[derive(Clone, Debug, PartialEq)]
pub struct Same {
    pub platform: Platform,
    pub stem: String,
    pub size: u64,
}

/// The game of `dir` the server calls `name` and says is of `size` bytes. None when another there
/// goes by the same name with no extension: the two share one save.
pub(super) fn same_game(dir: &Path, platform: Platform, name: &str, size: u64) -> Option<Same> {
    let stem = |path: &Path| path.file_stem().map(|s| fold(&s.to_string_lossy()));
    let files = std::fs::read_dir(dir).ok()?.flatten().map(|f| f.path());
    let mut files = files.filter(|f| platform.accepts(f) && stem(f) == stem(Path::new(name)));
    let (Some(file), None) = (files.next(), files.next()) else {
        return None;
    };
    let meta = std::fs::metadata(&file).ok()?;
    let same = fold(file.file_name()?.to_str()?) == fold(name) && meta.len() == size;
    (same && meta.is_file()).then_some(Same {
        platform,
        stem: file.file_stem()?.to_str()?.to_string(),
        size,
    })
}

/// Notes that `same` is the game `rom_id` of `server`, unless one of the two is linked to another
/// that is still there. Their saves then meet for the first time, whatever was agreed on before.
pub(super) fn link(root: &Path, same: Same, server: &str, rom_id: u64) {
    let Same {
        platform,
        stem,
        size,
    } = same;
    let new = Link {
        rom_id,
        size,
        server: server.to_string(),
        platform,
        stem,
    };
    let mut games = Games::new(root);
    let noted = links::note_if(root, new.clone(), &mut |all| {
        if all.contains(&new) {
            return Ok(false);
        }
        let taken = all.iter().any(|l| {
            let same_game = l.platform == platform && l.stem == new.stem;
            l.server == server && same_game != (l.rom_id == rom_id) && games.holds(l)
        });
        if taken {
            eprintln!("slot: romm: {}: linked to another game, left so", new.stem);
            return Ok(false);
        }
        Book::load(root).forget(root, server, rom_id)?;
        state_book::Book::load(root).forget(root, server, rom_id)?;
        Ok(true)
    });
    if let Err(e) = noted {
        not_noted(&new.stem, &e);
    }
}

pub(super) fn not_noted(stem: &str, e: &io::Error) {
    eprintln!("slot: romm: {stem}: its saves will not be sent: {e}");
}
