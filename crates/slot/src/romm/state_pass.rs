//! Goes over the games of the server for their resume state, once their saves are settled: sends
//! the one a game was left at, and adds the one of another console to the states of the game. A
//! state holds the save of its moment, so it only goes, and only comes, with that very save. The
//! resume state here is read and never written.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

use slot_store::{read_slot_state, Cart, Core, FsWatch, StateRing, RING_MAX};

use super::api::ApiError;
use super::core_print::Cores;
use super::links::{self, Link};
use super::save_beside::core_gone;
use super::save_book;
use super::save_place::{kinds, Kind};
use super::save_send::{self, Games, Pass};
use super::state_api::{StateApi, There};
use super::state_book::{Book, Entry};
use super::state_pack::{head, pack, unpack, Of};
use crate::save_backup::{blank, exclusive};
use crate::save_shelter::{print, Print};
use crate::sync::files::{mtime_of, MAX_FILE};
use crate::sync::proto::hex;

/// How long after a resume state its save may be written: some cores do as they unload.
const SAVE_AFTER: u64 = 60;

/// The name of the states of this console, one a game: each replaces its last.
pub fn name_of(client_id: &str) -> String {
    format!("floppy-{}.state", hex(&print(client_id.as_bytes())[..4]))
}

pub struct States {
    core_loaded: fn() -> bool,
    cores: Cores,
    /// The resume states read, by game there: not read again until they change.
    read: HashMap<u64, (u64, SystemTime, Print)>,
    /// The ones the server refused, by game there.
    refused: HashMap<u64, Print>,
    /// The states there that are not for the save here, by id: not fetched again until one changes.
    unfit: HashMap<u64, (u64, Of)>,
    /// The sizes said to be too big, by game there.
    big: HashMap<u64, u64>,
    took: usize,
}

impl Default for States {
    fn default() -> States {
        States::with_core(slot_retro::core_loaded)
    }
}

/// One game of a pass.
struct Game<'a> {
    root: &'a Path,
    api: &'a dyn StateApi,
    halted: &'a dyn Fn() -> bool,
    link: &'a Link,
    kind: Kind,
    core: Core,
    core_print: Print,
    ring: StateRing,
}

/// A game as it is on the card.
struct Seen {
    of: Of,
    /// When its save was written.
    saved: u64,
    resume: Option<Resume>,
}

struct Resume {
    print: Print,
    at: u64,
    /// Read only when it may have to be sent.
    state: Option<Vec<u8>>,
}

impl States {
    pub fn with_core(core_loaded: fn() -> bool) -> States {
        States {
            core_loaded,
            cores: Cores::default(),
            read: HashMap::new(),
            refused: HashMap::new(),
            unfit: HashMap::new(),
            big: HashMap::new(),
            took: 0,
        }
    }

    /// How many states came in the last pass.
    pub fn took(&self) -> usize {
        self.took
    }

    /// `name` is [`name_of`] this console.
    pub fn pass(
        &mut self,
        root: &Path,
        server: &str,
        name: &str,
        api: &dyn StateApi,
        halted: &dyn Fn() -> bool,
    ) -> Pass {
        self.took = 0;
        let links = links::load(root).unwrap_or_else(|e| {
            eprintln!("slot: {}: not read: {e}", links::GAMES);
            Vec::new()
        });
        let gb_core = read_slot_state(root).gb_core;
        let saves = save_book::Book::load(root);
        let mut book = Book::load(root);
        let mut games = Games::new(root);
        for link in links.iter().filter(|l| l.server == server) {
            if halted() {
                return Pass::Cut;
            }
            let Some(file) = games.file(link) else {
                continue;
            };
            let cart = Cart {
                platform: link.platform,
                stem: link.stem.clone(),
                rom: file.to_path_buf(),
                label: None,
                title: String::new(),
                code: String::new(),
                shell: None,
                tags: Vec::new(),
            };
            let core = crate::core::installed(root, cart.core(root, gb_core));
            let Some(kind) = kind_of(kinds(link.platform, file), core) else {
                continue;
            };
            let Some(core_print) = self.cores.of(root, core) else {
                continue;
            };
            let game = Game {
                root,
                api,
                halted,
                link,
                kind,
                core,
                core_print,
                ring: StateRing::new(root, link.platform, core, &link.stem),
            };
            if let Err(end) = self.settle(&game, name, &saves, &mut book) {
                return end;
            }
        }
        Pass::Done
    }

