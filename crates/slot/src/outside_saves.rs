//! Games whose saves slot does not write: another program or the core does ([`Writer`]). slot does
//! not see a write the card refuses them: it looks before the game, and again after it.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Result, Write};
use std::path::Path;

use slot_store::Platform;
use slot_ui::LaunchNotice;

use crate::own_saves::{damage, kept, rewritten, Damage, Kept, Writer};

/// Less than this is a full card: a PSP save alone can take hundreds of KiB.
const ROOM: u64 = 1024 * 1024;

/// What slot leaves itself in /run when another program plays the game: its console, its name, then
/// the saves that were empty already. A console turned off during the game loses it.
const NOTE: &str = "slot-outside-saves";
/// The word `port.sh` leaves there about settings the card refused.
const WORD: &str = "slot-unsaved";
const NOTE_MAX: usize = 64 * 1024;

pub const EMPTY: &str = "empty save";
const FULL: &str = "card full";

/// A game that saves by itself, from its start to its end.
#[derive(Debug, PartialEq)]
struct Watched {
    writer: Writer,
    stem: String,
    /// What a core of slot's had for it, and whether the game was played at all.
    before: Vec<Kept>,
    played: bool,
    /// Not known when there were too many to write down.
    empty_before: Option<BTreeSet<String>>,
}

pub struct OutsideSaves {
    free: fn(&Path) -> Option<u64>,
    probe: fn(&Path) -> Result<()>,
    /// The game that was kept out once, and for what: asked for again, it starts.
    warned: Option<(Writer, String, Refusal)>,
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
        OutsideSaves { free, probe, warned: None, watched: None, unsaved: None }
    }
}

fn free(root: &Path) -> Option<u64> {
    let space = crate::server::space::space(root);
    (space.total > 0).then_some(space.free)
}

impl OutsideSaves {
    /// What a test says the card has left.
    pub fn set_free(&mut self, free: fn(&Path) -> Option<u64>) {
        self.free = free;
    }

    /// What a test says of a small file written in the folder of the saves.
    pub fn set_probe(&mut self, probe: fn(&Path) -> Result<()>) {
        self.probe = probe;
    }

    /// Why the game is not started, once: the card would not take its save.
    pub fn against(
        &mut self,
        root: &Path,
        writer: Option<Writer>,
        stem: &str,
        read_only: bool,
    ) -> Option<LaunchNotice> {
        let writer = writer?;
        let refusal = match (self.free)(root) {
            _ if read_only => Refusal::ReadOnly,
            Some(free) if free < ROOM => Refusal::Full,
            _ => return None,
        };
        let asked = Some((writer, stem.to_owned(), refusal));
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
    pub fn begin(&mut self, root: &Path, writer: Option<Writer>, stem: &str) {
        self.warned = None;
        self.watched = writer.map(|writer| Watched {
            writer,
            stem: stem.to_owned(),
            before: kept(root, writer, stem),
            played: true,
            empty_before: (writer == Writer::Psp).then(|| empty_saves(root)),
        });
    }

    /// The game comes out before it was played. A core that had it already may write its files all
    /// the same, and damage them.
    pub fn forget(&mut self) {
        self.watched = self.watched.take().filter(|game| game.writer.is_core());
        if let Some(game) = &mut self.watched {
            game.played = false;
        }
    }

    /// Another program plays it, slot stops: the slot started after it looks.
    pub fn leave(&mut self, run: &Path) {
        let Some(game) = self.watched.take() else {
            return;
        };
        let platform = match game.writer {
            Writer::Psp => Platform::Psp,
            Writer::Port => Platform::Port,
            // No other program plays the others.
            _ => return,
        };
        let mut note = format!("{}\n{}\n", platform.dir_name(), game.stem);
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
        // Even with no game to name: it would be taken for the next one's.
        let word = take(&run.join(WORD));
        let Some(game) = take(&run.join(NOTE)).as_deref().and_then(read_note) else {
            return;
        };
        let cause = match game.writer {
            Writer::Port => word.as_deref().map(|word| match word.trim() {
                "full" => "card full",
                "read-only" => "read only",
                _ => "card error",
            }),
            // It never started: slot plays the game on its own core from now on.
            _ if root.join("System/PPSSPP/broken").exists() => None,
            _ => self.refused(root, &game),
        };
        self.say(game.stem, cause);
    }

    /// slot's own core is closed: some write only then. `card` is an error when it is not the one
    /// the game was started from.
    pub fn ended(&mut self, root: &Path, card: impl FnOnce() -> Result<()>) {
        let Some(game) = self.watched.take() else {
            return;
        };
        let cause = match card() {
            Ok(()) => self.refused(root, &game),
            Err(e) => game.played.then(|| crate::held_saves::cause(&e)),
        };
        self.say(game.stem, cause);
    }

    /// Why a save made during this game is not whole on the card. A write the card refused has
    /// taken all the room there was: a full card takes nothing more now.
    fn refused(&self, root: &Path, game: &Watched) -> Option<&'static str> {
        let now = kept(root, game.writer, &game.stem);
        let damage = damage(game.writer, &game.before, &now).or_else(|| left_empty(root, game));
        if let Some(damage) = damage {
            eprintln!("slot: {}: a save was left damaged: {damage:?}", game.stem);
        }
        if let Err(e) = (self.probe)(&game.writer.dir(root)) {
            let cause = crate::held_saves::cause(&e);
            let whole = damage.is_none()
                && (!game.played || (cause == FULL && rewritten(&game.before, &now)));
            eprintln!("slot: the card takes nothing after {}: {e}", game.stem);
            return (!whole).then_some(cause);
        }
        damage.map(|damage| match damage {
            Damage::Empty => EMPTY,
            Damage::Cut => "card error",
        })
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
    let writer = match dir {
        _ if dir == Platform::Psp.dir_name() => Writer::Psp,
        _ if dir == Platform::Port.dir_name() => Writer::Port,
        _ => return None,
    };
    let stem = lines.next()?.to_owned();
    let empty: BTreeSet<String> = lines.map(str::to_owned).collect();
    let empty_before = (!empty.contains("?")).then_some(empty);
    Some(Watched { writer, stem, before: Vec::new(), played: true, empty_before })
}

/// Writes a small file on the card and removes it. The sync between consoles does not look at a
/// name that starts with a dot.
fn probe(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(".slot-room.new");
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let written = std::fs::File::create_new(&path).and_then(|mut f| f.write_all(&[0; 4096]));
    let removed = std::fs::remove_file(&path);
    written.and(removed)
}

/// Whether a PSP save is empty that was not before.
fn left_empty(root: &Path, game: &Watched) -> Option<Damage> {
    let before = game.empty_before.as_ref()?;
    let new = empty_saves(root).into_iter().find(|path| !before.contains(path))?;
    eprintln!("slot: {new} was left empty");
    Some(Damage::Empty)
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
