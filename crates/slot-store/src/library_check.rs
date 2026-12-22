//! What keeps a game from starting, and the games a card holds twice. Read only: nothing here
//! writes, renames or removes a file.
//!
//! A game is only blamed for what is proven: the BIOS a core cannot do without (its own
//! documentation says "Required"), a file its .cue or .m3u names and the card lacks, a .chd
//! that does not open on a CHD header. Whatever cannot be told (a name in another encoding,
//! a romset that cannot be listed, a line pointing out of the game's folder) is left alone:
//! the doubt goes to the game.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::{Core, Platform};

/// The card's BIOS folder, the cores' system directory.
pub const BIOS_DIR: &str = "BIOS";

/// A .cue or an .m3u is a few lines: anything past this is not read.
const MAX_SHEET_BYTES: u64 = 256 * 1024;
/// A disc has at most 99 tracks; a playlist, a handful of discs.
const MAX_CUE_FILES: usize = 99;
const MAX_M3U_DISCS: usize = 32;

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
    /// A .chd whose header is not one, or a .cue or .m3u that lists nothing.
    Unreadable { file: String, folder: String },
}

/// What keeps `rom` from starting on `core`, empty when nothing is known against it.
pub fn check_game(root: &Path, rom: &Path, platform: Platform, core: Core) -> Vec<Blocker> {
    let mut found = Vec::new();
    bios(root, rom, platform, core, &mut found);
    match ext(rom).as_str() {
        "cue" => cue(root, rom, &mut found),
        "m3u" => m3u(root, rom, &mut found),
        "chd" => chd(root, rom, &mut found),
        _ => {}
    }
    found
}

fn ext(path: &Path) -> String {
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
///   or in the system directory (the core's README, "BIOS"), unless the set carries it.
/// - FCEUmm and Nestopia, Famicom Disk System: disksys.rom in the system directory
///   (docs.libretro.com/library/fceumm and /nestopia).
///
/// Every other BIOS Floppy knows is optional (the PlayStation's, the Game Boys', the DS's).
fn bios(root: &Path, rom: &Path, platform: Platform, core: Core, found: &mut Vec<Blocker>) {
    let system = root.join(BIOS_DIR);
    let has = |dir: &Path, name: &str| dir.join(name).is_file();
    let (any_of, missing, folder): (&'static [&'static str], bool, PathBuf) = match (platform, core) {
        (Platform::NeoGeo, Core::Geolith) => (
            &["neogeo.zip", "aes.zip"],
            !has(&system, "neogeo.zip") && !has(&system, "aes.zip"),
            system.clone(),
        ),
        (Platform::NeoGeo, Core::Fbneo) => {
            let fbneo = system.join("fbneo");
            let beside = rom.parent().is_some_and(|dir| has(dir, "neogeo.zip"));
            let there = beside || has(&fbneo, "neogeo.zip") || has(&system, "neogeo.zip");
            (&["neogeo.zip"], !there && !carries_neo_geo_bios(rom), fbneo)
        }
        (Platform::Nes, Core::Fceumm | Core::Nestopia) if ext(rom) == "fds" => {
            (&["disksys.rom"], !has(&system, "disksys.rom"), system.clone())
        }
        _ => return,
    };
    if missing {
        found.push(Blocker::Bios {
            any_of,
            folder: folder_of(root, &folder),
        });
    }
}

/// Whether a Neo Geo romset holds the BIOS itself (000-lo.lo is in every neogeo.zip), or
/// cannot be listed: then it is not blamed for a BIOS it may hold.
fn carries_neo_geo_bios(set: &Path) -> bool {
    if !set.is_file() {
        return true;
    }
    let Some(zip) = std::fs::File::open(set)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
    else {
        return true;
    };
    let carried = zip.file_names().any(|n| {
        n.rsplit(['/', '\\'])
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case("000-lo.lo"))
    });
    carried
}

