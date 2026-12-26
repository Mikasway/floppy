//! Where a game keeps its save on the card, and what the server calls it there. Most have one
//! file Floppy writes, `Saves/<CONSOLE>/<name>.sav`. Two cores write their own, in one file too. Neo
//! Geo cartridges and PSP games have several, that go in one zip.

use std::path::Path;

use slot_store::{Core, Platform};

use super::save_pack;
use crate::patch::ups;
use crate::persist::sav_name;
use crate::save_choice::{NEO_GEO, PSP};
use crate::save_shelter::{print, Print};

/// A save the server keeps apart from the others of its game: none is ever put in the place of
/// another, that a core would read as something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The one Floppy writes.
    Plain,
    /// What changed on a Famicom disk, as Nestopia writes it: a UPS patch of the disk.
    Disk,
    /// What a Neo Geo romset keeps, as FinalBurn Neo writes it.
    Romset,
    /// The files Geolith writes for a Neo Geo cartridge.
    NeoGeo,
    /// The folders of a PSP game.
    Psp,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Plain,
        Kind::Disk,
        Kind::Romset,
        Kind::NeoGeo,
        Kind::Psp,
    ];

    /// The `emulator` of its versions on the server.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Plain => "floppy",
            Kind::Disk => "floppy-fds",
            Kind::Romset => "floppy-fbneo",
            Kind::NeoGeo => "floppy-neogeo",
            Kind::Psp => "floppy-psp",
        }
    }

    /// Whether it is several files. Its [`Kind::path`] is then the game, as
    /// [`crate::save_backup::whole`] names it.
    pub fn is_many(self) -> bool {
        matches!(self, Kind::NeoGeo | Kind::Psp)
    }

    /// From the root of the card. A PSP game is known by its number and not by its name.
    pub fn path(self, platform: Platform, stem: &str) -> String {
        match self {
            Kind::Plain => sav_name(platform, stem),
            Kind::Disk => format!("Saves/{stem}.sav"),
            Kind::Romset => format!("Saves/fbneo/{stem}.fs"),
            Kind::NeoGeo => format!("{NEO_GEO}{stem}"),
            Kind::Psp => format!("{PSP}{stem}"),
        }
    }

    /// The core that writes it, when it is not Floppy.
    pub(super) fn written_by(self) -> Option<Core> {
        match self {
            Kind::Plain | Kind::Psp => None,
            Kind::Disk => Some(Core::Nestopia),
            Kind::Romset => Some(Core::Fbneo),
            Kind::NeoGeo => Some(Core::Geolith),
        }
    }

    /// Whether `sav` is whole and says something, as far as its shape tells.
    pub(super) fn is_sound(self, sav: &[u8]) -> bool {
        match self {
            Kind::Plain | Kind::Romset => true,
            Kind::Disk => ups::changes(sav),
            Kind::NeoGeo | Kind::Psp => {
                save_pack::unpack(sav).is_some_and(|parts| save_pack::says_something(&parts))
            }
        }
    }

    /// The print of a save that came, as the one it has once on the card.
    pub(super) fn print(self, sav: &[u8]) -> Print {
        let parts = self.is_many().then(|| save_pack::unpack(sav)).flatten();
        parts.map_or_else(|| print(sav), |parts| save_pack::print_of(&parts))
    }
}

/// The saves of the game in `file` that go to the server.
pub(super) fn kinds(platform: Platform, file: &Path) -> &'static [Kind] {
    let is = |ext: &str| {
        file.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    match platform {
        Platform::NeoGeo if is("zip") => &[Kind::Romset],
        Platform::NeoGeo if is("neo") => &[Kind::NeoGeo],
        Platform::Psp => &[Kind::Psp],
        Platform::NeoGeo | Platform::Port => &[],
        // FCEUmm keeps the whole disk in the plain one.
        Platform::Nes if is("fds") => &[Kind::Plain, Kind::Disk],
        _ => &[Kind::Plain],
    }
}
