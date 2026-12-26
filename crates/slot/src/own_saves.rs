//! What writes a save on the card without slot: another program, or a core that keeps its own
//! files. Which files are a game's, and whether one was left empty or cut.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use slot_store::{Cart, Core, Platform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer {
    /// PPSSPP, or slot's own core.
    Psp,
    /// The game itself, that `port.sh` runs.
    Port,
    /// Neo Geo cartridges. Only as it closes, played or not.
    Geolith,
    /// While the game runs, some seconds after it saved.
    #[cfg(feature = "nds")]
    MelonDs,
}

impl Writer {
    /// `None` for a game whose save slot writes. `gb_core` is the one chosen for the Game Boy.
    pub fn of(root: &Path, cart: &Cart, gb_core: Core) -> Option<Writer> {
        let core = || crate::core::installed(root, cart.core(root, gb_core));
        match cart.platform {
            Platform::Psp => Some(Writer::Psp),
            Platform::Port => Some(Writer::Port),
            Platform::NeoGeo => match core() {
                Core::Geolith => Some(Writer::Geolith),
                _ => None,
            },
            #[cfg(feature = "nds")]
            Platform::Nds => (core() == Core::MelonDs).then_some(Writer::MelonDs),
            _ => None,
        }
    }

    /// Whether it is a core slot loads, that can write as soon as it has the game.
    pub fn is_core(self) -> bool {
        !matches!(self, Writer::Psp | Writer::Port)
    }

    /// Where a file can be tried, on the way of its saves.
    pub fn dir(self, root: &Path) -> PathBuf {
        let saves = crate::root::saves_dir(root);
        match self {
            // No save goes there.
            Writer::Psp => saves.join("PSP/SYSTEM"),
            Writer::Port => saves,
            Writer::Geolith => saves.join(Platform::NeoGeo.dir_name()),
            #[cfg(feature = "nds")]
            Writer::MelonDs => saves.join(Platform::Nds.dir_name()),
        }
    }

    fn ends(self) -> &'static [&'static str] {
        match self {
            Writer::Psp | Writer::Port => &[],
            Writer::Geolith => &["nv", "srm", "mcr", "brm"],
            #[cfg(feature = "nds")]
            Writer::MelonDs => &["sav"],
        }
    }
}

/// A file a core keeps for a game.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    end: &'static str,
    size: u64,
    modified: Option<SystemTime>,
}

/// The files a core has for `stem` now. None for what is not a core.
pub fn kept(root: &Path, writer: Writer, stem: &str) -> Vec<Kept> {
    let dir = writer.dir(root);
    let one = |end: &&'static str| {
        let path = dir.join(format!("{stem}.{end}"));
        let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
        Some(Kept { end, size: meta.len(), modified: meta.modified().ok() })
    };
    writer.ends().iter().filter_map(one).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    Empty,
    Cut,
}

/// What became of the files since `before`. One that was already empty is not said again.
pub fn damage(before: &[Kept], now: &[Kept]) -> Option<Damage> {
    now.iter().find_map(|file| {
        let old = before.iter().find(|old| old.end == file.end);
        if old.is_some_and(|old| old.size == 0) {
            return None;
        }
        let shorter = old.is_some_and(|old| file.size < old.size);
        match file.size {
            0 => Some(Damage::Empty),
            _ => shorter.then_some(Damage::Cut),
        }
    })
}

/// Whether the core wrote over what was there and added nothing: a full card still takes that. A
/// new file could be cut without anything to tell.
pub fn rewritten(before: &[Kept], now: &[Kept]) -> bool {
    let newer = |file: &Kept| before.iter().any(|old| old.end == file.end && old.modified != file.modified);
    now.len() == before.len() && now.iter().any(newer)
}
