use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use slot_store::archive::{is_left_behind, is_zip};
use slot_store::Platform;

use super::already::{same_game, Same};
use super::api::{Api, ApiError, Cancel, Install, Outcome, Room};
use super::card_alias;
use super::platforms::{target, Target};
use super::resume;
use super::zip_list::{self, Refused};
use crate::server::card_name;

pub const TEMP_DIR: &str = "Cache/romm";

const CHUNK: usize = 64 * 1024;
const CARD_FULL: &str = "Card is full";
const TOO_BIG: &str = "Game is too big";
const SAVE_FAILED: &str = "Could not save the game";
const TOO_MANY_FILES: &str = "Too many files in one folder";
const UNSUPPORTED_FILE: &str = "Unsupported file type";
const MULTI_FILE: &str = "Multi-file ROMs are not supported";
const BAD_ZIP: &str = "Zip could not be read";
const BAD_NAME: &str = "The card cannot store this file name";
/// In bytes: a name this long fits every card.
const MAX_NAME: usize = 255;

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub outcome: Outcome,
    pub stem: Option<String>,
    pub platform: Option<Platform>,
    /// The game that was already there, when it is known to be the one asked for.
    pub same: Option<Same>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stopped {
    Cancelled,
    Offline,
    /// The server answered, and the answer could not be read to its end.
    Dropped,
    Transient,
    Lost(ApiError),
}

#[cfg(not(unix))]
pub fn free_space(_path: &Path) -> u64 {
    u64::MAX
}

#[cfg(unix)]
pub fn free_space(path: &Path) -> u64 {
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else {
        return 0;
    };
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return 0;
    }
    (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64)
}

pub fn sweep(root: &Path) {
    sweep_but(root, None);
}

