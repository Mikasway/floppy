//! The files two cores keep a game's save in by themselves, neither where nor in the shape slot
//! keeps the others: which they are, whether one is whole, and what one loses by another.

use slot_store::{Core, Platform};

use crate::save_backup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreFile {
    /// A Neo Geo romset's, in the shape FinalBurn Neo gives it.
    Romset,
    /// What Geolith keeps of a Neo Geo cartridge: the memory of the cabinet, that of the few
    /// cartridges with one, and the memory card. The CD's `.brm` is no cartridge's.
    Cabinet,
    Cartridge,
    MemoryCard,
}

/// All that Geolith has for a file's name, its end included (`gamename[128]`).
const GEOLITH_NAME: usize = 127;

impl CoreFile {
    pub const ALL: [CoreFile; 4] =
        [CoreFile::Romset, CoreFile::Cabinet, CoreFile::Cartridge, CoreFile::MemoryCard];

    /// Those `core` may write for a game. None for a core whose saves slot writes.
    pub fn of(core: Core) -> &'static [CoreFile] {
        match core {
            Core::Fbneo => &[CoreFile::Romset],
            Core::Geolith => &[CoreFile::Cabinet, CoreFile::Cartridge, CoreFile::MemoryCard],
            _ => &[],
        }
    }

    pub fn core(self) -> Core {
        match self {
            CoreFile::Romset => Core::Fbneo,
            _ => Core::Geolith,
        }
    }

    pub fn platform(self) -> Platform {
        Platform::NeoGeo
    }

    pub fn end(self) -> &'static str {
        match self {
            CoreFile::Romset => "fs",
            CoreFile::Cabinet => "nv",
            CoreFile::Cartridge => "srm",
            CoreFile::MemoryCard => "mcr",
        }
    }

    /// From the folder of saves the core is given.
    pub fn in_memory(self, stem: &str) -> String {
        match self {
            CoreFile::Romset => format!("fbneo/{stem}.fs"),
            _ => format!("{}.{}", geolith_name(stem), self.end()),
        }
    }

    /// From the root of the card.
    pub fn name(self, stem: &str) -> String {
        match self {
            CoreFile::Romset => format!("Saves/{}", self.in_memory(stem)),
            _ => format!("Saves/{}/{}", self.platform().dir_name(), self.in_memory(stem)),
        }
    }

    /// The one length Geolith reads and writes, `None` when the core packs what it saves.
    fn len(self) -> Option<usize> {
        match self {
            CoreFile::Romset => None,
            CoreFile::Cabinet => Some(0x10000),
            CoreFile::Cartridge => Some(0x2000),
            CoreFile::MemoryCard => Some(0x800),
        }
    }

    /// As far as its shape tells: a romset's may be cut without a word.
    pub fn is_whole(self, bytes: &[u8]) -> bool {
        self.len().map_or_else(|| romset_is_whole(bytes), |len| bytes.len() >= len)
    }

    /// Whether `new` in the place of `old` loses something the player may want back. Geolith
    /// starts from nothing when the old one is of another length.
    pub fn loses(self, old: &[u8], new: &[u8]) -> bool {
        let unread = self.len().is_some_and(|len| old.len() != len) && !save_backup::blank(old);
        unread || save_backup::loses(old, new)
    }
}

/// What Geolith calls the saves of `<stem>.neo`: the name cut where it has no more room, then at
/// its last dot, the one of `.neo` when it is still there.
fn geolith_name(stem: &str) -> &str {
    if stem.len() < GEOLITH_NAME {
        return stem;
    }
    let mut end = stem.len().min(GEOLITH_NAME);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let cut = &stem[..end];
    cut.rfind('.').filter(|at| *at > 0).map_or(cut, |at| &cut[..at])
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Against `geo_retro_gamename` of the pinned core, for names up to what a card takes.
    #[test]
    fn a_long_name_is_cut_as_the_core_cuts_it() {
        let core = |file: &str| {
            let cut = &file[..file.len().min(127)];
            match cut.rfind('.') {
                Some(at) if at > 0 => cut[..at].to_owned(),
                _ => cut.to_owned(),
            }
        };
        for len in 1..250 {
            for stem in ["a".repeat(len), format!("a.{}", "b".repeat(len))] {
                assert_eq!(geolith_name(&stem), core(&format!("{stem}.neo")), "{len}");
            }
        }
        assert_eq!(CoreFile::Cabinet.name("Slug"), "Saves/NEOGEO/Slug.nv");
    }

    #[test]
    fn a_cut_save_is_not_whole_and_one_the_core_cannot_read_is_worth_a_copy() {
        for file in CoreFile::of(Core::Geolith) {
            let len = file.len().unwrap();
            assert!(file.is_whole(&vec![1; len]) && !file.is_whole(&vec![1; len - 1]));
            assert!(file.loses(&vec![1; len - 1], &vec![2; len]));
            assert!(!file.loses(&vec![0; len - 1], &vec![2; len]), "nothing was in it");
            assert!(!file.loses(&vec![1; len], &vec![2; len]));
        }
    }
}
