//! The discs a multi-disc game's .m3u playlists, so the shelf shows the game once, by its .m3u.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

/// An .m3u lists a few disc names: anything past this is not read.
const MAX_M3U_BYTES: u64 = 64 * 1024;

/// The names of the files, in `dir` itself, that the .m3u files of `dir` list.
///
/// Only a bare file name counts: a line naming a subfolder, a parent folder or an absolute
/// path hides nothing, so a playlist can never take a game in another folder off the shelf.
/// An .m3u is never hidden, and a file the playlist names but `dir` lacks changes nothing.
pub(crate) fn discs_listed(dir: &Path) -> HashSet<String> {
    let mut discs = HashSet::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return discs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_m3u(&path) {
            continue;
        }
        let mut bytes = Vec::new();
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        if file.take(MAX_M3U_BYTES).read_to_end(&mut bytes).is_err() {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            let name = line.trim_start_matches('\u{feff}').trim();
            if is_bare_name(name) && !is_m3u(Path::new(name)) {
                discs.insert(name.to_string());
            }
        }
    }
    discs
}

fn is_m3u(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u"))
}

fn is_bare_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('#')
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
}
