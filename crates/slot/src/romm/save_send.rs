//! Sends the server the saves it has not had yet. Nothing of a save is written on the card.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

use super::api::ApiError;
use super::links::{self, Link};
use super::save_api::SaveApi;
use super::save_book::{Agreed, Book};
use crate::persist::read_sav;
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
}

impl Sender {
    pub fn pass(
        &mut self,
        root: &Path,
        server: &str,
        api: &dyn SaveApi,
        halted: &dyn Fn() -> bool,
    ) -> Pass {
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
            let name = format!("{}.sav", link.stem);
            let sav = match read_sav(root, link.platform, &link.stem) {
                Ok(Some(sav)) if !blank(&sav) => sav,
                Ok(_) => continue,
                Err(e) => {
                    eprintln!("slot: romm: {name}: not read, not sent: {e}");
                    continue;
                }
            };
            let print = print(&sav);
            let known = book.of(server, link.rom_id).map(|a| a.print);
            if known == Some(print) || self.refused.get(&link.rom_id) == Some(&print) {
                continue;
            }
            match api.send(link.rom_id, &name, &sav) {
                Ok(save_id) => {
                    let agreed = Agreed { print, save_id };
                    if let Err(e) = book.note(root, server, link.rom_id, agreed) {
                        // Were it to go on, every pass would send them all again.
                        eprintln!("slot: romm: {name}: sent, and not noted: {e}");
                        return Pass::Cut;
                    }
                }
                Err(ApiError::Client(403)) => return Pass::NotAllowed,
                Err(e @ (ApiError::Client(_) | ApiError::NotFound)) => {
                    eprintln!("slot: romm: {name}: refused by the server: {e:?}");
                    self.refused.insert(link.rom_id, print);
                }
                Err(_) => return Pass::Cut,
            }
        }
        Pass::Done
    }
}

/// Whether a game's save there is the one file `Saves/<CONSOLE>/<name>.sav`, all of it.
fn in_one_file(platform: Platform) -> bool {
    !matches!(platform, Platform::NeoGeo | Platform::Psp | Platform::Port)
}

/// The files of the consoles' folders, each read once.
struct Games<'a> {
    root: &'a Path,
    read: Vec<(Platform, Vec<PathBuf>)>,
}

impl<'a> Games<'a> {
    fn new(root: &'a Path) -> Games<'a> {
        Games {
            root,
            read: Vec::new(),
        }
    }

    /// Whether the game of `link` is still the one the server gave.
    fn holds(&mut self, link: &Link) -> bool {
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
