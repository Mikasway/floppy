//! The games brought from the PC that Floppy knows how to start (`System/external/port.sh`).
//!
//! `Games/PORTS/<title>.port` is a line of text naming one of [`KNOWN`]; the game's own files are
//! in the folder of that name beside it. The line is only ever compared with that list.

use std::io::{self, Read};
use std::path::Path;

use crate::library_check::Source;

/// The script that runs them. Its own list of ids must hold every id here.
pub const LAUNCHER: &str = "System/external/port.sh";
/// The SDL they draw with: PPSSPP's, already on the card.
const SDL: &str = "System/PPSSPP/lib/libSDL2-2.0.so.0";
const GAMES: &str = "Games/PORTS";

/// A game's id, and the files of its folder.
pub(crate) type Known = (&'static str, &'static [&'static str]);

/// Each game's id, and the files of its folder it cannot start without.
const KNOWN: &[Known] = &[
    (
        "blobbyvolley2",
        &["blobby.aarch64", "gptokeyb", "blobby.gptk", "libs/libphysfs.so.1", "gl4es/libGL.so.1"],
    ),
    (
        "PocketMortysTE",
        &[
            "launch.sh",
            "ua_host",
            "base.apk",
            "android_package.json",
            "lib/libil2cpp.so",
            "lib/libmain.so",
            "lib/libunity.so",
            "gptokeyb",
            "exit-hotkey.ini",
        ],
    ),
];

/// Longer than any id: the rest of the file is not read.
const MAX_LINE: u64 = 64;

/// The game a .port names. None: not one Floppy knows.
pub(crate) fn named(file: &mut dyn Source) -> io::Result<Option<&'static Known>> {
    let mut head = Vec::new();
    file.take(MAX_LINE).read_to_end(&mut head)?;
    let line = head.split(|b| *b == b'\n').next().unwrap_or_default();
    let id = std::str::from_utf8(line).unwrap_or_default().trim_end_matches('\r');
    Ok(KNOWN.iter().find(|(known, _)| *known == id))
}

/// The id of the game `file` names, that its folders have too.
pub fn id_of(file: &Path) -> Option<&'static str> {
    let mut file = std::fs::File::open(file).ok()?;
    named(&mut file).ok()?.map(|(id, _)| *id)
}

/// What `game` lacks, from the card's root, by what `there` answers of each.
pub(crate) fn missing(
    root: &Path,
    (id, files): &Known,
    mut there: impl FnMut(&Path) -> bool,
) -> Vec<String> {
    let own = files.iter().map(|f| format!("{GAMES}/{id}/{f}"));
    [LAUNCHER, SDL]
        .into_iter()
        .map(String::from)
        .chain(own)
        .filter(|f| !there(&root.join(f)))
        .collect()
}