    /// An error is what ends the pass.
    fn settle(
        &mut self,
        game: &Game,
        name: &str,
        saves: &save_book::Book,
        book: &mut Book,
    ) -> Result<(), Pass> {
        if !core_gone(self.core_loaded, game.halted) {
            return game.going();
        }
        let (server, rom_id) = (&game.link.server, game.link.rom_id);
        let entry = book.of(server, rom_id).cloned();
        let sent = entry.as_ref().and_then(|e| e.state);
        let seen = match self.look(game, sent) {
            Ok(Some(seen)) => seen,
            Ok(None) => return game.going(),
            Err(e) => {
                eprintln!(
                    "slot: romm: {}: state not read, left alone: {e}",
                    game.link.stem
                );
                return Ok(());
            }
        };
        let now = seen.resume.as_ref().map(|r| r.print);
        let entry = match entry {
            Some(entry) if entry.is_of(&seen.of) => entry,
            // Which build made the one there is not known: the next one will be of this core.
            old => {
                let entry = Entry {
                    core: game.core,
                    core_print: game.core_print,
                    rom_size: game.link.size,
                    state: now,
                    got: old.map_or(0, |e| e.got),
                };
                game.note(book, entry.clone())?;
                entry
            }
        };
        let agreed = saves.of(server, rom_id, game.kind).map(|a| a.print);
        let entry = match &seen.resume {
            // The save first: one the server does not have yet goes before its state.
            Some(resume) if entry.state != now && agreed == seen.of.save => {
                self.send(game, name, &seen, resume, book, entry)?
            }
            _ => entry,
        };
        self.receive(game, name, &seen.of, book, entry)
    }

    /// The game as it is, `None` with a game in or a core still there.
    fn look(&mut self, game: &Game, sent: Option<Print>) -> std::io::Result<Option<Seen>> {
        let _one = exclusive();
        if (game.halted)() || (self.core_loaded)() {
            return Ok(None);
        }
        let (of, saved) = game.of()?;
        let mut seen = Seen {
            of,
            saved,
            resume: None,
        };
        let path = game.resume_path();
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Some(seen)),
            Err(e) => return Err(e),
        };
        if self.too_big(game, meta.len()) {
            return Ok(Some(seen));
        }
        let (rom_id, at) = (game.link.rom_id, mtime_of(&meta));
        let changed = meta.modified()?;
        let known = self
            .read
            .get(&rom_id)
            .filter(|r| (r.0, r.1) == (meta.len(), changed));
        if let Some((_, _, print)) = known.filter(|r| Some(r.2) == sent) {
            let print = *print;
            seen.resume = Some(Resume {
                print,
                at,
                state: None,
            });
            return Ok(Some(seen));
        }
        let mut state = Vec::new();
        std::fs::File::open(&path)?
            .take(MAX_FILE + 1)
            .read_to_end(&mut state)?;
        if state.is_empty() || state.len() as u64 != meta.len() {
            return Ok(Some(seen));
        }
        let print = print(&state);
        self.read.insert(rom_id, (meta.len(), changed, print));
        seen.resume = Some(Resume {
            print,
            at,
            state: Some(state),
        });
        Ok(Some(seen))
    }

    /// Whether `size` is more than goes or comes. Said once for each.
    fn too_big(&mut self, game: &Game, size: u64) -> bool {
        let big = size > MAX_FILE;
        if big && self.big.insert(game.link.rom_id, size) != Some(size) {
            eprintln!("slot: romm: {}: state too big: {size}", game.link.stem);
        }
        big
    }

    fn send(
        &mut self,
        game: &Game,
        name: &str,
        seen: &Seen,
        resume: &Resume,
        book: &mut Book,
        entry: Entry,
    ) -> Result<Entry, Pass> {
        let Some(state) = &resume.state else {
            return Ok(entry);
        };
        let rom_id = game.link.rom_id;
        // A save put there since by hand is not the one it was made with.
        if self.refused.get(&rom_id) == Some(&resume.print)
            || seen.saved > resume.at.saturating_add(SAVE_AFTER)
        {
            return Ok(entry);
        }
        let packed = match pack(&seen.of, resume.at, state) {
            Ok(packed) => packed,
            Err(e) => {
                eprintln!("slot: romm: {}: state not packed: {e}", game.link.stem);
                return Ok(entry);
            }
        };
        if self.too_big(game, packed.len() as u64) {
            return Ok(entry);
        }
        match game.api.send(rom_id, &seen.of.label(), name, &packed) {
            Ok(()) => {
                let entry = Entry {
                    state: Some(resume.print),
                    ..entry
                };
                game.note(book, entry.clone())?;
                Ok(entry)
            }
            Err(e) => {
                game.refused(e)?;
                self.refused.insert(rom_id, resume.print);
                Ok(entry)
            }
        }
    }

    fn receive(
        &mut self,
        game: &Game,
        name: &str,
        of: &Of,
        book: &mut Book,
        entry: Entry,
    ) -> Result<(), Pass> {
        // Nothing of the player's goes to make room.
        if !game.ring.list().is_ok_and(|all| all.len() < RING_MAX) {
            return Ok(());
        }
        let mut all = match game.api.list(game.link.rom_id, &of.label()) {
            Ok(all) => all,
            Err(e) => return game.refused(e),
        };
        all.retain(|t| t.name != name && t.at > entry.got);
        all.sort_by_key(|t| std::cmp::Reverse((t.at, t.id)));
        for there in all {
            game.going()?;
            let known = self.unfit.get(&there.id);
            if known.is_some_and(|(at, seen)| *at == there.at && seen == of) {
                continue;
            }
            if self.too_big(game, there.size) {
                continue;
            }
            let packed = match game.api.content(&there) {
                Ok(packed) => packed,
                Err(e) => {
                    game.refused(e)?;
                    continue;
                }
            };
            let found = head(&packed).filter(|(head, _)| head.of == *of);
            let Some((at, state)) = found.and_then(|(h, body)| Some((h.at, unpack(&h, body)?)))
            else {
                self.unfit.insert(there.id, (there.at, of.clone()));
                continue;
            };
            return self.keep(game, of, &there, at, &state, book, entry);
        }
        Ok(())
    }

    /// Adds a state that came to those of the game, and notes it.
    #[allow(clippy::too_many_arguments)]
    fn keep(
        &mut self,
        game: &Game,
        of: &Of,
        there: &There,
        at: u64,
        state: &[u8],
        book: &mut Book,
        entry: Entry,
    ) -> Result<(), Pass> {
        match game.add(of, at, state, self.core_loaded) {
            Ok(true) => {
                self.took += 1;
                let got = there.at;
                game.note(book, Entry { got, ..entry })
            }
            Ok(false) => game.going(),
            Err(e) => {
                eprintln!(
                    "slot: romm: {}: the server's state was not added: {e}",
                    game.link.stem
                );
                Ok(())
            }
        }
    }
}

