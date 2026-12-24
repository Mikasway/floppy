//! Whether a file sent as a moving bag may be unpacked. Nothing here writes to the card, and
//! nothing in the file is taken at its word: every name is judged, every size is counted.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use zip::ZipArchive;

use super::contents::{accepts, MAX_CONFIG, MAX_SAVE};
use crate::server::paths::card_name;
use crate::sync::files::sha;

pub const MANIFEST: &str = "floppy-bag.json";
/// The bags this Floppy makes, and the newest it reads.
pub const FORMAT: u64 = 1;
const MAX_MANIFEST: u64 = 64 * 1024;
pub const MAX_ARCHIVE: u64 = 1 << 30;

pub struct Limits {
    archive: u64,
    entries: u64,
    /// All the files kept, unpacked.
    total: u64,
    save: u64,
    config: u64,
}

const LIMITS: Limits = Limits {
    archive: MAX_ARCHIVE,
    entries: 20_000,
    total: 2 << 30,
    save: MAX_SAVE,
    config: MAX_CONFIG,
};

/// Why the whole bag is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotABag,
    /// Made by a Floppy that packs what this one does not know.
    Newer,
    TooBig,
    /// A name or a file no Floppy packs, or a file that does not read back.
    Damaged,
}

/// A file of the bag that may be unpacked.
#[derive(Debug)]
pub struct Item {
    index: usize,
    pub path: String,
    pub size: u64,
    pub sha: String,
}

#[derive(Debug)]
pub struct Checked {
    /// In the order of their paths.
    pub items: Vec<Item>,
    /// The entries left out: folders, links, and what no bag holds.
    pub ignored: usize,
}

pub fn check(zip: &Path) -> Result<Checked, Refusal> {
    check_within(zip, &LIMITS)
}

fn check_within(zip: &Path, limits: &Limits) -> Result<Checked, Refusal> {
    let listed = listed(zip, limits)?;
    let mut archive = open(zip).map_err(|_| Refusal::NotABag)?;
    manifest(&mut archive)?;
    // The archive keeps one entry of each name.
    if archive.len() as u64 != listed {
        return Err(Refusal::Damaged);
    }
    let mut checked = Checked {
        items: Vec::new(),
        ignored: 0,
    };
    let mut names = HashSet::new();
    let mut total = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|_| Refusal::Damaged)?;
        let name = entry.name().to_owned();
        if !safe(name.strip_suffix('/').unwrap_or(&name)) || !names.insert(name.to_lowercase()) {
            return Err(Refusal::Damaged);
        }
        if name == MANIFEST {
            continue;
        }
        const KIND: u32 = 0o170_000;
        const PLAIN: u32 = 0o100_000;
        let plain = entry
            .unix_mode()
            .is_none_or(|m| matches!(m & KIND, 0 | PLAIN));
        drop(entry);
        if !plain || !accepts(&name) {
            checked.ignored += 1;
            continue;
        }
        let save = name.starts_with("Saves/");
        let max = if save { limits.save } else { limits.config };
        let bytes = bounded(&mut archive, index, max).map_err(|e| match e.kind() {
            io::ErrorKind::FileTooLarge => Refusal::TooBig,
            _ => Refusal::Damaged,
        })?;
        total += bytes.len() as u64;
        if total > limits.total {
            return Err(Refusal::TooBig);
        }
        if !save && std::str::from_utf8(&bytes).is_err() {
            return Err(Refusal::Damaged);
        }
        checked.items.push(Item {
            index,
            path: name,
            size: bytes.len() as u64,
            sha: sha(&bytes),
        });
    }
    checked.items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(checked)
}

pub fn open(zip: &Path) -> io::Result<ZipArchive<BufReader<File>>> {
    Ok(ZipArchive::new(BufReader::new(File::open(zip)?))?)
}

