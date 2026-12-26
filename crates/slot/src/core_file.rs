//! The cores that keep a game's save in one file of their own, neither where nor in the shape slot
//! keeps the others: which file it is, whether it is whole, and what one loses by another.

use std::path::Path;

use slot_store::{Core, Platform};

use crate::patch::ups;
use crate::save_backup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreFile {
    /// A Neo Geo romset's, in the shape FinalBurn Neo gives it.
    Romset,
    /// What changed on a Famicom disk, as Nestopia writes it: a UPS patch of the disk.
    Disk,
}

impl CoreFile {
    pub const ALL: [CoreFile; 2] = [CoreFile::Romset, CoreFile::Disk];

    /// `None` for a game whose save slot writes. `rom` is the file the core is given, out of its
    /// `.zip`: Nestopia has the cartridges too.
    pub fn of(core: Core, rom: &Path) -> Option<CoreFile> {
        let disk = || rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("fds"));
        CoreFile::on(core).filter(|file| *file != CoreFile::Disk || disk())
    }

    /// The one `core` may have.
    pub fn on(core: Core) -> Option<CoreFile> {
        CoreFile::ALL.into_iter().find(|file| file.core() == core)
    }

    pub fn core(self) -> Core {
        match self {
            CoreFile::Romset => Core::Fbneo,
            CoreFile::Disk => Core::Nestopia,
        }
    }

    pub fn platform(self) -> Platform {
        match self {
            CoreFile::Romset => Platform::NeoGeo,
            CoreFile::Disk => Platform::Nes,
        }
    }

    pub fn end(self) -> &'static str {
        match self {
            CoreFile::Romset => "fs",
            CoreFile::Disk => "sav",
        }
    }

    /// From the folder of saves the core is given.
    pub fn in_saves(self, stem: &str) -> String {
        match self {
            CoreFile::Romset => format!("fbneo/{stem}.fs"),
            CoreFile::Disk => format!("{stem}.sav"),
        }
    }

    /// From the root of the card.
    pub fn name(self, stem: &str) -> String {
        format!("Saves/{}", self.in_saves(stem))
    }

    /// As far as its shape tells: see [`Self::sums_itself`].
    pub fn is_whole(self, bytes: &[u8]) -> bool {
        match self {
            CoreFile::Romset => romset_is_whole(bytes),
            CoreFile::Disk => ups::is_whole(bytes),
        }
    }

    /// Whether [`Self::is_whole`] never takes a cut one for a whole one.
    pub fn sums_itself(self) -> bool {
        self == CoreFile::Disk
    }

    /// Whether `new` in the place of `old` loses something the player may want back.
    pub fn loses(self, old: &[u8], new: &[u8]) -> bool {
        match self {
            CoreFile::Romset => save_backup::loses(old, new),
            // The core starts from the bare disk when it cannot read the old one.
            CoreFile::Disk => !ups::is_whole(old) || (ups::changes(old) && !ups::changes(new)),
        }
    }
}

/// The core's older format: `FB1 `, `FS1 `, how much follows, then that much. The length is
/// written last: a write that stopped leaves it at zero. The newer one has no such words.
fn romset_is_whole(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8)];
    if !b"FB1 FS1 ".starts_with(head) {
        return true;
    }
    let size = bytes.get(8..12).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]));
    size.is_some_and(|size| size > 0 && (bytes.len() - 12) as u64 >= u64::from(size))
}
