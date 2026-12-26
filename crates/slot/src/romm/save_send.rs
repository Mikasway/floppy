//! Goes over the games of the server: sends it the saves it has not had, and takes the ones another
//! console sent it. What becomes of each is for [`super::save_choice`] to say, and [`super::save_take`] writes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};

use super::api::ApiError;
use super::links::{self, Link};
use super::save_api::SaveApi;
use super::save_book::{Agreed, Book};
use super::save_choice::{choose, look, Choice, Here, Look};
use super::save_beside::{self, core_gone};
use super::save_many::{self, Numbers};
use super::save_place::{kinds, Kind};
use super::save_take::{self, keep_theirs_of, Mine};
use crate::save_backup::{blank, exclusive};
use crate::save_shelter::Print;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Every save was looked at.
    Done,
    /// Asked to stop, or the server is not heard: the rest waits for the next pass.
    Cut,
    /// The pairing does not let saves be sent.
    NotAllowed,
}

pub struct Sender {
    /// The saves the server refused, by game there: not sent again until they change.
    refused: HashMap<(u64, Kind), Print>,
    /// The versions there that hold nothing, by game: not fetched again.
    empty: HashMap<(u64, Kind), u64>,
    /// Whether a core is loaded: some write their saves as they go.
    core_loaded: fn() -> bool,
    /// How many saves came in the last pass.
    took: usize,
    numbers: Numbers,
}

impl Default for Sender {
    fn default() -> Sender {
        Sender::with_core(slot_retro::core_loaded)
    }
}

/// One save of a pass.
struct Game<'a> {
    root: &'a Path,
    api: &'a dyn SaveApi,
    halted: &'a dyn Fn() -> bool,
    link: &'a Link,
    kind: Kind,
    core_loaded: fn() -> bool,
    /// From the root of the card.
    path: String,
    cart: Cart,
    /// Its save, as the server and the log call it.
    name: String,
}

impl Sender {
    pub fn with_core(core_loaded: fn() -> bool) -> Sender {
        Sender {
            refused: HashMap::new(),
            empty: HashMap::new(),
            core_loaded,
            took: 0,
            numbers: Numbers::default(),
        }
    }

    pub fn took(&self) -> usize {
        self.took
    }

    pub fn pass(
        &mut self,
        root: &Path,
        server: &str,
        api: &dyn SaveApi,
        halted: &dyn Fn() -> bool,
    ) -> Pass {
        self.took = 0;
        let links = links::load(root).unwrap_or_else(|e| {
            eprintln!("slot: {}: not read: {e}", links::GAMES);
            Vec::new()
        });
        let mut book = Book::load(root);
        let mut games = Games::new(root);
        let psp = self.psp_numbers(links.iter().filter(|l| l.server == server), &mut games);
        for link in links.iter().filter(|l| l.server == server) {
            if halted() {
                return Pass::Cut;
            }
            let Some(file) = games.file(link) else {
                continue;
            };
            for &kind in kinds(link.platform, file) {
                let stem = match kind {
                    Kind::Psp => match psp.get(&link.stem) {
                        Some(number) => number,
                        None => continue,
                    },
                    _ => &link.stem,
                };
                let path = kind.path(link.platform, stem);
                let name = match kind.is_many() {
                    true => format!("{}.zip", link.stem),
                    false => path.rsplit('/').next().unwrap_or_default().to_string(),
                };
                let game = Game {
                    root,
                    api,
                    halted,
                    link,
                    kind,
                    core_loaded: self.core_loaded,
                    cart: cart_of(link, file),
                    name,
                    path,
                };
                if let Err(end) = self.settle(&game, &mut book) {
                    return end;
                }
            }
        }
        Pass::Done
    }

