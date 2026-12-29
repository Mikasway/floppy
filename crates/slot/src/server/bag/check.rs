//! Whether a file sent as a moving bag may be unpacked. Nothing here writes to the card, and
//! nothing in the file is taken at its word: every name is judged, every size is counted.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use zip::ZipArchive;

use super::contents::{accepts, collection_name, text, too_long, MAX_CONFIG, MAX_SAVE, OLD_SERIES, STATUS};
use crate::server::paths::card_name;
use crate::sync::files::sha;

pub const MANIFEST: &str = "floppy-bag.json";
/// The bags this Floppy makes, and the newest it reads.
pub const FORMAT: u64 = 1;
const MAX_MANIFEST: u64 = 64 * 1024;
pub const MAX_ARCHIVE: u64 = 1 << 30;

pub type Archive = ZipArchive<Source>;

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
    /// Not the bag: the page is being closed.
    Closing,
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
    /// The files the card it was made on could not put in it.
    pub skipped: u64,
    /// Whether the card keeps its own save of a game the bag has another of. Asked by the page,
    /// never by the bag.
    pub keep: bool,
}

impl Checked {
    /// Tells this bag from another: what is kept of it.
    pub fn id(&self) -> String {
        let line = |i: &Item| format!("{}\n{}\n", i.path, i.sha);
        sha(self.items.iter().map(line).collect::<String>().as_bytes())
    }
}

pub fn check(zip: &Path, stop: &AtomicBool) -> Result<Checked, Refusal> {
    check_within(zip, &LIMITS, stop)
}

