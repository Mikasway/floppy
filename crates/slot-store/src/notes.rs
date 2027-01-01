//! A game's notes: `Notes/<SYS>/<stem>.txt`, plain text, one note a line, the latest first. The
//! file is the player's too: a computer may write it, so it is read again before each change and
//! only the line changed is touched.

use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::platform::Platform;
use crate::scan::listing;

pub const NOTES_DIR: &str = "Notes";
/// The most a file of notes holds, in bytes: one bigger is not opened, nor made.
pub const NOTES_MAX: usize = 64 * 1024;

const BOM: char = '\u{feff}';

/// Where the game's notes are, the name's case aside, or would be.
pub fn note_file(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    let dir = root.join(NOTES_DIR).join(platform.dir_name());
    let name = format!("{stem}.txt");
    let found = listing(&dir).remove(&name.to_lowercase());
    dir.join(found.unwrap_or(name))
}

/// The notes, as they are shown. None when there is no file yet.
pub fn read_notes(path: &Path) -> Result<Vec<String>> {
    Ok(lines(&load(path)?)
        .map(shown)
        .filter(|n| !n.is_empty())
        .collect())
}

/// Held from the read to the end of the write: a sync has its own thread.
pub fn hold_notes() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts a note on top. One with nothing to show is not kept.
pub fn add_note(path: &Path, note: &str) -> Result<()> {
    let _one = hold_notes();
    add_held(path, note)
}

fn add_held(path: &Path, note: &str) -> Result<()> {
    let note = shown(note);
    if note.is_empty() {
        return Ok(());
    }
    let mut text = load(path)?;
    let end = match lines(&text).next() {
        Some(first) if first.ends_with("\r\n") => "\r\n",
        _ => "\n",
    };
    let top = if text.starts_with(BOM) {
        BOM.len_utf8()
    } else {
        0
    };
    text.insert_str(top, &format!("{note}{end}"));
    save(path, &text)
}

/// Changes the note that was `at` and read `old`, or takes it away when `new` is empty. A note
/// gone from the file since is added, so that nothing typed is lost.
pub fn change_note(path: &Path, at: usize, old: &str, new: &str) -> Result<()> {
    let new = shown(new);
    if new == old {
        return Ok(());
    }
    let _one = hold_notes();
    let mut text = load(path)?;
    let mut notes = Vec::new();
    let mut from = 0;
    for line in text.split_inclusive('\n') {
        let note = shown(line);
        if !note.is_empty() {
            notes.push((from, line.len(), note));
        }
        from += line.len();
    }
    let same = |n: &&(usize, usize, String)| n.2 == old;
    let Some(&(from, len, _)) = notes
        .get(at)
        .filter(same)
        .or_else(|| notes.iter().find(same))
    else {
        return add_held(path, &new);
    };
    let line = &text[from..from + len];
    let start = from
        + if line.starts_with(BOM) {
            BOM.len_utf8()
        } else {
            0
        };
    let body = line.trim_end_matches(['\r', '\n']).len();
    match new.is_empty() {
        true => text.replace_range(start..from + len, ""),
        false => text.replace_range(start..from + body, &new),
    }
    save(path, &text)
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_inclusive('\n')
}

/// A line without what cannot be seen: the control characters and the marks that only turn or
/// join the letters around them.
pub(crate) fn shown(line: &str) -> String {
    let unseen = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | BOM)
    };
    let seen: String = line
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|&c| !unseen(c))
        .collect();
    seen.trim().to_string()
}

fn load(path: &Path) -> Result<String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(NOTES_MAX as u64 + 1).read_to_end(&mut bytes)?;
    within(bytes.len())?;
    // As a guide is read: a file that is not in UTF-8 comes from an old Windows.
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| e.as_bytes().iter().map(|&b| b as char).collect()))
}

fn save(path: &Path, text: &str) -> Result<()> {
    within(text.len())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic_write(path, text.as_bytes())
}

fn within(bytes: usize) -> Result<()> {
    match bytes > NOTES_MAX {
        true => Err(Error::new(ErrorKind::InvalidData, "too many notes")),
        false => Ok(()),
    }
}
