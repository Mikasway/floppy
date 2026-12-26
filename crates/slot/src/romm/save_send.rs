//! Goes over the games of the server: sends it the saves it has not had, and takes the ones another
//! console sent it. What becomes of each is for [`super::save_choice`] to say, and [`super::save_take`] writes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

use super::api::ApiError;
use super::links::{self, Link};
use super::save_api::SaveApi;
use super::save_book::{Agreed, Book};
use super::save_choice::{choose, look, Choice, Here, Look};
use super::save_take::{keep_theirs, mine, take};
use crate::save_backup::blank;
use crate::save_shelter::{print, Print};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Every save was looked at.
    Done,
    /// Asked to stop, or the server is not heard: the rest waits for the next pass.
    Cut,
    /// The pairing does not let saves be sent.
    NotAllowed,
}

#[derive(Default)]
pub struct Sender {
    /// The saves the server refused, by game there: not sent again until they change.
    refused: HashMap<u64, Print>,
    /// The versions there that hold nothing, by game: not fetched again.
    empty: HashMap<u64, u64>,
    /// How many saves came in the last pass.
    took: usize,
}

/// One game of a pass.
struct Game<'a> {
    root: &'a Path,
    api: &'a dyn SaveApi,
    halted: &'a dyn Fn() -> bool,
    link: &'a Link,
    /// Its save, as the server and the log call it.
    name: String,
}

impl Sender {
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
        for link in links.iter().filter(|l| l.server == server) {
            if halted() {
                return Pass::Cut;
            }
            if !in_one_file(link.platform) || !games.holds(link) {
                continue;
            }
            let game = Game {
                root,
                api,
                halted,
                link,
                name: format!("{}.sav", link.stem),
            };
            if let Err(end) = self.settle(&game, &mut book) {
                return end;
            }
        }
        Pass::Done
    }

    /// Sends or takes the save of one game. An error is what ends the pass.
    fn settle(&mut self, game: &Game, book: &mut Book) -> Result<(), Pass> {
        let (link, name) = (game.link, &game.name);
        let mine = match mine(game.root, link.platform, &link.stem) {
            Ok(mine) => mine,
            Err(e) => {
                eprintln!("slot: romm: {name}: not read, left alone: {e}");
                return Ok(());
            }
        };
        let here = mine.as_ref().filter(|m| !blank(&m.sav)).map(|m| Here {
            sav: &m.sav,
            print: m.print,
            md5: slot_achievements::md5_hex(&m.sav),
            at: m.at,
        });
        let listed = match game.api.newest(link.rom_id) {
            Ok(listed) => listed,
            Err(e) => return game.refused(e),
        };
        let agreed = book.of(&link.server, link.rom_id).cloned();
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
        if here.is_none() && self.empty.get(&link.rom_id) == Some(&there.id) {
            return Ok(());
        }
        let theirs = match game.api.content(there) {
            Ok(theirs) => theirs,
            Err(e) => return game.refused(e),
        };
        let now = listed.now.unwrap_or_else(now);
        match (choose(agreed, here, there, &theirs, now), here) {
            (Choice::Take, _) => {
                let seen = mine.as_ref();
                let put = take(
                    game.root,
                    link.platform,
                    &link.stem,
                    seen,
                    &theirs,
                    there.at,
                    game.halted,
                );
                match put {
                    Ok(true) => {
                        self.took += 1;
                        game.note(book, print(&theirs), there.id)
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
                if let Err(e) = keep_theirs(game.root, link.platform, &link.stem, &theirs) {
                    eprintln!("slot: romm: {name}: the server's not copied, none sent: {e}");
                    return Ok(());
                }
                self.send(game, book, here)
            }
            (Choice::Send, Some(here)) => self.send(game, book, here),
            _ => {
                self.empty.insert(link.rom_id, there.id);
                Ok(())
            }
        }
    }

    fn send(&mut self, game: &Game, book: &mut Book, here: &Here) -> Result<(), Pass> {
        let rom_id = game.link.rom_id;
        if self.refused.get(&rom_id) == Some(&here.print) {
            return Ok(());
        }
        match game.api.send(rom_id, &game.name, here.sav) {
            Ok(save_id) => game.note(book, here.print, save_id),
            Err(e) => {
                game.refused(e)?;
                self.refused.insert(rom_id, here.print);
                Ok(())
            }
        }
    }
}

impl Game<'_> {
    /// Ends the pass when a game was put in.
    fn going(&self) -> Result<(), Pass> {
        match (self.halted)() {
            true => Err(Pass::Cut),
            false => Ok(()),
        }
    }

    /// Whether an error of the server ends the pass, or only says no to this game.
    fn refused(&self, e: ApiError) -> Result<(), Pass> {
        match e {
            ApiError::Client(403) => Err(Pass::NotAllowed),
            ApiError::Client(_) | ApiError::NotFound | ApiError::Truncated => {
                eprintln!("slot: romm: {}: refused by the server: {e:?}", self.name);
                Ok(())
            }
            _ => Err(Pass::Cut),
        }
    }

    /// Notes that both sides have the save of this print.
    fn note(&self, book: &mut Book, print: Print, save_id: u64) -> Result<(), Pass> {
        let (server, rom_id) = (&self.link.server, self.link.rom_id);
        book.note(self.root, server, rom_id, Agreed { print, save_id })
            .map_err(|e| {
                // Were it to go on, every pass would send them all again.
                eprintln!("slot: romm: {}: settled, and not noted: {e}", self.name);
                Pass::Cut
            })
    }
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// Whether a game's save there is the one file `Saves/<CONSOLE>/<name>.sav`, all of it.
fn in_one_file(platform: Platform) -> bool {
    !matches!(platform, Platform::NeoGeo | Platform::Psp | Platform::Port)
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
        let platform = link.platform;
        if !self.read.iter().any(|(p, _)| *p == platform) {
            let dir = self.root.join("Games").join(platform.dir_name());
            let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
            let files = files.map(|f| f.path()).filter(|f| platform.accepts(f));
            self.read.push((platform, files.collect()));
        }
        let files = self.read.iter().find(|(p, _)| *p == platform);
        files.into_iter().flat_map(|(_, files)| files).any(|file| {
            file.file_stem().is_some_and(|s| *s == *link.stem)
                && std::fs::metadata(file).is_ok_and(|m| m.len() == link.size)
        })
    }
}
