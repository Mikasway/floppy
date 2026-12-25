//! The discs a multi-disc game's .m3u playlists, so the shelf shows the game once, by its .m3u.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

/// An .m3u lists a few disc names: anything past this is not read.
const MAX_M3U_BYTES: u64 = 64 * 1024;

/// The names, lowercased, of the files in `dir` itself that the .m3u files of `dir` list.
///
/// Only a bare file name counts: a line naming a subfolder, a parent folder or an absolute
/// path hides nothing, so a playlist can never take a game in another folder off the shelf.
/// An .m3u is never hidden, a hidden .m3u hides nothing, and neither does a playlist whose
/// first disc is missing: the game would not start from it, so its other discs stay shown.
pub(crate) fn discs_listed(dir: &Path) -> HashSet<String> {
    let mut discs = HashSet::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return discs;
    };
    for entry in entries.flatten() {
        discs.extend(discs_of(dir, &entry.path()));
    }
    discs
}

/// What the .m3u at `path`, in `dir`, takes off the shelf. Nothing for any other file.
pub(crate) fn discs_of(dir: &Path, path: &Path) -> Vec<String> {
    // Opening a pipe or a device named .m3u could wait forever and freeze the shelf.
    if !is_m3u(path) || crate::scan::is_hidden(path) || !path.is_file() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    if file.take(MAX_M3U_BYTES).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut listed = text
        .lines()
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        // RetroArch's `file|label` names a disc with a label after the bar.
        .map(|line| line.split('|').next().unwrap_or(line).trim())
        .peekable();
    let Some(first) = listed.peek() else {
        return Vec::new();
    };
    if !is_bare_name(first) || is_m3u(Path::new(first)) || !dir.join(first).is_file() {
        return Vec::new();
    }
    listed
        .filter(|name| is_bare_name(name) && !is_m3u(Path::new(name)))
        .map(str::to_lowercase)
        .collect()
}

fn is_m3u(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u"))
}

fn is_bare_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}