/// The file `item` stands for, the very one that was checked.
pub fn read(archive: &mut ZipArchive<BufReader<File>>, item: &Item) -> io::Result<Vec<u8>> {
    let bytes = bounded(archive, item.index, item.size)?;
    match sha(&bytes) == item.sha {
        true => Ok(bytes),
        false => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// A path that stays in the card and that any card can store.
pub fn safe(path: &str) -> bool {
    path.split('/').all(|name| card_name(name).is_ok())
}

/// How many entries the archive says it has, asked before anything reads its list: the list of a
/// made up one could fill the memory.
fn listed(zip: &Path, limits: &Limits) -> Result<u64, Refusal> {
    const END: &[u8] = b"PK\x05\x06";
    const END_LEN: usize = 22;
    // No list of that many entries is longer: a name is 400 bytes at most, see `allowed`.
    let list_max = limits.entries * 512;
    let read_end = || -> io::Result<(u64, Vec<u8>)> {
        let mut file = File::open(zip)?;
        let len = file.metadata()?.len();
        // The end record, and a comment of any length.
        file.seek(SeekFrom::Start(len.saturating_sub(END_LEN as u64 + 65_535)))?;
        let mut tail = Vec::new();
        file.take(END_LEN as u64 + 65_535).read_to_end(&mut tail)?;
        Ok((len, tail))
    };
    let (len, tail) = read_end().map_err(|_| Refusal::NotABag)?;
    if len > limits.archive {
        return Err(Refusal::TooBig);
    }
    let end = tail.windows(END_LEN).rev().find(|w| w.starts_with(END));
    let end = end.ok_or(Refusal::NotABag)?;
    let entries = u64::from(u16::from_le_bytes([end[10], end[11]]));
    let list = u64::from(u32::from_le_bytes([end[12], end[13], end[14], end[15]]));
    match entries > limits.entries || list > list_max {
        true => Err(Refusal::TooBig),
        false => Ok(entries),
    }
}

fn manifest(archive: &mut ZipArchive<BufReader<File>>) -> Result<(), Refusal> {
    let index = archive.index_for_name(MANIFEST).ok_or(Refusal::NotABag)?;
    let bytes = bounded(archive, index, MAX_MANIFEST).map_err(|_| Refusal::NotABag)?;
    let made: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Refusal::NotABag)?;
    match made["format"].as_u64() {
        None | Some(0) => Err(Refusal::NotABag),
        Some(format) if format > FORMAT => Err(Refusal::Newer),
        Some(_) => Ok(()),
    }
}

/// An entry's bytes, `max` at most whatever size it announces.
fn bounded(
    archive: &mut ZipArchive<BufReader<File>>,
    index: usize,
    max: u64,
) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    archive
        .by_index(index)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    match bytes.len() as u64 > max {
        true => Err(io::ErrorKind::FileTooLarge.into()),
        false => Ok(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const GOOD: &str = r#"{"format":1}"#;
    const SMALL: Limits = Limits {
        archive: 1 << 20,
        entries: 6,
        total: 3000,
        save: 1000,
        config: 500,
    };

    fn zip_of(files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
        let out = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(out.reopen().unwrap());
        for (name, body) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        out
    }

    /// A good manifest and these files beside it.
    fn bag(files: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
        let mut all = vec![(MANIFEST, GOOD.as_bytes())];
        all.extend_from_slice(files);
        zip_of(&all)
    }

    fn refusal(zip: &tempfile::NamedTempFile) -> Option<Refusal> {
        check_within(zip.path(), &SMALL).err()
    }

    /// Changes bytes of the file wherever they are.
    fn patch(zip: &tempfile::NamedTempFile, from: &[u8], to: &[u8]) {
        let mut bytes = std::fs::read(zip.path()).unwrap();
        let mut hits = 0;
        for at in 0..bytes.len() - from.len() {
            if &bytes[at..at + from.len()] == from {
                bytes[at..at + to.len()].copy_from_slice(to);
                hits += 1;
            }
        }
        assert!(hits > 0, "nothing to change");
        std::fs::write(zip.path(), bytes).unwrap();
    }

    #[test]
    fn a_good_bag_passes_and_says_what_it_holds() {
        let zip = bag(&[
            ("Saves/GBA/Alpha.sav", b"save"),
            ("Config/controls.txt", b"a=b"),
        ]);
        let got = check(zip.path()).unwrap();
        let paths: Vec<_> = got
            .items
            .iter()
            .map(|i| (i.path.as_str(), i.size))
            .collect();
        assert_eq!(
            paths,
            [("Config/controls.txt", 3), ("Saves/GBA/Alpha.sav", 4)]
        );
        assert_eq!(got.ignored, 0);
        let mut archive = open(zip.path()).unwrap();
        assert_eq!(read(&mut archive, &got.items[1]).unwrap(), b"save");
    }

    #[test]
    fn what_is_no_zip_is_refused() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(refusal(&file), Some(Refusal::NotABag));
        std::fs::write(file.path(), vec![7u8; 5000]).unwrap();
        assert_eq!(refusal(&file), Some(Refusal::NotABag));
    }

    #[test]
    fn a_zip_without_a_good_manifest_is_refused() {
        let save: (&str, &[u8]) = ("Saves/GBA/Alpha.sav", b"x");
        assert_eq!(refusal(&zip_of(&[save])), Some(Refusal::NotABag));
        for text in [
            "",
            "[]",
            "{",
            r#"{"format":0}"#,
            r#"{"format":"1"}"#,
            r#"{"files":1}"#,
        ] {
            let zip = zip_of(&[(MANIFEST, text.as_bytes()), save]);
            assert_eq!(refusal(&zip), Some(Refusal::NotABag), "{text}");
        }
        let long = format!("{GOOD}{}", " ".repeat(MAX_MANIFEST as usize));
        let zip = zip_of(&[(MANIFEST, long.as_bytes())]);
        assert_eq!(check(zip.path()).err(), Some(Refusal::NotABag));
    }

    #[test]
    fn a_bag_of_a_newer_floppy_is_refused_as_such() {
        let zip = zip_of(&[(MANIFEST, br#"{"format":2}"#)]);
        assert_eq!(refusal(&zip), Some(Refusal::Newer));
    }

    #[test]
    fn too_many_entries_are_refused() {
        let names: Vec<String> = (0..6).map(|i| format!("Saves/GBA/{i}.sav")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        assert_eq!(refusal(&bag(&files[..5])), None);
        assert_eq!(refusal(&bag(&files)), Some(Refusal::TooBig));
    }

    #[test]
    fn too_big_an_archive_is_refused() {
        let zip = bag(&[]);
        let tight = Limits {
            archive: 10,
            ..SMALL
        };
        assert_eq!(
            check_within(zip.path(), &tight).err(),
            Some(Refusal::TooBig)
        );
    }

    #[test]
    fn a_name_that_leads_elsewhere_refuses_the_whole_bag() {
        let bad = [
            "/Saves/GBA/a.sav",
            "../a.sav",
            "Saves/../a.sav",
            "Saves/GBA/..",
            "Saves/./a.sav",
            "Saves//a.sav",
            "Saves\\GBA\\a.sav",
            "C:/a.sav",
            "Saves/GBA/a\0.sav",
            "Saves/GBA/a\n.sav",
            "Saves/GBA/a.sav.",
            "Saves/GBA/a ",
            "Saves/GBA/a?.sav",
        ];
        for name in bad {
            assert!(!safe(name), "{name:?}");
            let zip = bag(&[(name, b"x")]);
            assert_eq!(refusal(&zip), Some(Refusal::Damaged), "{name:?}");
        }
        assert!(safe("Saves/GBA/Zelda - L'été (Europe) [T+Fr].sav"));
    }

    #[test]
    fn two_names_that_differ_by_case_are_refused() {
        let zip = bag(&[("Saves/GBA/Alpha.sav", b"x"), ("Saves/gba/ALPHA.sav", b"y")]);
        assert_eq!(refusal(&zip), Some(Refusal::Damaged));
    }

    #[test]
    fn the_same_name_twice_is_refused() {
        let zip = bag(&[("Saves/GBA/Alpha.sav", b"x"), ("Saves/GBA/Alphb.sav", b"y")]);
        patch(&zip, b"Alphb", b"Alpha");
        assert_eq!(refusal(&zip), Some(Refusal::Damaged));
    }

    #[test]
    fn too_big_a_file_is_refused() {
        let max = vec![0u8; 1000];
        assert_eq!(refusal(&bag(&[("Saves/GBA/a.sav", &max)])), None);
        let over = vec![0u8; 1001];
        let zip = bag(&[("Saves/GBA/a.sav", &over)]);
        assert_eq!(refusal(&zip), Some(Refusal::TooBig));
        let zip = bag(&[("Config/controls.txt", &over[..501])]);
        assert_eq!(refusal(&zip), Some(Refusal::TooBig));
    }

    #[test]
    fn the_size_an_entry_announces_is_not_believed() {
        let over = vec![0u8; 5003];
        let zip = bag(&[("Saves/GBA/a.sav", &over)]);
        patch(&zip, &5003u32.to_le_bytes(), &4u32.to_le_bytes());
        assert_eq!(refusal(&zip), Some(Refusal::TooBig));
    }

    #[test]
    fn too_much_in_all_is_refused() {
        let max = vec![0u8; 1000];
        let files: [(&str, &[u8]); 4] = [
            ("Saves/GBA/a.sav", &max),
            ("Saves/GBA/b.sav", &max),
            ("Saves/GBA/c.sav", &max),
            ("Saves/GBA/d.sav", b"x"),
        ];
        assert_eq!(refusal(&bag(&files[..3])), None);
        assert_eq!(refusal(&bag(&files)), Some(Refusal::TooBig));
    }

    #[test]
    fn a_setting_that_is_no_text_is_refused() {
        let zip = bag(&[("Config/controls.txt", b"\xff\xfe\x00")]);
        assert_eq!(refusal(&zip), Some(Refusal::Damaged));
    }

    #[test]
    fn a_file_that_does_not_read_back_is_refused() {
        let out = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(out.reopen().unwrap());
        let plain = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file(MANIFEST, plain).unwrap();
        zip.write_all(GOOD.as_bytes()).unwrap();
        zip.start_file("Saves/GBA/a.sav", plain).unwrap();
        zip.write_all(b"progress").unwrap();
        zip.finish().unwrap();
        assert_eq!(refusal(&out), None);
        patch(&out, b"progress", b"prOgress");
        assert_eq!(refusal(&out), Some(Refusal::Damaged));
    }

    #[test]
    fn what_no_bag_holds_is_ignored_and_counted() {
        let zip = bag(&[
            ("Config/wifi.conf", b"psk"),
            ("Saves/RetroAchievements/a/auth.json", b"token"),
            ("Games/PORTS/x.sh", b"rm"),
            ("System/slot", b"elf"),
        ]);
        let got = check_within(zip.path(), &SMALL).unwrap();
        assert_eq!((got.items.len(), got.ignored), (0, 4));
    }

    #[test]
    fn folders_and_links_are_ignored_and_counted() {
        let out = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(out.reopen().unwrap());
        let options = SimpleFileOptions::default();
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(GOOD.as_bytes()).unwrap();
        zip.add_directory("Saves/GBA", options).unwrap();
        zip.add_symlink("Saves/GBA/a.sav", "../../Config/wifi.conf", options)
            .unwrap();
        zip.finish().unwrap();
        let got = check_within(out.path(), &SMALL).unwrap();
        assert_eq!((got.items.len(), got.ignored), (0, 2));
    }
}