/// Clears what downloads left, but for that of the request `keep`.
pub(super) fn sweep_but(root: &Path, keep: Option<&str>) {
    let keep = keep.map(temp_stem);
    let Ok(entries) = std::fs::read_dir(root.join(TEMP_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if keep.is_some() && path.file_stem().and_then(|s| s.to_str()) == keep.as_deref() {
            continue;
        }
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn failed(reason: &str) -> Result<Finished, Stopped> {
    Ok(Finished {
        outcome: Outcome::Failed(reason.to_string()),
        stem: None,
        platform: None,
        same: None,
    })
}

fn stopped(error: ApiError) -> Result<Finished, Stopped> {
    match error {
        ApiError::Offline => Err(Stopped::Offline),
        ApiError::Dropped => Err(Stopped::Dropped),
        ApiError::Server(_) | ApiError::Truncated => Err(Stopped::Transient),
        ApiError::Cancelled => Err(Stopped::Cancelled),
        ApiError::Write(_) => failed(CARD_FULL),
        ApiError::TooBig => failed(TOO_BIG),
        ApiError::Client(n) => failed(&format!("RomM refused the request ({n})")),
        lost @ (ApiError::Unauthorized | ApiError::NotFound) => Err(Stopped::Lost(lost)),
    }
}

fn base_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    last.trim_end_matches([' ', '.']).trim_start().to_string()
}

fn temp_stem(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if clean.is_empty() {
        "request".to_string()
    } else {
        clean
    }
}

fn part_of(root: &Path, id: &str) -> PathBuf {
    root.join(TEMP_DIR).join(format!("{}.part", temp_stem(id)))
}

/// How much of the game the request `id` asks for is kept for its next try.
pub(super) fn kept_len(root: &Path, id: &str) -> u64 {
    std::fs::metadata(part_of(root, id)).map_or(0, |m| m.len())
}

/// A cue, a gdi or an m3u only names the files the game is in.
fn names_others(platform: Platform, name: &str) -> bool {
    let ext = Path::new(name).extension().unwrap_or_default();
    matches!(platform, Platform::Ps1 | Platform::Dc)
        && ["cue", "gdi", "m3u"].iter().any(|e| ext.eq_ignore_ascii_case(e))
}

/// `name`, or for an EBOOT.PBP, as many PSP and PlayStation games are called, that of the `game`
/// in RomM.
fn own_name(name: String, game: &str) -> String {
    let path = Path::new(&name);
    let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
    if ext != "pbp"
        || !path
            .file_stem()
            .is_some_and(|s| s.eq_ignore_ascii_case("eboot"))
    {
        return name;
    }
    let game = base_name(game);
    let bare = match game.rsplit_once('.') {
        Some((bare, end)) if ["zip", "pbp"].iter().any(|e| end.eq_ignore_ascii_case(e)) => bare,
        _ => &game,
    };
    match base_name(bare) {
        bare if bare.is_empty() => name,
        bare => format!("{bare}.pbp"),
    }
}

/// Whether the card can store a game under `name`, and the shelf show it, its saves apart from
/// those of any other.
fn storable(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    card_name(name).is_ok()
        && !name.starts_with('.')
        && name.len() <= MAX_NAME
        && !stem.ends_with('.')
        && !is_short_name(stem)
}

/// The form of the short names a card makes up: `ZELDAA~1`, or `ZELDAA~1.EXT`.
fn is_short_name(stem: &str) -> bool {
    let stem = match stem.rsplit_once('.') {
        Some((base, ext)) if ext.chars().count() <= 3 => base,
        _ => stem,
    };
    stem.chars().count() <= 8
        && stem.rsplit_once('~').is_some_and(|(_, number)| {
            !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
        })
}

/// Whether `name` would land on a file of `dir`, or share the saves of a game there: they go by
/// the name with no extension.
fn is_taken(dir: &Path, platform: Platform, name: &str) -> io::Result<bool> {
    let missing = |e: &io::Error| e.kind() == io::ErrorKind::NotFound;
    // A card drops the last dots of a folder's name.
    let stem = |path: &Path| {
        path.file_stem()
            .map(|s| card_alias::fold(s.to_string_lossy().trim_end_matches('.')))
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if missing(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let there = PathBuf::from(entry?.file_name());
        let same = card_alias::fold(&there.to_string_lossy()) == card_alias::fold(name);
        if same || platform.accepts(&there) && stem(&there) == stem(Path::new(name)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn already_installed() -> Result<Finished, Stopped> {
    Ok(Finished {
        outcome: Outcome::AlreadyInstalled,
        stem: None,
        platform: None,
        same: None,
    })
}

/// Why a game cannot go in `dir` under `name`, if anything stands in its way.
pub(super) fn in_the_way(
    root: &Path,
    dir: &Path,
    platform: Platform,
    name: &str,
) -> Option<Result<Finished, Stopped>> {
    match is_taken(dir, platform, name) {
        Ok(false) => {}
        Ok(true) => return Some(already_installed()),
        Err(_) => return Some(failed(SAVE_FAILED)),
    }
    // Not listed, and found: the short name of another game, which the rename would replace.
    match std::fs::symlink_metadata(dir.join(name)) {
        Ok(_) => return Some(failed(BAD_NAME)),
        Err(e) => match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::InvalidFilename => {}
            _ => return Some(failed(SAVE_FAILED)),
        },
    }
    let stem = Path::new(name).file_stem()?.to_string_lossy();
    match card_alias::is_anothers(root, platform, &stem) {
        Ok(false) => None,
        Ok(true) => Some(failed(BAD_NAME)),
        Err(e) if e.kind() == io::ErrorKind::Other => Some(failed(TOO_MANY_FILES)),
        Err(_) => Some(failed(SAVE_FAILED)),
    }
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn install(
    root: &Path,
    api: &dyn Api,
    req: &Install,
    cancel: &Cancel,
    free: fn(&Path) -> u64,
) -> Result<Finished, Stopped> {
    let part = part_of(root, &req.id);
    let result = bring(root, api, req, cancel, free, &part);
    match result {
        // It is asked for again: the next try goes on from there.
        Err(Stopped::Cancelled | Stopped::Offline | Stopped::Dropped | Stopped::Transient) => {
            resume::forget_if_useless(&part)
        }
        Ok(_) | Err(Stopped::Lost(_)) => resume::forget(&part),
    }
    result
}

fn bring(
    root: &Path,
    api: &dyn Api,
    req: &Install,
    cancel: &Cancel,
    free: fn(&Path) -> u64,
    part: &Path,
) -> Result<Finished, Stopped> {
    if cancel.is_set() {
        return Err(Stopped::Cancelled);
    }
    let rom = match api.rom(req.rom_id) {
        Ok(rom) => rom,
        Err(e) => return stopped(e),
    };
    let Some(target) = target(&rom.platform_slug) else {
        return failed("This console does not play this platform");
    };
    let platform = target.platform;
    if req.file_ids.len() > 1 {
        return failed(MULTI_FILE);
    }
    let (fs_name, size) = match req.file_ids.as_slice() {
        [id] => rom.files.iter().find(|file| file.id == *id),
        _ => None,
    }
    .map_or((rom.fs_name.as_str(), rom.size), |file| {
        (file.file_name.as_str(), file.size)
    });
    let name = own_name(base_name(fs_name), &rom.fs_name);
    if name.is_empty() {
        return failed(UNSUPPORTED_FILE);
    }
    // A Neo Geo zip is the game itself.
    let packed = is_zip(Path::new(&name)) && platform != Platform::NeoGeo;
    if !packed && !platform.accepts(Path::new(&name)) {
        return failed(UNSUPPORTED_FILE);
    }
    if names_others(platform, &name) {
        return failed(MULTI_FILE);
    }
    let games = root.join("Games").join(platform.dir_name());
    // The name of a zip to open is not stored.
    if !packed {
        if !storable(&name) {
            return failed(BAD_NAME);
        }
        if let Some(why) = in_the_way(root, &games, platform, &name) {
            return why.map(|done| Finished {
                same: match (&done.outcome, size) {
                    (Outcome::AlreadyInstalled, Some(size)) => {
                        same_game(&games, platform, &name, size)
                    }
                    _ => None,
                },
                ..done
            });
        }
    }

    let temp_dir = root.join(TEMP_DIR);
    if std::fs::create_dir_all(&temp_dir).is_err() {
        return failed(CARD_FULL);
    }
    let unpacked = part.with_extension("rom");
    let _temp = Temp(unpacked.clone());

    let room = Room {
        max: target.max,
        free: &|| free(root),
    };
    if let Err(e) = api.download(req.rom_id, fs_name, &req.file_ids, part, &room, cancel) {
        return stopped(e);
    }
    if cancel.is_set() {
        return Err(Stopped::Cancelled);
    }

    let (source, final_name) = if packed {
        let inner = match unpack(part, &unpacked, target, &rom.fs_name, &room, cancel) {
            Ok(inner) => inner,
            Err(result) => return result,
        };
        (unpacked.clone(), inner)
    } else {
        (part.to_path_buf(), name)
    };

    // Before the last look at the folder: on a big game this takes a while.
    let synced = OpenOptions::new().write(true).open(&source);
    if synced.and_then(|file| file.sync_all()).is_err() {
        return failed(CARD_FULL);
    }
    if cancel.is_set() {
        return Err(Stopped::Cancelled);
    }
    // Not every folder is made when the console starts.
    if std::fs::create_dir_all(&games).is_err() {
        return failed(SAVE_FAILED);
    }
    let size = std::fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
    let same_device = match (std::fs::metadata(&source), std::fs::metadata(&games)) {
        #[cfg(unix)]
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => true,
    };
    if !same_device && free(&games) < size {
        return failed(CARD_FULL);
    }
    // Last thing before the rename, which would replace what is there.
    if let Some(why) = in_the_way(root, &games, platform, &final_name) {
        return why;
    }
    let landed = games.join(&final_name);
    if std::fs::rename(&source, &landed).is_err() {
        return failed(SAVE_FAILED);
    }
    slot_store::sync_dir(&landed);
    let rom_stem = Path::new(&final_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());
    Ok(Finished {
        outcome: Outcome::Done,
        stem: rom_stem,
        platform: Some(platform),
        same: None,
    })
}

fn unpack(
    part: &Path,
    unpacked: &Path,
    target: Target,
    game: &str,
    room: &Room,
    cancel: &Cancel,
) -> Result<String, Result<Finished, Stopped>> {
    let mut archive = zip_list::open(part).map_err(|refused| match refused {
        Refused::Unreadable => failed(BAD_ZIP),
        Refused::TooMany => failed("Zip holds too many files"),
    })?;
    let mut found: Vec<(usize, String)> = Vec::new();
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index_raw(index) else {
            continue;
        };
        if entry.is_dir() || is_left_behind(entry.name()) {
            continue;
        }
        let name = base_name(entry.name());
        let path = Path::new(&name);
        if !name.is_empty() && !is_zip(path) && target.platform.accepts(path) {
            found.push((index, name));
        }
    }
    let (index, name) = match found.len() {
        0 => return Err(failed("Zip holds no playable ROM")),
        1 => found.remove(0),
        _ => return Err(failed("Zip holds more than one ROM")),
    };
    if names_others(target.platform, &name) {
        return Err(failed(MULTI_FILE));
    }
    let name = own_name(name, game);
    if !storable(&name) {
        return Err(failed(BAD_NAME));
    }
    let mut entry = archive.by_index(index).map_err(|_| failed(BAD_ZIP))?;
    let mut left = entry.size();
    room.check(left, left).map_err(stopped)?;
    let mut out = File::create(unpacked).map_err(|_| failed(CARD_FULL))?;
    let mut buf = vec![0u8; CHUNK];
    loop {
        if cancel.is_set() {
            return Err(Err(Stopped::Cancelled));
        }
        let n = entry.read(&mut buf).map_err(|_| failed(BAD_ZIP))?;
        if n == 0 {
            break;
        }
        // The room was checked for the size the zip announces: not one byte more is written.
        left = left.checked_sub(n as u64).ok_or_else(|| failed(BAD_ZIP))?;
        out.write_all(&buf[..n]).map_err(|_| failed(CARD_FULL))?;
    }
    out.flush().map_err(|_| failed(CARD_FULL))?;
    Ok(name)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// `storable` stops these names sooner; on a card that puts no number in its short names,
    /// nothing but the card tells.
    #[test]
    fn a_name_the_card_takes_for_another_games_is_refused() {
        for (platform, mine, theirs) in [
            (
                Platform::Gba,
                "Saves/GBA/Pokemon Emeraude.sav",
                "POKEMO~1.gba",
            ),
            (
                Platform::Gba,
                "States/GBA/mgba/Pokemon Emeraude",
                "POKEMO~1.gba",
            ),
            (
                Platform::Snes,
                "Games/SNES/Pokemon Emeraude.sfc",
                "POKEMO~1.smc",
            ),
            (
                Platform::Snes,
                "Games/SNES/Pokemon Emeraude.sfc",
                "POKEMO~1.sfc",
            ),
            (
                Platform::Snes,
                "Games/SNES/Pokemon Emeraude.zip",
                "POKEMO~1.smc",
            ),
            (
                Platform::Nes,
                "Games/NES/Pokemon Emeraude.unif",
                "POKEMO~1.nes",
            ),
        ] {
            let card = tempfile::tempdir().unwrap();
            let games = card.path().join("Games").join(platform.dir_name());
            std::fs::create_dir_all(&games).unwrap();
            let mine = card.path().join(mine);
            std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
            std::fs::write(&mine, b"mine").unwrap();
            let why = in_the_way(card.path(), &games, platform, theirs);
            assert_eq!(why, Some(failed(BAD_NAME)), "{} {theirs}", mine.display());
        }
    }
}