    /// The number of each PSP game linked, by its name. Not one that two of them have: which of the
    /// two a save there is of would not be known.
    fn psp_numbers<'l>(
        &mut self,
        links: impl Iterator<Item = &'l Link>,
        games: &mut Games,
    ) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for link in links.filter(|l| l.platform == Platform::Psp) {
            let Some(file) = games.file(link) else {
                continue;
            };
            match self.numbers.of(file) {
                Ok(Some(number)) => {
                    out.insert(link.stem.clone(), number);
                }
                Ok(None) => {}
                Err(e) => eprintln!("slot: romm: {}: its disc is not read: {e}", link.stem),
            }
        }
        let all: Vec<String> = out.values().cloned().collect();
        out.retain(|_, number| all.iter().filter(|n| *n == number).count() == 1);
        out
    }

    /// Sends or takes the save of one game. An error is what ends the pass.
    fn settle(&mut self, game: &Game, book: &mut Book) -> Result<(), Pass> {
        let (link, name, kind) = (game.link, &game.name, game.kind);
        if kind.written_by().is_some() && !core_gone(game.core_loaded, game.halted) {
            return game.going();
        }
        let mine = match game.mine() {
            Ok(Some(mine)) => mine,
            Ok(None) => return Ok(()),
            Err(e) => {
                eprintln!("slot: romm: {name}: not read, left alone: {e}");
                return Ok(());
            }
        };
        let here = mine.as_ref().filter(|m| !blank(&m.sav) && kind.is_sound(&m.sav));
        let here = here.map(|m| Here {
            sav: &m.sav,
            print: m.print,
            md5: m.md5.clone(),
            at: m.at,
        });
        let listed = match game.api.newest(link.rom_id, kind) {
            Ok(listed) => listed,
            Err(e) => return game.refused(e),
        };
        let agreed = book.of(&link.server, link.rom_id, kind).cloned();
        let there = listed.version.as_ref();
        let (here, agreed) = (here.as_ref(), agreed.as_ref());
        let there = match (look(agreed, here, there), there, here) {
            (Look::Agreed, Some(there), Some(here)) => {
                return game.note(book, here.print, there.id);
            }
            (Look::Send, _, Some(here)) => return self.send(game, book, here),
            (Look::Fetch, Some(there), _) => there,
            _ => return Ok(()),
        };
        if here.is_none() && self.empty.get(&(link.rom_id, kind)) == Some(&there.id) {
            return Ok(());
        }
        let theirs = match game.api.content(there) {
            Ok(theirs) => theirs,
            Err(e) => return game.refused(e),
        };
        let now = listed.now.unwrap_or_else(now);
        let choice = match (game.is_sound(&theirs), here) {
            (true, _) => choose(agreed, here, there, &theirs, now),
            // Nothing a core could read: as if there were none.
            (false, Some(_)) => Choice::Send,
            (false, None) => Choice::Nothing,
        };
        match (choice, here) {
            (Choice::Take, _) => {
                match game.take(mine.as_ref(), &theirs, there.at) {
                    Ok(true) => {
                        self.took += 1;
                        game.note(book, kind.print(&theirs), there.id)
                    }
                    Ok(false) => game.going(),
                    Err(e) => {
                        eprintln!("slot: romm: {name}: the server's was not put here: {e}");
                        Ok(())
                    }
                }
            }
            (Choice::Keep, Some(here)) => {
                game.going()?;
                if let Err(e) = game.keep_theirs(&theirs) {
                    eprintln!("slot: romm: {name}: the server's not copied, none sent: {e}");
                    return Ok(());
                }
                self.send(game, book, here)
            }
            (Choice::Send, Some(here)) => self.send(game, book, here),
            _ => {
                self.empty.insert((link.rom_id, kind), there.id);
                Ok(())
            }
        }
    }

    fn send(&mut self, game: &Game, book: &mut Book, here: &Here) -> Result<(), Pass> {
        let (rom_id, kind) = (game.link.rom_id, game.kind);
        if self.refused.get(&(rom_id, kind)) == Some(&here.print) {
            return Ok(());
        }
        match game.api.send(rom_id, kind, &game.name, here.sav) {
            Ok(save_id) => game.note(book, here.print, save_id),
            Err(e) => {
                game.refused(e)?;
                self.refused.insert((rom_id, kind), here.print);
                Ok(())
            }
        }
    }
}

