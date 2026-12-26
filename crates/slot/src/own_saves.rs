//! What writes a save on the card without slot: another program, or a core that keeps its own
//! files. Which files are a game's, and whether one was left empty or cut.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use slot_store::{Cart, Core, Platform};

/// More than any file read whole here: a disk's changes, a Neo Geo romset's settings.
const READ_MAX: u64 = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer {
    /// PPSSPP, or slot's own core.
    Psp,
    /// The game itself, that `port.sh` runs.
    Port,
    /// Neo Geo cartridges. Only as it closes, played or not.
    Geolith,
    /// Neo Geo romsets. As it closes too.
    Fbneo,
    /// A Famicom disk: what changed on it, as it closes. slot writes its cartridges' saves.
    Nestopia,
    /// While the game runs, some seconds after it saved.
    #[cfg(feature = "nds")]
    MelonDs,
}

impl Writer {
    /// `None` for a game whose save slot writes. `gb_core` is the one chosen for the Game Boy.
    pub fn of(root: &Path, cart: &Cart, gb_core: Core) -> Option<Writer> {
        let is = |ext: &str| cart.rom.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
        let core = || crate::core::installed(root, cart.core(root, gb_core));
        match cart.platform {
            Platform::Psp => Some(Writer::Psp),
            Platform::Port => Some(Writer::Port),
            Platform::NeoGeo => match core() {
                Core::Geolith => Some(Writer::Geolith),
                Core::Fbneo => Some(Writer::Fbneo),
                _ => None,
            },
            Platform::Nes if is("fds") => (core() == Core::Nestopia).then_some(Writer::Nestopia),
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
            Writer::Port | Writer::Nestopia => saves,
            Writer::Geolith => saves.join(Platform::NeoGeo.dir_name()),
            Writer::Fbneo => saves.join("fbneo"),
            #[cfg(feature = "nds")]
            Writer::MelonDs => saves.join(Platform::Nds.dir_name()),
        }
    }

    fn ends(self) -> &'static [&'static str] {
        match self {
            Writer::Psp | Writer::Port => &[],
            Writer::Geolith => &["nv", "srm", "mcr", "brm"],
            Writer::Fbneo => &["fs"],
            Writer::Nestopia => &["sav"],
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
    /// Not even whole by itself.
    broken: bool,
}

/// The files a core has for `stem` now. None for what is not a core.
pub fn kept(root: &Path, writer: Writer, stem: &str) -> Vec<Kept> {
    let dir = writer.dir(root);
    let one = |end: &&'static str| {
        let path = dir.join(format!("{stem}.{end}"));
        let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
        let broken = meta.len() == 0 || !whole(writer, &path);
        Some(Kept { end, size: meta.len(), modified: meta.modified().ok(), broken })
    };
    writer.ends().iter().filter_map(one).collect()
}

/// What its own shape says. What cannot be read, or is of another shape, is not called cut.
fn whole(writer: Writer, path: &Path) -> bool {
    if !matches!(writer, Writer::Fbneo | Writer::Nestopia) {
        return true;
    }
    let Ok(bytes) = slot_ui::plain_file::read(path, READ_MAX) else {
        return true;
    };
    match writer {
        Writer::Nestopia => crate::patch::ups::is_whole(&bytes),
        _ => romset_whole(&bytes),
    }
}

/// `FB1 `, `FS1 `, how much follows, then that much. The length is written last: a write that
/// stopped leaves it at zero.
fn romset_whole(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8)];
    if !b"FB1 FS1 ".starts_with(head) {
        return true;
    }
    let size = bytes.get(8..12).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]));
    size.is_some_and(|size| size > 0 && (bytes.len() - 12) as u64 >= u64::from(size))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    Empty,
    Cut,
}

/// What became of the files since `before`. One that was already damaged is not said again.
pub fn damage(writer: Writer, before: &[Kept], now: &[Kept]) -> Option<Damage> {
    now.iter().find_map(|file| {
        let old = before.iter().find(|old| old.end == file.end);
        if old.is_some_and(|old| old.broken) {
            return None;
        }
        // The two others write packed data, whose length changes.
        let shorter = !matches!(writer, Writer::Fbneo | Writer::Nestopia)
            && old.is_some_and(|old| file.size < old.size);
        match file.size {
            0 => Some(Damage::Empty),
            _ => (file.broken || shorter).then_some(Damage::Cut),
        }
    })
}

/// Whether the core wrote over what was there and added nothing: a full card still takes that. A
/// new file could be cut without anything to tell.
pub fn rewritten(before: &[Kept], now: &[Kept]) -> bool {
    let newer = |file: &Kept| before.iter().any(|old| old.end == file.end && old.modified != file.modified);
    now.len() == before.len() && now.iter().any(newer)
}
