//! What became of each game's resume state, kept in `Config/romm_states.txt`: one line a game,
//! `<sha256 of the core> <core> <size of the game> <sha256 of the state> <date> <rom id> <server>`,
//! tabs between. Lost, no state goes until its game is played again, and one may come twice.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use slot_store::Core;

use super::state_pack::Of;
use crate::save_shelter::Print;
use crate::sync::proto::{hex, unhex};

pub const STATES: &str = "Config/romm_states.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The core the game was on when it was last looked at.
    pub core: Core,
    pub core_print: Print,
    pub rom_size: u64,
    /// The resume state there was then: sent, or of a build nobody knows.
    pub state: Option<Print>,
    /// The server's date of the last state that came. None older comes any more: the player may
    /// have deleted it here.
    pub got: u64,
}

impl Entry {
    /// Whether a state written since was made by the core of `of`.
    pub fn is_of(&self, of: &Of) -> bool {
        (self.core, self.core_print, self.rom_size) == (of.core, of.core_print, of.rom_size)
    }
}

/// By server ([`super::links::server_key`]) and game there.
#[derive(Debug, Default)]
pub struct Book(BTreeMap<(String, u64), Entry>);

impl Book {
    pub fn load(root: &Path) -> Book {
        let bytes = std::fs::read(root.join(STATES)).unwrap_or_default();
        Book(bytes.split(|b| *b == b'\n').filter_map(parse).collect())
    }

    pub fn of(&self, server: &str, rom_id: u64) -> Option<&Entry> {
        self.0.get(&(server.to_string(), rom_id))
    }

    pub fn note(&mut self, root: &Path, server: &str, rom_id: u64, e: Entry) -> io::Result<()> {
        self.0.insert((server.to_string(), rom_id), e);
        self.save(root)
    }

    /// Drops what was noted of a game, if anything was.
    pub fn forget(&mut self, root: &Path, server: &str, rom_id: u64) -> io::Result<()> {
        match self.0.remove(&(server.to_string(), rom_id)) {
            Some(_) => self.save(root),
            None => Ok(()),
        }
    }

    fn save(&self, root: &Path) -> io::Result<()> {
        let line = |((server, rom_id), e): (&(String, u64), &Entry)| {
            let state = e.state.map_or("-".to_string(), |state| hex(&state));
            let (print, core) = (hex(&e.core_print), e.core.as_str());
            let (size, got) = (e.rom_size, e.got);
            format!("{print}\t{core}\t{size}\t{state}\t{got}\t{rom_id}\t{server}\n")
        };
        let text: String = self.0.iter().map(line).collect();
        std::fs::create_dir_all(root.join("Config"))?;
        slot_store::atomic_write(&root.join(STATES), text.as_bytes())
    }
}

fn parse(line: &[u8]) -> Option<((String, u64), Entry)> {
    let line = std::str::from_utf8(line).ok()?;
    let [print, core, size, state, got, rom_id, server] =
        line.splitn(7, '\t').collect::<Vec<_>>()[..]
    else {
        return None;
    };
    let sum = |text: &str| -> Option<Print> { unhex(text)?.try_into().ok() };
    let entry = Entry {
        core: Core::ALL.into_iter().find(|c| c.as_str() == core)?,
        core_print: sum(print)?,
        rom_size: size.parse().ok()?,
        state: match state {
            "-" => None,
            state => Some(sum(state)?),
        },
        got: got.parse().ok()?,
    };
    Some(((server.to_string(), rom_id.parse().ok()?), entry))
}