impl Game<'_> {
    /// The save here, if there is one. `None` when it is not to be touched: something is halfway
    /// through changing it, or the player is to say which it is.
    #[allow(clippy::option_option)]
    fn mine(&self) -> std::io::Result<Option<Option<Mine>>> {
        if !self.kind.is_many() {
            return read(self.root, self.link, self.kind).map(Some);
        }
        let _one = exclusive();
        match save_many::is_settled(self.root, &self.path)? {
            true => save_many::mine(self.root, &self.path).map(Some),
            false => Ok(None),
        }
    }

    /// Whether `theirs` is a save this game could read.
    fn is_sound(&self, theirs: &[u8]) -> bool {
        match self.kind.is_many() {
            true => save_many::open(&self.path, theirs).is_some(),
            false => self.kind.is_sound(theirs),
        }
    }

    /// Copies on the card the server's save that lost to the one here.
    fn keep_theirs(&self, theirs: &[u8]) -> std::io::Result<()> {
        if !self.kind.is_many() {
            return keep_theirs_of(self.root, &self.path, theirs);
        }
        let files = save_many::open(&self.path, theirs).ok_or(std::io::ErrorKind::InvalidData)?;
        save_many::keep_theirs(self.root, &self.path, &files)
    }

    /// Puts the server's save here, if this one is still `seen`.
    fn take(&self, seen: Option<&Mine>, theirs: &[u8], at: u64) -> std::io::Result<bool> {
        let (root, halted) = (self.root, self.halted);
        let (platform, stem) = (self.link.platform, self.link.stem.as_str());
        if self.kind.is_many() {
            let halted =
                || halted() || (self.kind.written_by().is_some() && (self.core_loaded)());
            let files =
                save_many::open(&self.path, theirs).ok_or(std::io::ErrorKind::InvalidData)?;
            return save_many::take(root, &self.cart, &self.path, seen, &files, &halted);
        }
        match self.kind.written_by() {
            None => save_take::take(root, platform, stem, seen, theirs, at, halted),
            Some(core) => {
                let halted = || halted() || (self.core_loaded)();
                let of = (platform, core, stem);
                save_beside::take(root, &self.path, of, seen, theirs, at, &halted)
            }
        }
    }

    /// Ends the pass when a game was put in.
    fn going(&self) -> Result<(), Pass> {
        match (self.halted)() {
            true => Err(Pass::Cut),
            false => Ok(()),
        }
    }

    /// Whether an error of the server ends the pass, or only says no to this game.
    fn refused(&self, e: ApiError) -> Result<(), Pass> {
        refused(&self.name, e)
    }

    /// Notes that both sides have the save of this print.
    fn note(&self, book: &mut Book, print: Print, save_id: u64) -> Result<(), Pass> {
        let (server, rom_id) = (&self.link.server, self.link.rom_id);
        book.note(self.root, server, rom_id, self.kind, Agreed { print, save_id })
            .map_err(|e| {
                // Were it to go on, every pass would send them all again.
                eprintln!("slot: romm: {}: settled, and not noted: {e}", self.name);
                Pass::Cut
            })
    }
}

/// The game of `link`, as the shelf knows it.
pub(super) fn cart_of(link: &Link, file: &Path) -> Cart {
    Cart {
        platform: link.platform,
        stem: link.stem.clone(),
        rom: file.to_path_buf(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// The save of `kind` a game has here. Not for a PSP game, that its link does not tell.
pub(super) fn read(root: &Path, link: &Link, kind: Kind) -> std::io::Result<Option<Mine>> {
    match kind.written_by() {
        _ if kind.is_many() => save_many::mine(root, &kind.path(link.platform, &link.stem)),
        None => save_take::mine(root, link.platform, &link.stem),
        Some(_) => save_beside::mine(root, &kind.path(link.platform, &link.stem)),
    }
}

/// Whether an error of the server ends the pass, or only says no to `name`.
pub(super) fn refused(name: &str, e: ApiError) -> Result<(), Pass> {
    match e {
        ApiError::Client(403) => Err(Pass::NotAllowed),
        ApiError::Client(_) | ApiError::NotFound | ApiError::Truncated => {
            eprintln!("slot: romm: {name}: refused by the server: {e:?}");
            Ok(())
        }
        _ => Err(Pass::Cut),
    }
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// The files of the consoles' folders, each read once.
pub(super) struct Games<'a> {
    root: &'a Path,
    read: Vec<(Platform, Vec<PathBuf>)>,
}

impl<'a> Games<'a> {
    pub(super) fn new(root: &'a Path) -> Games<'a> {
        Games {
            root,
            read: Vec::new(),
        }
    }

    /// Whether the game of `link` is still the one the server gave.
    pub(super) fn holds(&mut self, link: &Link) -> bool {
        self.file(link).is_some()
    }

    /// The file of that game.
    pub(super) fn file(&mut self, link: &Link) -> Option<&Path> {
        let platform = link.platform;
        if !self.read.iter().any(|(p, _)| *p == platform) {
            let dir = self.root.join("Games").join(platform.dir_name());
            let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
            let files = files.map(|f| f.path()).filter(|f| platform.accepts(f));
            self.read.push((platform, files.collect()));
        }
        let files = self.read.iter().find(|(p, _)| *p == platform);
        let mut files = files.into_iter().flat_map(|(_, files)| files);
        let file = files.find(|file| {
            file.file_stem().is_some_and(|s| *s == *link.stem)
                && std::fs::metadata(file).is_ok_and(|m| m.len() == link.size)
        });
        file.map(PathBuf::as_path)
    }
}
