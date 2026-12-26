//! Where a game keeps its save on the card, and what the server calls it there. Most have one
//! file Floppy writes, `Saves/<CONSOLE>/<name>.sav`. Two cores write their own, in one file too.

use std::path::Path;

use slot_store::{Core, Platform};

use crate::patch::ups;
use crate::persist::sav_name;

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
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Plain, Kind::Disk, Kind::Romset];

    /// The `emulator` of its versions on the server.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Plain => "floppy",
            Kind::Disk => "floppy-fds",
            Kind::Romset => "floppy-fbneo",
        }
    }

    /// From the root of the card.
    pub fn path(self, platform: Platform, stem: &str) -> String {
        match self {
            Kind::Plain => sav_name(platform, stem),
            Kind::Disk => format!("Saves/{stem}.sav"),
            Kind::Romset => format!("Saves/fbneo/{stem}.fs"),
        }
    }

    /// The core that writes it, when it is not Floppy.
    pub(super) fn written_by(self) -> Option<Core> {
        match self {
            Kind::Plain => None,
            Kind::Disk => Some(Core::Nestopia),
            Kind::Romset => Some(Core::Fbneo),
        }
    }

    /// Whether `sav` is whole and says something, as far as its shape tells.
    pub(super) fn is_sound(self, sav: &[u8]) -> bool {
        self != Kind::Disk || ups::changes(sav)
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
        Platform::NeoGeo | Platform::Psp | Platform::Port => &[],
        // FCEUmm keeps the whole disk in the plain one.
        Platform::Nes if is("fds") => &[Kind::Plain, Kind::Disk],
        _ => &[Kind::Plain],
    }
}
