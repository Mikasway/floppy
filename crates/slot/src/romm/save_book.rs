//! What the RomM server last took of each game's save, kept in `Config/romm_saves.txt`: one line
//! a game, `<sha256> <save id> <rom id> <server>`, tabs between, the rom id followed by `:` and
//! its label for a save that is not the plain one ([`Kind`]). Lost, the saves are sent again
//! and nothing else: the server knows the ones it has.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use super::save_place::Kind;
use crate::save_shelter::Print;
use crate::sync::proto::{hex, unhex};

pub const SAVES: &str = "Config/romm_saves.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    pub print: Print,
    /// The version of the save, on the server.
    pub save_id: u64,
}

/// By server ([`super::links::server_key`]), game there and save of it.
type Key = (String, u64, Kind);

#[derive(Debug, Default)]
pub struct Book(BTreeMap<Key, Agreed>);

impl Book {
    pub fn load(root: &Path) -> Book {
        let bytes = std::fs::read(root.join(SAVES)).unwrap_or_default();
        Book(bytes.split(|b| *b == b'\n').filter_map(parse).collect())
    }

    pub fn of(&self, server: &str, rom_id: u64, kind: Kind) -> Option<&Agreed> {
        self.0.get(&(server.to_string(), rom_id, kind))
    }

    pub fn note(
        &mut self,
        root: &Path,
        server: &str,
        rom_id: u64,
        kind: Kind,
        agreed: Agreed,
    ) -> io::Result<()> {
        self.0.insert((server.to_string(), rom_id, kind), agreed);
        self.save(root)
    }

    /// Drops what was agreed on for a game, if anything was.
    pub fn forget(&mut self, root: &Path, server: &str, rom_id: u64) -> io::Result<()> {
        let before = self.0.len();
        self.0.retain(|(s, id, _), _| !(s == server && *id == rom_id));
        match self.0.len() == before {
            true => Ok(()),
            false => self.save(root),
        }
    }

    fn save(&self, root: &Path) -> io::Result<()> {
        let line = |((server, rom_id, kind), a): (&Key, &Agreed)| {
            let label = match kind {
                Kind::Plain => String::new(),
                kind => format!(":{}", kind.label()),
            };
            format!("{}\t{}\t{rom_id}{label}\t{server}\n", hex(&a.print), a.save_id)
        };
        let text: String = self.0.iter().map(line).collect();
        std::fs::create_dir_all(root.join("Config"))?;
        slot_store::atomic_write(&root.join(SAVES), text.as_bytes())
    }
}

fn parse(line: &[u8]) -> Option<(Key, Agreed)> {
    let mut parts = std::str::from_utf8(line).ok()?.splitn(4, '\t');
    let print = unhex(parts.next()?)?.try_into().ok()?;
    let save_id = parts.next()?.parse().ok()?;
    let game = parts.next()?;
    let (rom_id, kind) = match game.split_once(':') {
        Some((id, label)) => (id, Kind::ALL.into_iter().find(|k| k.label() == label)?),
        None => (game, Kind::Plain),
    };
    let rom_id = rom_id.parse().ok()?;
    Some((
        (parts.next()?.to_string(), rom_id, kind),
        Agreed { print, save_id },
    ))
}
