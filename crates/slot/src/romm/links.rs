//! Which game of the RomM server each installed game is, kept in `Config/romm_games.txt`: one
//! line a game, `<rom id> <size> <server> <CONSOLE>/<name>`, tabs between.

use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use slot_store::Platform;

pub const GAMES: &str = "Config/romm_games.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub rom_id: u64,
    /// Of the game's file: another game put there under the same name is not this one.
    pub size: u64,
    /// [`server_key`] of the server the id is from.
    pub server: String,
    pub platform: Platform,
    pub stem: String,
}

/// Stands for a server's address, that is written nowhere but in its own settings.
pub fn server_key(origin: &str) -> String {
    crate::save_shelter::print(origin.as_bytes())[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Held from the read of the file to its write: the page renames while a game lands.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every game known. A line that does not read is left out, and only that one.
pub fn load(root: &Path) -> io::Result<Vec<Link>> {
    match std::fs::read(root.join(GAMES)) {
        Ok(bytes) => Ok(bytes.split(|b| *b == b'\n').filter_map(parse).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn parse(line: &[u8]) -> Option<Link> {
    let mut parts = std::str::from_utf8(line).ok()?.splitn(4, '\t');
    let (rom_id, size) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    let server = parts.next()?.to_string();
    let (dir, stem) = parts.next()?.split_once('/')?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == dir)?;
    (!stem.is_empty()).then(|| Link {
        rom_id,
        size,
        server,
        platform,
        stem: stem.to_string(),
    })
}

/// Notes `link`. The one its game had goes, and so does the one its id had: two games sending
/// their saves as one would each hide the other's.
pub fn note(root: &Path, link: Link) -> io::Result<()> {
    note_if(root, link, &mut |_| Ok(true))
}

/// [`note`], once `allows` has seen the links there are.
pub(super) fn note_if(
    root: &Path,
    link: Link,
    allows: &mut dyn FnMut(&[Link]) -> io::Result<bool>,
) -> io::Result<()> {
    let _one = alone();
    let mut all = load(root)?;
    if !allows(&all)? {
        return Ok(());
    }
    all.retain(|l| {
        !(l.platform == link.platform && l.stem == link.stem
            || l.server == link.server && l.rom_id == link.rom_id)
    });
    all.push(link);
    save(root, &all)
}

/// The game `stem` is now called `to`, or is gone.
pub fn follow(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    let _one = alone();
    let followed = load(root).and_then(|mut all| {
        let is = |l: &Link, stem: &str| l.platform == platform && l.stem == stem;
        let Some(at) = all.iter().position(|l| is(l, stem)) else {
            return Ok(());
        };
        let link = all.remove(at);
        if let Some(to) = to {
            all.retain(|l| !is(l, to));
            all.push(Link {
                stem: to.to_string(),
                ..link
            });
        }
        save(root, &all)
    });
    if let Err(e) = followed {
        eprintln!("slot: {GAMES}: not changed: {e}");
    }
}

fn save(root: &Path, all: &[Link]) -> io::Result<()> {
    let mut text = String::new();
    for l in all.iter().filter(|l| !l.stem.contains(['\n', '\r'])) {
        let dir = l.platform.dir_name();
        let Link {
            rom_id,
            size,
            server,
            stem,
            ..
        } = l;
        text.push_str(&format!("{rom_id}\t{size}\t{server}\t{dir}/{stem}\n"));
    }
    std::fs::create_dir_all(root.join("Config"))?;
    slot_store::atomic_write(&root.join(GAMES), text.as_bytes())
}
