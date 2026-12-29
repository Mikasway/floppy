//! Mending a .cue or an .m3u whose line names a file that is there under another spelling: other
//! capitals, or accents written the other way (one character, or a letter and its mark). Nothing
//! looser is ever taken for the same name, and only the names in the sheet change: no file of the
//! game is renamed, moved or removed.
//!
//! [`plan_repair`] only reads. [`repair`] writes, after the player saw the plan: it looks again,
//! has the sheet copied, and puts the new one in its place in one go.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::ops::Range;
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

use crate::library_check::{bare, cue_file, ext, inside, m3u_disc, MAX_CUE_FILES, MAX_SHEET_BYTES};
use crate::atomic::atomic_write_if;
use crate::{plain_file, Blocker, FsWatch};

/// Files looked at in the sheet's folder: past this, nothing is certain.
const MAX_ENTRIES: usize = 50_000;

/// One line of the sheet, and the name it is to have.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LineRepair {
    /// From 1, as an editor counts them.
    pub number: usize,
    pub before: String,
    pub after: String,
}

impl LineRepair {
    /// Whether the accents are written as one character, before and after, when that differs.
    pub fn accents(&self) -> Option<[bool; 2]> {
        let joined = |s: &str| s.nfc().eq(s.chars());
        let both = [&self.before, &self.after].map(|s| joined(s));
        (both[0] != both[1]).then_some(both)
    }

    /// The letters whose capital differs, before and after.
    pub fn letters(&self) -> Vec<[char; 2]> {
        let both = self.before.nfc().zip(self.after.nfc());
        both.filter(|(b, a)| b != a).map(|(b, a)| [b, a]).collect()
    }
}

/// What a sheet is and would become.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SheetRepair {
    pub path: PathBuf,
    pub lines: Vec<LineRepair>,
    original: Vec<u8>,
    repaired: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepairEnd {
    Done,
    /// The sheet or its folder is not what the plan was made from: nothing was written.
    Changed,
    /// The sheet could not be copied first: nothing was written.
    NoCopy,
    /// The card did not take the new sheet, or does not say it did.
    NotWritten,
}

/// How to mend the sheet that names the file `blocker` says is missing. None when there is any
/// doubt: that file has no other spelling beside the sheet, or several.
pub fn plan_repair(root: &Path, blocker: &Blocker) -> Option<SheetRepair> {
    let (sheet, missing, folder) = match blocker {
        Blocker::CueFile { cue, file, folder, .. } => (cue, file, folder),
        // That folder is the disc's. A list is a game of its console, in "Games/PS1/": of a disc
        // deeper than that, the list is not the one beside it.
        Blocker::M3uDisc { m3u, disc, folder } if folder.matches('/').count() == 2 => {
            (m3u, disc, folder)
        }
        _ => return None,
    };
    plan(root, &root.join(folder).join(sheet))
        .inspect_err(|e| eprintln!("slot: repair: {sheet}: {e}"))
        .ok()?
        .filter(|plan| plan.lines.iter().any(|line| line.before == *missing))
}

/// Writes `seen`, the plan the player agreed to. `keep` copies the file it is given out of harm's
/// way, and only says yes once the copy is on the card.
pub fn repair(
    root: &Path,
    seen: &SheetRepair,
    keep: impl FnOnce(&Path) -> io::Result<()>,
) -> RepairEnd {
    repair_by(root, seen, keep, |path, bytes, still| atomic_write_if(path, bytes, still))
}

fn repair_by(
    root: &Path,
    seen: &SheetRepair,
    keep: impl FnOnce(&Path) -> io::Result<()>,
    write: impl FnOnce(&Path, &[u8], &dyn Fn() -> io::Result<()>) -> io::Result<()>,
) -> RepairEnd {
    let told = |what: &str, e: io::Error| eprintln!("slot: repair: {what}: {e}");
    if !matches!(plan(root, &seen.path), Ok(Some(now)) if now == *seen) {
        return RepairEnd::Changed;
    }
    if let Err(e) = keep(&seen.path) {
        told("no copy", e);
        return RepairEnd::NoCopy;
    }
    let holds = |bytes: &[u8]| Ok(plain_file::read(&seen.path, MAX_SHEET_BYTES)? == bytes);
    // Asked last, as the new sheet takes its place: the web page may send another meanwhile.
    let changed = Cell::new(false);
    let still = || {
        changed.set(!holds(&seen.original).unwrap_or(false));
        match changed.get() {
            true => Err(io::Error::other("the sheet changed")),
            false => Ok(()),
        }
    };
    let written = FsWatch::open(root).and_then(|card| {
        write(&seen.path, &seen.repaired, &still)?;
        card.written()?;
        holds(&seen.repaired)
    });
    match written {
        Ok(true) => RepairEnd::Done,
        Ok(false) => RepairEnd::NotWritten,
        Err(_) if changed.get() => RepairEnd::Changed,
        Err(e) => {
            told("not written", e);
            RepairEnd::NotWritten
        }
    }
}

