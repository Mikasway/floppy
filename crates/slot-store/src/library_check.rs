//! What keeps a game from starting. Read only: nothing here writes, renames or removes a file.
//!
//! A game is only blamed for what is proven: the BIOS a core cannot do without (its own
//! documentation says "Required"), a file its .cue or .m3u names and the card lacks, a .chd
//! that does not open on a CHD header. Whatever cannot be told (a name in another encoding,
//! a romset that cannot be listed, a line pointing out of the game's folder) is left alone:
//! the doubt goes to the game.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use crate::{Core, NeoGeoBios, NeoGeoBioses, Platform};

/// The card's BIOS folder, the cores' system directory.
pub const BIOS_DIR: &str = "BIOS";

#[path = "bios_requirements.rs"]
mod bios_requirements;
pub use bios_requirements::{bios_inventory, BiosRequirement};

/// A .cue or an .m3u is a few lines: anything past this is not read.
pub(crate) const MAX_SHEET_BYTES: u64 = 256 * 1024;
/// A disc has at most 99 tracks; a playlist, a handful of discs.
pub(crate) const MAX_CUE_FILES: usize = 99;
const MAX_M3U_DISCS: usize = 32;
/// No more is reported for one game: past this, the card needs more than a notice.
const MAX_BLOCKERS: usize = 100;
/// A name longer than this cannot be on the card (FAT holds 255 UTF-16 units a name): it is
/// neither looked for nor reported.
const MAX_NAME_UNITS: usize = 255;
const MAX_PATH_BYTES: usize = 1024;
/// A romset's central directory is a few kilobytes: a larger one is not read.
const MAX_ZIP_DIRECTORY: u64 = 4 * 1024 * 1024;

/// One thing that keeps a game from starting. `folder` is where the missing file goes, from
/// the card's root, with forward slashes and a trailing one ("Games/PS1/").
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Blocker {
    /// None of these BIOS files is where the game's core reads them.
    Bios {
        any_of: &'static [&'static str],
        folder: String,
    },
    /// The .cue names a file that is not there: the disc's data, or one of its tracks.
    CueFile {
        cue: String,
        file: String,
        track: Option<u32>,
        folder: String,
    },
    /// The .m3u names a disc that is not there.
    M3uDisc {
        m3u: String,
        disc: String,
        folder: String,
    },
    /// A file a PC game starts with is not there: its own, or one of Floppy's it needs.
    PortFile { file: String, folder: String },
    /// A .chd whose header is not one, a .cue or .m3u that lists nothing, or a .port that
    /// names no game Floppy knows.
    Unreadable { file: String, folder: String },
}

/// Everything `rom` lacks to play whole on `core`: its BIOS, every file its .cue names, every
/// disc of its .m3u. For a report of the card; a launch asks [`launch_blockers`].
pub fn check_game(root: &Path, rom: &Path, platform: Platform, core: Core) -> Vec<Blocker> {
    check_on(&Plain, root, rom, platform, core, Scope::Whole).blockers
}

