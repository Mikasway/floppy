//! The discs a multi-disc game's .m3u playlists, so the shelf shows the game once, by its .m3u.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::library_check::{Card, Plain, Seen};
use crate::Platform;

/// An .m3u lists a few disc names: anything past this is not read.
const MAX_M3U_BYTES: u64 = 64 * 1024;

/// The names, lowercased, of the files in `dir` itself that the .m3u files of `dir` list.
///
/// Only a bare file name counts: a line naming a subfolder, a parent folder or an absolute
/// path hides nothing, so a playlist can never take a game in another folder off the shelf.
/// An .m3u is never hidden, a hidden .m3u hides nothing, and neither does a playlist whose
/// first disc is missing: the game would not start from it, so its other discs stay shown.
pub(crate) fn discs_listed(platform: Platform, dir: &Path) -> HashSet<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return HashSet::new();
    };
    // A folder can hold any number of files the shelf does not show: their names are not kept.
    let files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| !crate::scan::is_hidden(file) && platform.accepts(file))
        .collect();
    let here = names_of(files.iter().map(PathBuf::as_path));
    let mut discs = HashSet::new();
    for file in &files {
        discs.extend(discs_of(&Plain, dir, file, &here).unwrap_or_default());
    }
    discs
}

/// The names of `files`, lowercased as [`discs_of`] compares them.
pub(crate) fn names_of<'a>(files: impl Iterator<Item = &'a Path>) -> HashSet<String> {
    files.filter_map(|file| Some(file.file_name()?.to_string_lossy().to_lowercase())).collect()
}

/// What the .m3u at `path`, in `dir`, takes off the shelf. Nothing for any other file.
///
/// Only the names found in `here`, those of the folder's files, are kept: the lists of a whole
/// folder are held at once, and one .m3u can name thousands of files that are not there.
pub(crate) fn discs_of(
    card: &dyn Card,
    dir: &Path,
    path: &Path,
    here: &HashSet<String>,
) -> io::Result<HashSet<String>> {
    // Opening a pipe or a device named .m3u could wait forever and freeze the shelf.
    if !is_m3u(path) || crate::scan::is_hidden(path) || card.look(path) == Seen::Absent {
        return Ok(HashSet::new());
    }
    let mut bytes = Vec::new();
    card.open(path)?.take(MAX_M3U_BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut listed = text
        .lines()
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        // RetroArch's `file|label` names a disc with a label after the bar.
        .map(|line| line.split('|').next().unwrap_or(line).trim())
        .peekable();
    let Some(first) = listed.peek() else {
        return Ok(HashSet::new());
    };
    if !is_bare_name(first) || is_m3u(Path::new(first)) || card.look(&dir.join(first)) == Seen::Absent
    {
        return Ok(HashSet::new());
    }
    Ok(listed
        .filter(|name| is_bare_name(name) && !is_m3u(Path::new(name)))
        .map(str::to_lowercase)
        .filter(|name| here.contains(name))
        .collect())
}

pub(crate) fn is_m3u(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u"))
}

fn is_bare_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}
