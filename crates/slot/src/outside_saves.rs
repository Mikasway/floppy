//! Games that write their saves on the card by themselves: PSP games, in PPSSPP or on slot's own
//! core, and PC games, which `port.sh` runs. slot does not see a write the card refuses them: it
//! looks before the game, and again after it.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Result, Write};
use std::path::Path;

use slot_store::Platform;
use slot_ui::LaunchNotice;

/// Less than this is a full card: a PSP save alone can take hundreds of KiB.
const ROOM: u64 = 1024 * 1024;

/// What slot leaves itself in /run when another program plays the game: its console, its name, then
/// the saves that were empty already. A console turned off during the game loses it.
const NOTE: &str = "slot-outside-saves";
/// The word `port.sh` leaves there about settings the card refused.
const WORD: &str = "slot-unsaved";
const NOTE_MAX: usize = 64 * 1024;

pub const EMPTY: &str = "empty save";

/// A game that saves by itself, from its start to its end.
#[derive(Debug, PartialEq)]
struct Watched {
    platform: Platform,
    stem: String,
    /// Not known when there were too many to write down.
    empty_before: Option<BTreeSet<String>>,
}

pub struct OutsideSaves {
    free: fn(&Path) -> Option<u64>,
    /// The game that was kept out once, and for what: asked for again, it starts.
    warned: Option<(Platform, String, Refusal)>,
    watched: Option<Watched>,
    unsaved: Option<(String, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Refusal {
    Full,
    ReadOnly,
}

impl Default for OutsideSaves {
    fn default() -> Self {
        OutsideSaves { free, warned: None, watched: None, unsaved: None }
    }
}

fn free(root: &Path) -> Option<u64> {
    let space = crate::server::space::space(root);
    (space.total > 0).then_some(space.free)
}

fn saves_by_itself(platform: Platform) -> bool {
    matches!(platform, Platform::Psp | Platform::Port)
}

impl OutsideSaves {
    /// What a test says the card has left.
    pub fn set_free(&mut self, free: fn(&Path) -> Option<u64>) {
        self.free = free;
    }

    /// Why the game is not started, once: the card would not take its save.
    pub fn against(
        &mut self,
        root: &Path,
        platform: Platform,
        stem: &str,
        read_only: bool,
    ) -> Option<LaunchNotice> {
        if !saves_by_itself(platform) {
            return None;
        }
        let refusal = match (self.free)(root) {
            _ if read_only => Refusal::ReadOnly,
            Some(free) if free < ROOM => Refusal::Full,
            _ => return None,
        };
        let asked = Some((platform, stem.to_owned(), refusal));
        if self.warned.take() == asked {
            eprintln!("slot: launch: {stem} starts all the same on a card that takes no save");
            return None;
        }
        eprintln!("slot: launch: {stem} would save on a card that takes nothing: {refusal:?}");
        self.warned = asked;
        Some(match refusal {
            Refusal::Full => LaunchNotice::card_full(stem),
            Refusal::ReadOnly => LaunchNotice::card_locked(stem),
        })
    }

    /// The game goes in.
    pub fn begin(&mut self, root: &Path, platform: Platform, stem: &str) {
        self.warned = None;
        self.watched = saves_by_itself(platform).then(|| Watched {
            platform,
            stem: stem.to_owned(),
            empty_before: match platform {
                Platform::Psp => Some(empty_saves(root)),
                _ => None,
            },
        });
    }

    /// The game comes out before it was played.
    pub fn forget(&mut self) {
        self.watched = None;
    }

    /// Another program plays it, slot stops: the slot started after it looks.
    pub fn leave(&mut self, run: &Path) {
        // What a game before this one left is not about it.
        let _ = std::fs::remove_file(run.join(WORD));
        let Some(game) = self.watched.take() else {
            return;
        };
        let mut note = format!("{}\n{}\n", game.platform.dir_name(), game.stem);
        let head = note.len();
        for path in game.empty_before.iter().flatten() {
            note.push_str(path);
            note.push('\n');
        }
        if note.len() > NOTE_MAX || game.empty_before.is_none() {
            note.truncate(head);
            note.push_str("?\n");
        }
        if let Err(e) = crate::loading_mark::write_new(&run.join(NOTE), &note) {
            eprintln!("slot: could not leave what to look at after {}: {e}", game.stem);
        }
    }

    /// slot is back from another program, or was just turned on.
    pub fn back(&mut self, run: &Path, root: &Path) {
        let word = take(&run.join(WORD));
        let Some(game) = take(&run.join(NOTE)).as_deref().and_then(read_note) else {
            return;
        };
        let cause = match game.platform {
            Platform::Port => word.as_deref().map(|word| match word.trim() {
                "full" => "card full",
                "read-only" => "read only",
                _ => "card error",
            }),
            // It never started: slot plays the game on its own core from now on.
            _ if root.join("System/PPSSPP/broken").exists() => None,
            _ => refused(root, &game),
        };
        self.say(game.stem, cause);
    }

    /// slot's own core is done with the game. `card` is an error when it is not the one the game
    /// was started from.
    pub fn ended(&mut self, root: &Path, card: impl FnOnce() -> Result<()>) {
        let Some(game) = self.watched.take() else {
            return;
        };
        let cause = match card() {
            Ok(()) => refused(root, &game),
            Err(e) => Some(crate::held_saves::cause(&e)),
        };
        self.say(game.stem, cause);
    }

    fn say(&mut self, stem: String, cause: Option<&'static str>) {
        if let Some(cause) = cause {
            eprintln!("slot: {stem}: its last save may not be on the card: {cause}");
            self.unsaved = Some((slot_store::clean_label(&stem).to_string(), cause));
        }
    }

    /// The game whose save the card did not take, for the alarm, and why.
    pub fn unsaved(&self) -> Option<&(String, &'static str)> {
        self.unsaved.as_ref()
    }

    pub fn let_go(&mut self) {
        self.unsaved = None;
    }
}

/// Reads what was left in /run and removes it. A pipe or a huge file put there is only removed.
fn take(path: &Path) -> Option<String> {
    let text = slot_ui::plain_file::read(path, NOTE_MAX as u64);
    std::fs::remove_file(path).ok()?;
    String::from_utf8(text.ok()?).ok()
}

fn read_note(note: &str) -> Option<Watched> {
    let mut lines = note.lines();
    let dir = lines.next()?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == dir)?;
    let stem = lines.next()?.to_owned();
    let empty: BTreeSet<String> = lines.map(str::to_owned).collect();
    let empty_before = (!empty.contains("?")).then_some(empty);
    Some(Watched { platform, stem, empty_before })
}

/// Why a save made during this PSP game is not whole on the card. A write the card refused has
/// taken all the room there was: a full card takes nothing more now.
fn refused(root: &Path, game: &Watched) -> Option<&'static str> {
    if let Err(e) = probe(root) {
        eprintln!("slot: the card takes nothing after {}: {e}", game.stem);
        return Some(crate::held_saves::cause(&e));
    }
    let before = game.empty_before.as_ref()?;
    let new = empty_saves(root).into_iter().find(|path| !before.contains(path))?;
    eprintln!("slot: {new} was left empty");
    Some(EMPTY)
}

/// Writes a small file on the card and removes it. In `SYSTEM/`: no save goes there, and the sync
/// between consoles does not look.
fn probe(root: &Path) -> Result<()> {
    let dir = crate::root::saves_dir(root).join("PSP/SYSTEM");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("slot-room.new");
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let written = std::fs::File::create_new(&path).and_then(|mut f| f.write_all(&[0; 4096]));
    let removed = std::fs::remove_file(&path);
    written.and(removed)
}

/// The empty files of `Saves/PSP/SAVEDATA/<save>/`. What cannot be read is left out.
fn empty_saves(root: &Path) -> BTreeSet<String> {
    let dir = crate::root::saves_dir(root).join("PSP/SAVEDATA");
    let list = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut empty = BTreeSet::new();
    for save in list(&dir) {
        for file in list(&save.path()) {
            if file.metadata().is_ok_and(|m| m.is_file() && m.len() == 0) {
                let (save, file) = (save.file_name(), file.file_name());
                let path = format!("{}/{}", save.to_string_lossy(), file.to_string_lossy());
                // The note has one a line.
                if !path.contains('\n') {
                    empty.insert(path);
                }
            }
        }
    }
    empty
}