/// The first bytes of a sheet (.cue, .m3u), or None when it is not a plain file that reads.
fn sheet(path: &Path) -> Option<String> {
    // Opening a pipe or a device named .cue could wait forever.
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_SHEET_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn unreadable(root: &Path, file: &Path, found: &mut Vec<Blocker>) {
    found.push(Blocker::Unreadable {
        file: name_of(file),
        folder: folder_of(root, file.parent().unwrap_or(root)),
    });
}

/// A name written in the sheet, as a path under the sheet's folder: None when it is absolute,
/// climbs out with "..", or was garbled by the sheet's encoding.
fn inside(written: &str) -> Option<PathBuf> {
    if written.is_empty() || written.contains('\u{fffd}') {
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
            name => path.push(name),
        }
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

/// The last name of what the sheet wrote, whatever folder it wrote before it.
fn bare(written: &str) -> &str {
    written.rsplit(['/', '\\']).next().unwrap_or(written)
}

/// `FILE "name" TYPE` or `FILE name TYPE`: the name.
fn cue_file(line: &str) -> Option<&str> {
    let rest = line.get(..4).filter(|k| k.eq_ignore_ascii_case("FILE"))?;
    let rest = line[rest.len()..].strip_prefix([' ', '\t'])?.trim();
    if let Some(quoted) = rest.strip_prefix('"') {
        return quoted.rfind('"').map(|end| &quoted[..end]);
    }
    match rest.rsplit_once([' ', '\t']) {
        Some((name, _type)) => Some(name.trim()),
        None => Some(rest),
    }
}

fn cue_track(line: &str) -> Option<u32> {
    let rest = line.get(..5).filter(|k| k.eq_ignore_ascii_case("TRACK"))?;
    line[rest.len()..].split_whitespace().next()?.parse().ok()
}

fn cue(root: &Path, sheet_path: &Path, found: &mut Vec<Blocker>) {
    let Some(text) = sheet(sheet_path) else {
        return unreadable(root, sheet_path, found);
    };
    let dir = sheet_path.parent().unwrap_or(root);
    // Each file the sheet names, with the first track it holds.
    let mut files: Vec<(&str, Option<u32>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = cue_file(line) {
            if files.len() == MAX_CUE_FILES {
                break;
            }
            files.push((name, None));
        } else if let (Some(track), Some(last)) = (cue_track(line), files.last_mut()) {
            last.1.get_or_insert(track);
        }
    }
    if files.is_empty() {
        return unreadable(root, sheet_path, found);
    }
    let mut seen = std::collections::HashSet::new();
    for (written, track) in files {
        let file = bare(written);
        // The name garbled by the sheet's encoding cannot be compared with the card's.
        if file.is_empty() || written.contains('\u{fffd}') || !seen.insert(file.to_lowercase()) {
            continue;
        }
        // As written when it stays under the sheet's folder, else beside the sheet: a sheet
        // that kept its ripper's own folder is read that way by the cores too.
        let as_written = inside(written).is_some_and(|rel| dir.join(rel).is_file());
        if as_written || dir.join(file).is_file() {
            continue;
        }
        found.push(Blocker::CueFile {
            cue: name_of(sheet_path),
            file: file.to_string(),
            track,
            folder: folder_of(root, dir),
        });
    }
}

fn m3u(root: &Path, list: &Path, found: &mut Vec<Blocker>) {
    let Some(text) = sheet(list) else {
        return unreadable(root, list, found);
    };
    let dir = list.parent().unwrap_or(root);
    let discs: Vec<&str> = text
        .lines()
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        // RetroArch's `file|label` names a disc with a label after the bar.
        .map(|line| line.split('|').next().unwrap_or(line).trim())
        .filter(|line| !line.is_empty())
        .take(MAX_M3U_DISCS)
        .collect();
    if discs.is_empty() {
        return unreadable(root, list, found);
    }
    for written in discs {
        // A line that leaves the game's folder is neither opened nor blamed.
        let Some(rel) = inside(written) else {
            continue;
        };
        let disc = dir.join(&rel);
        if !disc.is_file() {
            found.push(Blocker::M3uDisc {
                m3u: name_of(list),
                disc: name_of(&rel),
                folder: folder_of(root, disc.parent().unwrap_or(dir)),
            });
            continue;
        }
        match ext(&disc).as_str() {
            "cue" => cue(root, &disc, found),
            "chd" => chd(root, &disc, found),
            _ => {}
        }
    }
}

/// The header lengths of CHD versions 1 to 5, as MAME's src/lib/util/chd.h gives them.
const CHD_HEADERS: [u64; 5] = [76, 80, 120, 108, 124];

/// A CHD opens on the tag `MComprHD`, its header's length and its version, both big-endian
/// (chd.h). Anything else is not a CHD a core can open.
fn chd_header_reads(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 16];
    if file.read_exact(&mut head).is_err() || &head[..8] != b"MComprHD" {
        return false;
    }
    let word = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (length, version) = (u64::from(word(8)), word(12));
    let Some(expected) = version
        .checked_sub(1)
        .and_then(|v| CHD_HEADERS.get(v as usize))
    else {
        return false;
    };
    length == *expected && file.metadata().is_ok_and(|m| m.len() >= length)
}

fn chd(root: &Path, path: &Path, found: &mut Vec<Blocker>) {
    if !chd_header_reads(path) {
        unreadable(root, path, found);
    }
}

/// The games of the card that hold the very same bytes under different names, a group for
/// each content, in the order of their paths. Empty files are nobody's twins.
///
/// This reads every game the card holds, twins to their last byte: it is for a report asked
/// for, never for the start or a launch.
pub fn duplicates(root: &Path) -> Vec<Vec<PathBuf>> {
    let mut by_size: std::collections::BTreeMap<u64, Vec<PathBuf>> = Default::default();
    for platform in Platform::ALL {
        let dir = root.join("Games").join(platform.dir_name());
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if crate::scan::is_hidden(&path) || !platform.accepts(&path) {
                continue;
            }
            // Never a link, a pipe or a device: only the card's own plain files are read.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file() && meta.len() > 0 {
                by_size.entry(meta.len()).or_default().push(path);
            }
        }
    }
    let mut groups = Vec::new();
    for (_, mut same_size) in by_size {
        if same_size.len() < 2 {
            continue;
        }
        same_size.sort();
        same_size.dedup();
        // Each file joins the first group whose bytes it shares.
        let mut alike: Vec<Vec<PathBuf>> = Vec::new();
        for path in same_size {
            match alike.iter_mut().find(|group| same_bytes(&group[0], &path)) {
                Some(group) => group.push(path),
                None => alike.push(vec![path]),
            }
        }
        groups.extend(alike.into_iter().filter(|group| group.len() > 1));
    }
    groups.sort();
    groups
}

/// Whether two files of the same length hold the same bytes. A file that cannot be read is
/// nobody's twin.
fn same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let (mut left, mut right) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let Ok(n) = a.read(&mut left) else {
            return false;
        };
        if n == 0 {
            // The other must end here too.
            return matches!(b.read(&mut right[..1]), Ok(0));
        }
        if b.read_exact(&mut right[..n]).is_err() || left[..n] != right[..n] {
            return false;
        }
    }
}