/// Only what keeps `rom` from starting at all on `core`: its BIOS, the disc it starts from and
/// that disc's data. A missing music track or a missing second disc lets the game start, so
/// neither is here; nor is a .cue beside its `.bin` of the same name, which the cores fall
/// back to.
pub fn launch_blockers(root: &Path, rom: &Path, platform: Platform, core: Core) -> Vec<Blocker> {
    check_on(&Plain, root, rom, platform, core, Scope::Start).blockers
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Scope {
    Whole,
    Start,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Seen {
    Absent,
    Empty,
    There,
}

/// A file opened for a check.
pub(crate) trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

/// How a check asks the card: every question goes through here.
pub(crate) trait Card {
    fn look(&self, path: &Path) -> Seen;
    /// Whether a file that is there may be opened: a link can lead out of the card.
    fn holds(&self, path: &Path) -> bool;
    fn open(&self, path: &Path) -> io::Result<Box<dyn Source>>;
    /// `path` did not open, or did not read through.
    fn failed(&self, path: &Path, error: &io::Error);
}

/// For a launch: there or not, and nothing more.
pub(crate) struct Plain;

impl Card for Plain {
    fn look(&self, path: &Path) -> Seen {
        match path.is_file() {
            true => Seen::There,
            false => Seen::Absent,
        }
    }

    fn holds(&self, _: &Path) -> bool {
        true
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Source>> {
        // Opening a pipe or a device named .cue could wait forever.
        if !path.is_file() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Box::new(std::fs::File::open(path)?))
    }

    fn failed(&self, _: &Path, _: &io::Error) {}
}

#[derive(Default)]
pub(crate) struct Found {
    pub blockers: Vec<Blocker>,
    /// The files that are there without a byte, when the card tells them apart.
    pub empty: Vec<Blocker>,
    /// The files that did not open or did not read through.
    pub unread: Vec<Blocker>,
    /// More was wrong, or more was written in a sheet, than is told here.
    pub cut: bool,
}

impl Found {
    pub(crate) fn is_clean(&self) -> bool {
        [&self.blockers, &self.empty, &self.unread].iter().all(|l| l.is_empty())
    }

    fn there(&mut self, card: &dyn Card, root: &Path, path: &Path) -> bool {
        let seen = card.look(path);
        if seen == Seen::Empty {
            self.empty.push(unreadable(root, path));
        }
        seen != Seen::Absent
    }

    fn read<T>(
        &mut self,
        card: &dyn Card,
        root: &Path,
        path: &Path,
        parse: impl FnOnce(&mut dyn Source) -> io::Result<T>,
    ) -> Option<T> {
        card.open(path)
            .and_then(|mut file| parse(&mut *file))
            .inspect_err(|e| {
                card.failed(path, e);
                self.unread.push(unreadable(root, path));
            })
            .ok()
    }
}

pub(crate) fn check_on(
    card: &dyn Card,
    root: &Path,
    rom: &Path,
    platform: Platform,
    core: Core,
    scope: Scope,
) -> Found {
    let mut found = Found::default();
    bios(card, root, rom, platform, core, &mut found);
    match ext(rom).as_str() {
        "cue" => cue(card, root, rom, platform, scope, &mut found),
        "gdi" => gdi(card, root, rom, &mut found),
        "cdi" => cdi(card, root, rom, &mut found),
        "m3u" => m3u(card, root, rom, platform, scope, &mut found),
        "chd" => chd(card, root, rom, &mut found),
        "port" => port(card, root, rom, &mut found),
        _ => {}
    }
    for list in [&mut found.blockers, &mut found.empty] {
        found.cut |= list.len() > MAX_BLOCKERS;
        list.truncate(MAX_BLOCKERS);
    }
    found
}

fn fits_a_name(name: &str) -> bool {
    name.encode_utf16().take(MAX_NAME_UNITS + 1).count() <= MAX_NAME_UNITS
}

pub(crate) fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `dir` as the card names it: from the root, forward slashes, a trailing one.
fn folder_of(root: &Path, dir: &Path) -> String {
    let shown = dir.strip_prefix(root).unwrap_or(dir);
    let mut out = String::new();
    for part in shown.components() {
        if let Component::Normal(name) = part {
            out.push_str(&name.to_string_lossy());
            out.push('/');
        }
    }
    out
}

/// The BIOS a core's own documentation calls required, and nothing else.
///
/// - Geolith: aes.zip or neogeo.zip in the system directory (docs.libretro.com/library/geolith).
/// - FinalBurn Neo: neogeo.zip beside the romset, in `<system>/fbneo/` (the recommended place)
///   or in the system directory (the core's README, "BIOS"), unless the set carries it. Only
///   a set that reads as a Neo Geo one is asked for it: the core plays other boards too.
/// - FCEUmm and Nestopia, Famicom Disk System: disksys.rom in the system directory
///   (docs.libretro.com/library/fceumm and /nestopia).
/// - Nodosumi: boot.bin in `<system>/dc/` (the core's .info, firmware0, not optional).
///
/// Every other BIOS Floppy knows is optional (the PlayStation's, the Game Boys', the DS's).
///
/// One file that is not empty is enough, wherever it is: an empty one is only told when there is
/// none. But for an aes.zip, which Geolith starts on: that one is told unless the player's choice
/// passes over it.
fn bios(
    card: &dyn Card,
    root: &Path,
    rom: &Path,
    platform: Platform,
    core: Core,
    found: &mut Found,
) {
    let system = root.join(BIOS_DIR);
    let Some(rule) = bios_requirements::rule(root, rom.parent(), &ext(rom), platform, core) else {
        return;
    };
    let bios_requirements::Rule { any_of, places, folder, .. } = rule;
    let mut empty = None;
    for place in &places {
        match card.look(place) {
            Seen::There => {
                if core == Core::Geolith && starts_on_an_empty_aes(card, root, &system, found) {
                    found.empty.push(Blocker::Bios {
                        any_of: &["aes.zip"],
                        folder: folder_of(root, &system),
                    });
                }
                return;
            }
            // An empty .7z is no .zip to put back: that one is missing.
            Seen::Empty if ext(place) != "7z" => {
                empty.get_or_insert(place);
            }
            _ => {}
        }
    }
    if core == Core::Fbneo && !needs_neo_geo_bios(card, root, rom, found) {
        return;
    }
    let Some(empty) = empty else {
        return found.blockers.push(Blocker::Bios {
            any_of,
            folder: folder_of(root, &folder),
        });
    };
    let name = name_of(empty);
    let at = any_of.iter().position(|known| *known == name).unwrap_or(0);
    found.empty.push(Blocker::Bios {
        any_of: &any_of[at..=at],
        folder: folder_of(root, empty.parent().unwrap_or(&folder)),
    });
}

/// Geolith starts as the home console as soon as an aes.zip is there, even an empty one, unless
/// the player's choice says otherwise ([`crate::geolith_system`]).
fn starts_on_an_empty_aes(card: &dyn Card, root: &Path, system: &Path, found: &mut Found) -> bool {
    if card.look(&system.join("aes.zip")) != Seen::Empty {
        return false;
    }
    let (choice, _) = crate::neo_geo_choice();
    let neogeo = system.join("neogeo.zip");
    let unibios = choice == NeoGeoBios::UniBios
        && card.holds(&neogeo)
        && found
            .read(card, root, &neogeo, zip_names)
            .flatten()
            .is_some_and(|names| names.iter().any(|n| n.starts_with("uni-bios")));
    crate::geolith_system(choice, NeoGeoBioses { aes: true, unibios }) == "aes"
}

/// Whether a romset is a Neo Geo one that does not hold the BIOS itself. A Neo Geo set has
/// its program in a `.p1` and its sprites in a `.c1`; 000-lo.lo is in every neogeo.zip. A set
/// that cannot be listed, or that reads as another board's, is not blamed: FinalBurn Neo
/// plays those without neogeo.zip.
fn needs_neo_geo_bios(card: &dyn Card, root: &Path, set: &Path, found: &mut Found) -> bool {
    let Some(names) = found.read(card, root, set, zip_names).flatten() else {
        return false;
    };
    let ends = |end: &str| names.iter().any(|n| n.ends_with(end));
    ends(".p1") && ends(".c1") && !names.iter().any(|n| n == "000-lo.lo")
}

/// The names of the files a .zip lists, lowercased, without their folders. Read from its
/// central directory alone, with a bound on every read: None for a zip64, a directory past
/// [`MAX_ZIP_DIRECTORY`] or anything that is not laid out as a .zip.
fn zip_names(file: &mut dyn Source) -> io::Result<Option<Vec<String>>> {
    let len = file.seek(SeekFrom::End(0))?;
    // The end record is 22 bytes and a comment of at most 65535.
    let tail_len = len.min(22 + 65_535);
    let tail = bytes_at(file, len - tail_len, tail_len)?;
    let Some((entries, offset, size)) = zip_directory(&tail, len) else {
        return Ok(None);
    };
    let directory = bytes_at(file, offset, size)?;
    Ok(names_in(&directory, entries))
}

fn bytes_at(file: &mut dyn Source, at: u64, len: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = vec![0u8; len as usize];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn u16_at(bytes: &[u8], i: usize) -> Option<u64> {
    bytes.get(i..i + 2).map(|b| u64::from(u16::from_le_bytes([b[0], b[1]])))
}

/// How many files the .zip that ends on `tail` lists, and where: its offset and its size.
fn zip_directory(tail: &[u8], len: u64) -> Option<(u64, u64, u64)> {
    const END: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    let at = (0..=tail.len().checked_sub(22)?)
        .rev()
        .find(|&i| tail[i..i + 4] == END)?;
    let u32_at = |i: usize| {
        tail.get(i..i + 4)
            .map(|b| u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    };
    let entries = u16_at(tail, at + 10)?;
    let (size, offset) = (u32_at(at + 12)?, u32_at(at + 16)?);
    if entries == 0xffff || size == 0xffff_ffff || offset == 0xffff_ffff {
        return None;
    }
    (size <= MAX_ZIP_DIRECTORY && offset.checked_add(size)? <= len).then_some((entries, offset, size))
}

fn names_in(directory: &[u8], entries: u64) -> Option<Vec<String>> {
    const ENTRY: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    let mut names = Vec::new();
    let mut at = 0usize;
    for _ in 0..entries {
        if directory.get(at..at + 4)? != ENTRY {
            return None;
        }
        let name_len = u16_at(directory, at + 28)? as usize;
        let skipped = u16_at(directory, at + 30)? as usize + u16_at(directory, at + 32)? as usize;
        let name = directory.get(at + 46..at + 46 + name_len)?;
        let bare = name.rsplit(|b| *b == b'/' || *b == b'\\').next().unwrap_or(name);
        names.push(String::from_utf8_lossy(bare).to_ascii_lowercase());
        at += 46 + name_len + skipped;
    }
    Some(names)
}

/// The text of a sheet (.cue, .gdi, .m3u), its first [`MAX_SHEET_BYTES`]. None, and told, when it is
/// not a plain file that reads.
fn sheet(card: &dyn Card, root: &Path, path: &Path, found: &mut Found) -> Option<String> {
    let read = found.read(card, root, path, |file| {
        let mut bytes = Vec::new();
        file.take(MAX_SHEET_BYTES + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    });
    let Some(mut bytes) = read else {
        found.blockers.push(unreadable(root, path));
        return None;
    };
    found.cut |= bytes.len() as u64 > MAX_SHEET_BYTES;
    bytes.truncate(MAX_SHEET_BYTES as usize);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn unreadable(root: &Path, file: &Path) -> Blocker {
    Blocker::Unreadable {
        file: name_of(file),
        folder: folder_of(root, file.parent().unwrap_or(root)),
    }
}

/// A name written in the sheet, as a path under the sheet's folder: None when it is absolute,
/// climbs out with "..", or was garbled by the sheet's encoding.
pub(crate) fn inside(written: &str) -> Option<PathBuf> {
    if written.is_empty() || written.contains('\u{fffd}') || written.len() > MAX_PATH_BYTES {
        return None;
    }
    let slashed = written.replace('\\', "/");
    if slashed.starts_with('/') || slashed.contains(':') {
        return None;
    }
    let mut path = PathBuf::new();
    for part in slashed.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            name if !fits_a_name(name) => return None,
            name => path.push(name),
        }
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

/// The last name of what the sheet wrote, whatever folder it wrote before it.
pub(crate) fn bare(written: &str) -> &str {
    written.rsplit(['/', '\\']).next().unwrap_or(written)
}

/// `FILE "name" TYPE` or `FILE name TYPE`: the name.
pub(crate) fn cue_file(line: &str) -> Option<&str> {
    let rest = line.get(..4).filter(|k| k.eq_ignore_ascii_case("FILE"))?;
    let rest = line[rest.len()..].strip_prefix([' ', '\t'])?.trim();
    if let Some(quoted) = rest.strip_prefix('"') {
        return quoted.find('"').map(|end| &quoted[..end]);
    }
    match rest.rsplit_once([' ', '\t']) {
        Some((name, _type)) => Some(name.trim()),
        None => Some(rest),
    }
}

/// The disc a line of an .m3u names, a comment and an empty line none.
pub(crate) fn m3u_disc(line: &str) -> Option<&str> {
    // RetroArch's `file|label` names a disc with a label after the bar.
    let disc = line.split('|').next().unwrap_or(line).trim();
    (!line.starts_with('#') && !disc.is_empty()).then_some(disc)
}

fn cue_track(line: &str) -> Option<u32> {
    let rest = line.get(..5).filter(|k| k.eq_ignore_ascii_case("TRACK"))?;
    line[rest.len()..].split_whitespace().next()?.parse().ok()
}

/// The image a core falls back to when a .cue does not lead to its data: the same name with
/// the extension of an image (PCSX ReARMed tries these four).
pub(crate) fn image_beside(card: &dyn Card, sheet_path: &Path) -> bool {
    ["bin", "BIN", "img", "IMG"]
        .iter()
        .any(|ext| card.look(&sheet_path.with_extension(ext)) == Seen::There)
}

fn cue(
    card: &dyn Card,
    root: &Path,
    sheet_path: &Path,
    platform: Platform,
    scope: Scope,
    found: &mut Found,
) {
    // Nodosumi reads every file of the sheet as it opens it, and tries no other.
    let whole = platform == Platform::Dc;
    let image_beside = |card, path| !whole && image_beside(card, path);
    let Some(text) = sheet(card, root, sheet_path, found) else {
        return;
    };
    let dir = sheet_path.parent().unwrap_or(root);
    // Each file the sheet names, with the first track it holds.
    let mut files: Vec<(&str, Option<u32>)> = Vec::new();
    // A sheet may end its lines with a lone carriage return.
    for line in text.split(['\n', '\r']) {
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = cue_file(line) {
            if files.len() == MAX_CUE_FILES {
                found.cut = true;
                break;
            }
            files.push((name, None));
        } else if let (Some(track), Some(last)) = (cue_track(line), files.last_mut()) {
            last.1.get_or_insert(track);
        }
    }
    // To start, a disc needs its first file, the data; and a core that does not find it
    // tries the image of the sheet's own name.
    if scope == Scope::Start && !whole {
        if image_beside(card, sheet_path) {
            return;
        }
        files.truncate(1);
    }
    if files.is_empty() {
        // The cores play that image without a word of the sheet.
        if image_beside(card, sheet_path) {
            return;
        }
        return found.blockers.push(unreadable(root, sheet_path));
    }
    let mut seen = std::collections::HashSet::new();
    for (at, (written, track)) in files.into_iter().enumerate() {
        let file = bare(written);
        // The name garbled by the sheet's encoding cannot be compared with the card's, and
        // one too long for the card was never a file of it.
        if file.is_empty() || written.contains('\u{fffd}') || !fits_a_name(file) {
            continue;
        }
        if !seen.insert(file.to_lowercase()) {
            continue;
        }
        // As written when it stays under the sheet's folder, else beside the sheet: a sheet
        // that kept its ripper's own folder is read that way by the cores too.
        let as_written = inside(written).is_some_and(|rel| found.there(card, root, &dir.join(rel)));
        if as_written || !whole && found.there(card, root, &dir.join(file)) {
            continue;
        }
        // The disc's data is read from that image then: nothing is lost.
        if at == 0 && image_beside(card, sheet_path) {
            continue;
        }
        found.blockers.push(Blocker::CueFile {
            cue: name_of(sheet_path),
            file: file.to_string(),
            track,
            folder: folder_of(root, dir),
        });
    }
}

/// A line of a .gdi: `number lba type sector-size "file" offset`. The track and its file.
fn gdi_track(line: &str) -> Option<(u32, &str)> {
    let mut rest = line.trim();
    let mut numbers = [0u32; 4];
    for number in &mut numbers {
        let (word, after) = rest.split_once([' ', '\t'])?;
        *number = word.parse().ok()?;
        rest = after.trim_start();
    }
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    let (file, offset) = match quote {
        Some(quote) => rest[1..].split_once(quote)?,
        None => rest.split_once([' ', '\t'])?,
    };
    offset.trim().parse::<u32>().ok()?;
    Some((numbers[0], file))
}

/// Nodosumi stops the whole program on a track it does not find, so every one is asked for even
/// to start.
fn gdi(card: &dyn Card, root: &Path, sheet_path: &Path, found: &mut Found) {
    let Some(text) = sheet(card, root, sheet_path, found) else {
        return;
    };
    let dir = sheet_path.parent().unwrap_or(root);
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let count = lines.next().and_then(|line| line.parse::<usize>().ok());
    // The game itself is on the third track.
    let tracks = count
        .filter(|count| (3..=MAX_CUE_FILES).contains(count))
        .and_then(|count| {
            let tracks: Option<Vec<_>> = lines.take(count).map(gdi_track).collect();
            tracks.filter(|tracks| tracks.len() == count)
        })
        .filter(|tracks| tracks.iter().zip(1..).all(|((track, _), at)| *track == at));
    let Some(tracks) = tracks else {
        return found.blockers.push(unreadable(root, sheet_path));
    };
    for (track, file) in tracks {
        if inside(file).is_some_and(|rel| found.there(card, root, &dir.join(rel))) {
            continue;
        }
        found.blockers.push(Blocker::CueFile {
            cue: name_of(sheet_path),
            file: bare(file).to_string(),
            track: Some(track),
            folder: folder_of(root, dir),
        });
    }
}

/// A .cdi ends on its version and on where its header is. Nodosumi takes a file without them, a
/// copy cut short for one, for a bare program and writes it all over its memory.
fn cdi(card: &dyn Card, root: &Path, path: &Path, found: &mut Found) {
    let reads = found.read(card, root, path, |file| {
        let len = file.seek(SeekFrom::End(0))?;
        if len < 8 {
            return Ok(false);
        }
        let end = bytes_at(file, len - 8, 8)?;
        let word = |at: usize| u32::from_le_bytes([end[at], end[at + 1], end[at + 2], end[at + 3]]);
        let header = u64::from(word(4));
        Ok((0x8000_0004..=0x8000_0006).contains(&word(0)) && header > 0 && header < len)
    });
    if reads != Some(true) {
        found.blockers.push(unreadable(root, path));
    }
}

fn port(card: &dyn Card, root: &Path, file: &Path, found: &mut Found) {
    let Some(game) = found.read(card, root, file, |file| crate::port::named(file)).flatten() else {
        return found.blockers.push(unreadable(root, file));
    };
    let missing = crate::port::missing(root, game, |path| found.there(card, root, path));
    found.blockers.extend(missing.iter().map(|path| {
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        Blocker::PortFile {
            file: file.to_string(),
            folder: format!("{folder}/"),
        }
    }));
}

fn m3u(
    card: &dyn Card,
    root: &Path,
    list: &Path,
    platform: Platform,
    scope: Scope,
    found: &mut Found,
) {
    let Some(text) = sheet(card, root, list, found) else {
        return;
    };
    let dir = list.parent().unwrap_or(root);
    let mut discs: Vec<&str> = text
        .split(['\n', '\r'])
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter_map(m3u_disc)
        .take(MAX_M3U_DISCS + 1)
        .collect();
    found.cut |= discs.len() > MAX_M3U_DISCS;
    discs.truncate(MAX_M3U_DISCS);
    if discs.is_empty() {
        return found.blockers.push(unreadable(root, list));
    }
    // The game starts from its first disc: the others are asked for when it wants them.
    // Not on the Dreamcast, whose core stops the whole program on one it cannot read.
    if scope == Scope::Start && platform != Platform::Dc {
        discs.truncate(1);
    }
    let mut seen = std::collections::HashSet::new();
    for written in discs {
        // A line that leaves the game's folder is neither opened nor blamed, and a disc
        // listed twice is read once.
        let Some(rel) = inside(written) else {
            continue;
        };
        if !seen.insert(written.replace('\\', "/").to_lowercase()) {
            continue;
        }
        let disc = dir.join(&rel);
        if !found.there(card, root, &disc) {
            found.blockers.push(Blocker::M3uDisc {
                m3u: name_of(list),
                disc: name_of(&rel),
                folder: folder_of(root, disc.parent().unwrap_or(dir)),
            });
            continue;
        }
        if !card.holds(&disc) {
            continue;
        }
        match ext(&disc).as_str() {
            "cue" => cue(card, root, &disc, platform, scope, found),
            "gdi" => gdi(card, root, &disc, found),
            "cdi" => cdi(card, root, &disc, found),
            "chd" => chd(card, root, &disc, found),
            _ => {}
        }
    }
}

/// The header lengths of CHD versions 1 to 5, as MAME's src/lib/util/chd.h gives them.
const CHD_HEADERS: [u64; 5] = [76, 80, 120, 108, 124];

/// A CHD opens on the tag `MComprHD`, its header's length and its version, both big-endian
/// (chd.h). Anything else is not a CHD a core can open.
fn chd_header_reads(file: &mut dyn Source) -> io::Result<bool> {
    let len = file.seek(SeekFrom::End(0))?;
    if len < 16 {
        return Ok(false);
    }
    let head = bytes_at(file, 0, 16)?;
    if &head[..8] != b"MComprHD" {
        return Ok(false);
    }
    let word = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (length, version) = (u64::from(word(8)), word(12));
    let Some(expected) = version
        .checked_sub(1)
        .and_then(|v| CHD_HEADERS.get(v as usize))
    else {
        return Ok(false);
    };
    Ok(length == *expected && len >= length)
}

fn chd(card: &dyn Card, root: &Path, path: &Path, found: &mut Found) {
    if found.read(card, root, path, chd_header_reads) != Some(true) {
        found.blockers.push(unreadable(root, path));
    }
}