fn check_within(zip: &Path, limits: &Limits, stop: &AtomicBool) -> Result<Checked, Refusal> {
    let listed = listed(zip, limits)?;
    let mut archive = open_listed(zip, &listed).map_err(|_| Refusal::NotABag)?;
    let skipped = manifest(&mut archive)?;
    // The archive keeps one entry of each name.
    if archive.len() as u64 != listed.entries {
        return Err(Refusal::Damaged);
    }
    let mut checked = Checked {
        items: Vec::new(),
        ignored: 0,
        skipped,
        keep: false,
    };
    let mut names = HashSet::new();
    let mut total = 0;
    let mut collections = 0;
    // Entries that share their bytes would have a small file read without end.
    let mut packed = 0u64;
    let size = zip.metadata().map_err(|_| Refusal::NotABag)?.len();
    for index in 0..archive.len() {
        if stop.load(Ordering::SeqCst) {
            return Err(Refusal::Closing);
        }
        let entry = archive.by_index_raw(index).map_err(|_| Refusal::Damaged)?;
        packed = packed.saturating_add(entry.compressed_size());
        if packed > size {
            return Err(Refusal::Damaged);
        }
        let name = entry.name().to_owned();
        if !safe(name.strip_suffix('/').unwrap_or(&name)) || !names.insert(name.to_lowercase()) {
            return Err(Refusal::Damaged);
        }
        if name == MANIFEST || name == OLD_SERIES {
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
        let collection = collection_name(&name).is_some();
        if collection && collections == slot_store::COLLECTIONS_MAX {
            checked.ignored += 1;
            continue;
        }
        let save = name.starts_with("Saves/");
        let max = if save { limits.save } else { limits.config };
        let read = bounded(&mut archive, index, max).map_err(|e| match e.kind() {
            io::ErrorKind::FileTooLarge => Refusal::TooBig,
            _ => Refusal::Damaged,
        });
        let unusable = match &read {
            Ok(bytes) => !text(&name, bytes) || (collection && too_long(&name, bytes)),
            Err(why) => *why == Refusal::TooBig,
        };
        if (name == STATUS || collection) && unusable {
            checked.ignored += 1;
            continue;
        }
        let bytes = read?;
        total += bytes.len() as u64;
        if total > limits.total {
            return Err(Refusal::TooBig);
        }
        if !save && !text(&name, &bytes) {
            return Err(Refusal::Damaged);
        }
        if too_long(&name, &bytes) {
            return Err(Refusal::TooBig);
        }
        collections += usize::from(collection);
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

/// Opens a bag that [`check`] let pass.
pub fn open(zip: &Path) -> io::Result<Archive> {
    let listed = listed(zip, &LIMITS).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    open_listed(zip, &listed)
}

/// The file `item` stands for, the very one that was checked.
pub fn read(archive: &mut Archive, item: &Item) -> io::Result<Vec<u8>> {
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

/// The list of an archive, as told by its last bytes.
struct Listed {
    at: u64,
    entries: u64,
}

/// Goes over the list before the library does. It would believe a second end record, or look for
/// an older one when this list does not read: either could announce enough to fill the memory.
/// Only the plain form is taken, what every tool makes of a bag: no comment, the list right before
/// the end record, and just the entries it says.
fn listed(zip: &Path, limits: &Limits) -> Result<Listed, Refusal> {
    const END: &[u8] = b"PK\x05\x06";
    const END_LEN: u64 = 22;
    const ENTRY: &[u8] = b"PK\x01\x02";
    const ENTRY_LEN: usize = 46;
    let broken = |_| Refusal::NotABag;
    let mut file = File::open(zip).map_err(broken)?;
    let len = file.metadata().map_err(broken)?.len();
    if len > limits.archive {
        return Err(Refusal::TooBig);
    }
    let end_at = len.checked_sub(END_LEN).ok_or(Refusal::NotABag)?;
    let mut end = [0; END_LEN as usize];
    file.seek(SeekFrom::Start(end_at)).map_err(broken)?;
    file.read_exact(&mut end).map_err(broken)?;
    let short = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let long = |at: usize| u32::from_le_bytes([end[at], end[at + 1], end[at + 2], end[at + 3]]);
    let (entries, size, at) = (u64::from(short(&end, 10)), long(12), long(16));
    // The count is there twice: the library reads the first.
    if !end.starts_with(END) || short(&end, 20) != 0 || short(&end, 8) != short(&end, 10) {
        return Err(Refusal::NotABag);
    }
    // No list of that many entries is longer: a name is 400 bytes at most, see `allowed`.
    if entries > limits.entries || u64::from(size) > limits.entries * 512 {
        return Err(Refusal::TooBig);
    }
    // `u32::MAX` is how an archive sends to its second end record.
    if at == u32::MAX || u64::from(at) + u64::from(size) != end_at {
        return Err(Refusal::NotABag);
    }
    let mut list = vec![0; size as usize];
    file.seek(SeekFrom::Start(at.into())).map_err(broken)?;
    file.read_exact(&mut list).map_err(broken)?;
    if list.windows(END.len()).any(|w| w == END) {
        return Err(Refusal::NotABag);
    }
    let mut rest = &list[..];
    for _ in 0..entries {
        if rest.len() < ENTRY_LEN || !rest.starts_with(ENTRY) {
            return Err(Refusal::NotABag);
        }
        // The name, the extra field and the comment follow.
        let more: usize = [28, 30, 32].map(|at| short(rest, at).into()).iter().sum();
        rest = rest.get(ENTRY_LEN + more..).ok_or(Refusal::NotABag)?;
    }
    match rest.is_empty() {
        true => Ok(Listed {
            at: at.into(),
            entries,
        }),
        false => Err(Refusal::NotABag),
    }
}

/// The file, with zeros before its list as long as `hidden`: no older end record is found there.
pub struct Source {
    file: BufReader<File>,
    at: u64,
    list: u64,
    hidden: Rc<Cell<bool>>,
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let before = self.list.saturating_sub(self.at);
        let read = match self.hidden.get() && before > 0 {
            true => {
                let n = buf.len().min(before.try_into().unwrap_or(usize::MAX));
                buf[..n].fill(0);
                self.file.seek_relative(n as i64)?;
                n
            }
            false => self.file.read(buf)?,
        };
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Source {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.at = self.file.seek(to)?;
        Ok(self.at)
    }
}

fn open_listed(zip: &Path, listed: &Listed) -> io::Result<Archive> {
    let hidden = Rc::new(Cell::new(true));
    let archive = ZipArchive::new(Source {
        file: BufReader::new(File::open(zip)?),
        at: 0,
        list: listed.at,
        hidden: hidden.clone(),
    })?;
    hidden.set(false);
    Ok(archive)
}

/// How many files the bag says were left out of it.
fn manifest(archive: &mut Archive) -> Result<u64, Refusal> {
    let index = archive.index_for_name(MANIFEST).ok_or(Refusal::NotABag)?;
    let bytes = bounded(archive, index, MAX_MANIFEST).map_err(|_| Refusal::NotABag)?;
    let made: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Refusal::NotABag)?;
    match made["format"].as_u64() {
        None | Some(0) => Err(Refusal::NotABag),
        Some(format) if format > FORMAT => Err(Refusal::Newer),
        Some(_) => Ok(made["skipped"].as_u64().unwrap_or(0)),
    }
}

/// An entry's bytes, `max` at most whatever size it announces.
fn bounded(archive: &mut Archive, index: usize, max: u64) -> io::Result<Vec<u8>> {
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
    use crate::server::bag::contents::{LISTS, MAX_LINES};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    static GO: AtomicBool = AtomicBool::new(false);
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
        check_within(zip.path(), &SMALL, &GO).err()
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
        let got = check(zip.path(), &GO).unwrap();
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
        assert_eq!(check(zip.path(), &GO).err(), Some(Refusal::NotABag));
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
            check_within(zip.path(), &tight, &GO).err(),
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

    /// As a PC saves it in ANSI: what reads the lists of a card reads this one too.
    #[test]
    fn a_list_saved_in_ansi_passes() {
        let zip = bag(&[("Config/favorites.txt", b"gba/Pok\xe9mon\n")]);
        assert_eq!(refusal(&zip), None);
    }

    #[test]
    fn a_list_saved_in_utf_16_is_refused() {
        let zip = bag(&[("Config/favorites.txt", b"\xff\xfeg\0b\0a\0/\0A\0\n\0")]);
        assert_eq!(refusal(&zip), Some(Refusal::Damaged));
    }

    #[test]
    fn a_play_list_is_bounded_and_is_text() {
        const PLAYED: &str = "Config/played.txt";
        let line = b"60 9 gba/Pok\xe9mon\n";
        // In ANSI, as a PC saves it.
        assert_eq!(check(bag(&[(PLAYED, line)]).path(), &GO).unwrap().items.len(), 1);
        for damaged in [&b"\xff\xfe6\x000\0"[..], b"60 9 gba/Pok\xe9\0\0\n"] {
            assert_eq!(refusal(&bag(&[(PLAYED, damaged)])), Some(Refusal::Damaged));
        }
        let of = |n: usize| check(bag(&[(PLAYED, &vec![b'a'; n])]).path(), &GO).err();
        let max = super::super::contents::MAX_CONFIG as usize;
        assert_eq!(of(max), None);
        assert_eq!(of(max + 1), Some(Refusal::TooBig));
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
        let got = check_within(zip.path(), &SMALL, &GO).unwrap();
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
        let got = check_within(out.path(), &SMALL, &GO).unwrap();
        assert_eq!((got.items.len(), got.ignored), (0, 2));
    }

    fn bytes_of(zip: &tempfile::NamedTempFile) -> Vec<u8> {
        std::fs::read(zip.path()).unwrap()
    }

    fn file_of(bytes: &[u8]) -> tempfile::NamedTempFile {
        let out = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(out.path(), bytes).unwrap();
        out
    }

    fn u32_at(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn a_list_announced_elsewhere_is_never_looked_for() {
        // The end record sends to a second one, which could announce any number of entries.
        let mut bytes = bytes_of(&bag(&[("Saves/GBA/a.sav", b"x")]));
        let end = bytes.len() - 22;
        bytes[end + 16..end + 20].copy_from_slice(&[0xff; 4]);
        assert_eq!(
            listed(file_of(&bytes).path(), &SMALL).err(),
            Some(Refusal::NotABag)
        );
    }

    #[test]
    fn a_list_longer_than_announced_is_refused() {
        let mut bytes = bytes_of(&bag(&[
            ("Saves/GBA/a.sav", b"x"),
            ("Saves/GBA/b.sav", b"y"),
        ]));
        let end = bytes.len() - 22;
        for at in [end + 8, end + 10] {
            bytes[at] = 2;
        }
        assert_eq!(refusal(&file_of(&bytes)), Some(Refusal::NotABag));
    }

    #[test]
    fn a_list_that_does_not_read_gives_way_to_no_older_one() {
        let mut bytes = bytes_of(&bag(&[("Saves/GBA/a.sav", b"x")]));
        let end = bytes.len() - 22;
        let list = u32_at(&bytes, end + 16);
        let mut again = bytes[list..].to_vec();
        let start = bytes.len();
        // Its first entry begins after the list: no archive is so.
        again[42..46].copy_from_slice(&[0xf0, 0xff, 0xff, 0x7f]);
        let to = again.len() - 6;
        again[to..to + 4].copy_from_slice(&(start as u32).to_le_bytes());
        bytes.extend(again);
        assert_eq!(refusal(&file_of(&bytes)), Some(Refusal::NotABag));
    }

    #[test]
    fn an_end_record_inside_the_list_is_refused() {
        let mut bytes = bytes_of(&bag(&[("Saves/GBA/abcd.sav", b"x")]));
        let at = bytes.windows(4).rposition(|w| w == b"abcd").unwrap();
        bytes[at..at + 4].copy_from_slice(b"PK\x05\x06");
        assert_eq!(refusal(&file_of(&bytes)), Some(Refusal::NotABag));
    }

    #[test]
    fn a_list_of_too_many_games_is_refused() {
        let of = |n: usize| "a\n".repeat(n);
        let of_lines = |n: usize| check(bag(&[(LISTS[0], of(n).as_bytes())]).path(), &GO).err();
        assert_eq!(of_lines(MAX_LINES), None);
        assert_eq!(of_lines(MAX_LINES + 1), Some(Refusal::TooBig));
    }

    #[test]
    fn the_files_its_card_could_not_pack_are_told() {
        let zip = zip_of(&[(MANIFEST, br#"{"format":1,"skipped":3}"#)]);
        assert_eq!(check(zip.path(), &GO).unwrap().skipped, 3);
        assert_eq!(check(bag(&[]).path(), &GO).unwrap().skipped, 0);
    }

    #[test]
    fn a_page_being_closed_stops_the_look() {
        let zip = bag(&[("Saves/GBA/a.sav", b"x")]);
        let got = check(zip.path(), &AtomicBool::new(true)).err();
        assert_eq!(got, Some(Refusal::Closing));
    }

    #[test]
    fn an_end_record_that_counts_two_ways_is_refused() {
        let mut bytes = bytes_of(&bag(&[("Saves/GBA/a.sav", b"x")]));
        let end = bytes.len() - 22;
        bytes[end + 8] = 9;
        assert_eq!(
            listed(file_of(&bytes).path(), &SMALL).err(),
            Some(Refusal::NotABag)
        );
    }

    #[test]
    fn entries_that_share_their_bytes_are_refused() {
        let out = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(out.reopen().unwrap());
        let plain = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in [
            (MANIFEST, GOOD.as_bytes()),
            ("Saves/GBA/a.sav", &[7; 900][..]),
        ] {
            zip.start_file(name, plain).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        assert_eq!(refusal(&out), None);
        let bytes = bytes_of(&out);
        let end = bytes.len() - 22;
        let last = bytes[..end]
            .windows(4)
            .rposition(|w| w == b"PK\x01\x02")
            .unwrap();
        let mut more = bytes[..end].to_vec();
        for name in [b"b.sav", b"c.sav"] {
            let mut entry = bytes[last..end].to_vec();
            let at = entry.windows(5).position(|w| w == b"a.sav").unwrap();
            entry[at..at + 5].copy_from_slice(name);
            more.extend(entry);
        }
        let list = u32_at(&bytes, end + 16);
        let size = (more.len() - list) as u32;
        let mut tail = bytes[end..].to_vec();
        (tail[8], tail[10]) = (4, 4);
        tail[12..16].copy_from_slice(&size.to_le_bytes());
        more.extend(tail);
        assert_eq!(refusal(&file_of(&more)), Some(Refusal::Damaged));
    }
}
