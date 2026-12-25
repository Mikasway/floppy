//! The games brought from the PC that Floppy knows how to start (`System/external/port.sh`).
//!
//! `Games/PORTS/<title>.port` is a line of text naming one of [`KNOWN`]; the game's own files are
//! in the folder of that name beside it. The line is only ever compared with that list.

use std::io::Read;
use std::path::Path;

/// The script that runs them. Its own list of ids must hold every id here.
pub const LAUNCHER: &str = "System/external/port.sh";
/// The SDL they draw with: PPSSPP's, already on the card.
const SDL: &str = "System/PPSSPP/lib/libSDL2-2.0.so.0";
const GAMES: &str = "Games/PORTS";

/// Each game's id, and the files of its folder it cannot start without.
const KNOWN: &[(&str, &[&str])] = &[(
    "blobbyvolley2",
    &["blobby.aarch64", "gptokeyb", "blobby.gptk", "libs/libphysfs.so.1", "gl4es/libGL.so.1"],
)];

/// Longer than any id: the rest of the file is not read.
const MAX_LINE: u64 = 64;

fn known(file: &Path) -> Option<&'static (&'static str, &'static [&'static str])> {
    let mut head = Vec::new();
    std::fs::File::open(file).ok()?.take(MAX_LINE).read_to_end(&mut head).ok()?;
    let line = head.split(|b| *b == b'\n').next()?;
    let id = std::str::from_utf8(line).ok()?.trim_end_matches('\r');
    KNOWN.iter().find(|(known, _)| *known == id)
}

/// The id of the game `file` names, that its folders have too.
pub fn id_of(file: &Path) -> Option<&'static str> {
    known(file).map(|(id, _)| *id)
}

/// What the game of `file` lacks, from the card's root. None: not a game Floppy knows.
pub fn missing(root: &Path, file: &Path) -> Option<Vec<String>> {
    let (id, files) = known(file)?;
    let own = files.iter().map(|f| format!("{GAMES}/{id}/{f}"));
    Some(
        [LAUNCHER, SDL]
            .into_iter()
            .map(String::from)
            .chain(own)
            .filter(|f| !root.join(f).is_file())
            .collect(),
    )
}