/// The save a state of `core` goes with, among those the server has of the game.
fn kind_of(kinds: &[Kind], core: Core) -> Option<Kind> {
    let its = kinds.iter().find(|k| k.written_by() == Some(core));
    its.or(kinds.iter().find(|k| k.written_by().is_none()))
        .copied()
}

impl Game<'_> {
    /// What a state of this game goes with now, and when its save was written.
    fn of(&self) -> std::io::Result<(Of, u64)> {
        let save = save_send::read(self.root, self.link, self.kind)?;
        let save = save.filter(|m| !blank(&m.sav) && self.kind.is_sound(&m.sav));
        let of = Of {
            platform: self.link.platform,
            core: self.core,
            core_print: self.core_print,
            rom_size: self.link.size,
            save: save.as_ref().map(|m| m.print),
        };
        Ok((of, save.map_or(0, |m| m.at)))
    }

    fn resume_path(&self) -> std::path::PathBuf {
        let (dir, core) = (self.link.platform.dir_name(), self.core);
        self.root
            .join(crate::save_choice::resume_path(dir, core, &self.link.stem))
    }

    /// Adds `state`, of the date `at`, to the states of the game. False when a game was put in, the
    /// save is no longer the one of `of` or there is no room: nothing is written then.
    fn add(&self, of: &Of, at: u64, state: &[u8], loaded: fn() -> bool) -> std::io::Result<bool> {
        let card = FsWatch::open(self.root)?;
        let _one = exclusive();
        if (self.halted)() || loaded() || self.of()?.0 != *of {
            return Ok(false);
        }
        let mut taken: Vec<String> = self.ring.list()?.into_iter().map(|e| e.stamp).collect();
        if taken.len() >= RING_MAX {
            return Ok(false);
        }
        taken.extend(self.ring.before_load().map(|e| e.stamp));
        let stamp = free_stamp(&taken, read_slot_state(self.root).zone.local(sane(at)));
        self.ring.push(state, &[], &stamp)?;
        if let Err(e) = card.written() {
            let _ = self.ring.remove(&stamp);
            return Err(e);
        }
        Ok(true)
    }

    fn note(&self, book: &mut Book, entry: Entry) -> Result<(), Pass> {
        let (server, rom_id) = (&self.link.server, self.link.rom_id);
        book.note(self.root, server, rom_id, entry).map_err(|e| {
            eprintln!(
                "slot: romm: {}: state settled, and not noted: {e}",
                self.link.stem
            );
            Pass::Cut
        })
    }

    /// Ends the pass when a game was put in.
    fn going(&self) -> Result<(), Pass> {
        match (self.halted)() {
            true => Err(Pass::Cut),
            false => Ok(()),
        }
    }

    /// Whether an error of the server ends the pass, or only says no to this state.
    fn refused(&self, e: ApiError) -> Result<(), Pass> {
        save_send::refused(&self.link.stem, e)
    }
}

/// A date no later than now: the states made after it would be dated after it too.
fn sane(at: u64) -> i64 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    at.min(now.map_or(0, |d| d.as_secs())) as i64
}

/// The first date from `secs` on that no state has.
fn free_stamp(taken: &[String], secs: i64) -> String {
    let mut stamps = (secs..).map(slot_store::format_stamp);
    stamps.find(|s| !taken.contains(s)).unwrap_or_default()
}
