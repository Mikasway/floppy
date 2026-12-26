//! A save made of several files as the server keeps it: one zip. The server hashes what a zip
//! holds and not the zip, and so is it told here from another. Nothing is read or written here.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::zip_list;
use crate::save_backup::blank;
use crate::save_shelter::{print, Print};
use crate::server::paths::card_name;
use crate::sync::files::MAX_FILE;
use crate::sync::proto::hex;

/// How many files a save may have.
pub const MOST_FILES: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its name in the zip.
    pub name: String,
    pub bytes: Vec<u8>,
}

/// In the order of the server, that sorts the names too.
fn sorted(parts: &[Part]) -> Vec<&Part> {
    let mut all: Vec<&Part> = parts.iter().collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

pub fn pack(parts: &[Part]) -> std::io::Result<Vec<u8>> {
    let how = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for part in sorted(parts) {
        zip.start_file(part.name.as_str(), how)?;
        zip.write_all(&part.bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// All the files of `zip`, or `None`: one of them that could not be put on a card, two the card
/// would take for one, more than a save has or weighs, and none of it is good.
pub fn unpack(zip: &[u8]) -> Option<Vec<Part>> {
    let mut zip = zip_list::open_in(Cursor::new(zip)).ok()?;
    if zip.len() > MOST_FILES {
        return None;
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut names = HashSet::new();
    let mut room = MAX_FILE;
    for n in 0..zip.len() {
        let file = zip.by_index(n).ok()?;
        let name = std::str::from_utf8(file.name_raw()).ok()?.to_string();
        if !file.is_file() || !is_clean(&name) || !names.insert(name.to_lowercase()) {
            return None;
        }
        let mut bytes = Vec::new();
        // What comes out is counted, whatever size is told. One byte more tells a longer one.
        file.take(room + 1).read_to_end(&mut bytes).ok()?;
        room = room.checked_sub(bytes.len() as u64)?;
        parts.push(Part { name, bytes });
    }
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    Some(parts)
}

/// Whether every folder and file of `name` can be on the card, and none leads out of it.
pub(super) fn is_clean(name: &str) -> bool {
    name.len() <= 400
        && name
            .split('/')
            .all(|part| !part.starts_with('.') && card_name(part).is_ok())
}

/// What the server calls the hash of a zip: of the names and hashes of what it holds.
pub fn md5(parts: &[Part]) -> String {
    let line = |p: &&Part| format!("{}:{}", p.name, slot_achievements::md5_hex(&p.bytes));
    let lines: Vec<String> = sorted(parts).iter().map(line).collect();
    slot_achievements::md5_hex(lines.join("\n").as_bytes())
}

/// The same for two saves of the same files, however each was packed.
pub fn print_of(parts: &[Part]) -> Print {
    let line = |p: &&Part| format!("{}:{}\n", p.name, hex(&print(&p.bytes)));
    let lines: String = sorted(parts).iter().map(line).collect();
    print(lines.as_bytes())
}

/// Whether a game was ever saved in `parts`.
pub fn says_something(parts: &[Part]) -> bool {
    parts.iter().any(|part| !blank(&part.bytes))
}