/// Two spellings of one name have the same key.
fn key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase().nfc().collect()
}

struct Named<'a> {
    number: usize,
    at: Range<usize>,
    name: &'a str,
}

/// The files a sheet names, by the check's own reading of a line. A line in another encoding is
/// left alone.
fn names(bytes: &[u8], in_line: fn(&str) -> Option<&str>) -> Vec<Named<'_>> {
    let mut out = Vec::new();
    let (mut start, mut number) = (0, 1);
    for line in bytes.split_inclusive(|b| matches!(b, b'\n' | b'\r')) {
        let text = std::str::from_utf8(line).unwrap_or_default();
        if let Some(name) = in_line(text.trim_start_matches('\u{feff}').trim()) {
            let from = start + (name.as_ptr() as usize - line.as_ptr() as usize);
            out.push(Named { number, at: from..from + name.len(), name });
        }
        start += line.len();
        // Of a "\r\n", only the second ends the line.
        let half = line.ends_with(b"\r") && bytes.get(start) == Some(&b'\n');
        number += usize::from(!half);
    }
    out
}

fn is_absent(path: &Path) -> io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// The names of the plain files of `dir`, by their key. An error when some are not known.
fn files_in(dir: &Path) -> io::Result<HashMap<String, Vec<String>>> {
    let mut files: HashMap<String, Vec<String>> = HashMap::new();
    for (n, entry) in std::fs::read_dir(dir)?.enumerate() {
        if n == MAX_ENTRIES {
            return Err(io::Error::other("too many files beside it"));
        }
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            files.entry(key(&name)).or_default().push(name);
        }
    }
    Ok(files)
}

fn plan(root: &Path, path: &Path) -> io::Result<Option<SheetRepair>> {
    let in_line = match ext(path).as_str() {
        "cue" => cue_file,
        "m3u" => m3u_disc,
        _ => return Ok(None),
    };
    // Through a link, another file than the one shown would be written.
    let plain = std::fs::symlink_metadata(path)?.is_file();
    let dir = path.parent().unwrap_or(root);
    if !plain || !dir.canonicalize()?.starts_with(root.canonicalize()?) {
        return Ok(None);
    }
    let original = plain_file::read(path, MAX_SHEET_BYTES)?;
    let named = names(&original, in_line);
    if named.len() > MAX_CUE_FILES {
        return Ok(None);
    }
    let files = files_in(dir)?;
    let (mut lines, mut repaired, mut done) = (Vec::new(), Vec::new(), 0);
    for Named { number, at, name } in &named {
        // A name with a folder in it is not looked for beside the sheet.
        if bare(name) != *name || inside(name).is_none() {
            continue;
        }
        let same = key(name);
        let Some([after]) = files.get(&same).map(Vec::as_slice) else {
            continue;
        };
        // Two lines that spell it differently may have meant two files.
        let shared = named.iter().any(|n| n.name != *name && key(bare(n.name)) == same);
        if after == name || shared || !is_absent(&dir.join(name))? {
            continue;
        }
        let line = LineRepair { number: *number, before: name.to_string(), after: after.clone() };
        // Accents mixed one way, then another: the preview has no words to tell the two apart.
        if line.accents().is_none() && line.letters().is_empty() {
            continue;
        }
        repaired.extend_from_slice(&original[done..at.start]);
        repaired.extend_from_slice(after.as_bytes());
        done = at.end;
        lines.push(line);
    }
    repaired.extend_from_slice(&original[done..]);
    Ok((!lines.is_empty()).then(|| SheetRepair { path: path.to_path_buf(), lines, original, repaired }))
}

#[cfg(test)]
#[path = "sheet_repair_tests.rs"]
mod tests;
