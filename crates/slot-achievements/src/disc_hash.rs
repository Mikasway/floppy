//! The RetroAchievements hash of a disc. PlayStation: `rc_hash_psx` of rcheevos 12.5.0
//! (`src/rhash/hash_disc.c`), rewritten rather than vendored: the C walks directory records and
//! SYSTEM.CNF past the end of its buffers when a damaged disc leaves them unfinished.
use std::path::Path;

use crate::disc::{Disc, SECTOR};
use crate::md5;

pub(crate) fn dreamcast(path: &Path) -> Result<String, String> {
    use crate::{disc, disc_tracks};
    let path = if disc::has_ext(path, "m3u") { disc::first_disc(path)? } else { path.to_path_buf() };
    let tracks = if disc::has_ext(&path, "gdi") {
        disc_tracks::gdi(&path)?
    } else if disc::has_ext(&path, "chd") {
        disc_tracks::chd(&path)?
    } else if disc::has_ext(&path, "cue") {
        return dreamcast_hash(Disc::open(&path)?, || Err("Missing last Dreamcast track".into()));
    } else {
        return Err("Unsupported Dreamcast disc format for achievements".into());
    };
    let first = tracks.first().ok_or("No Dreamcast data track")?;
    let last = tracks.last().unwrap();
    // Try the high-density track first. A MIL-CD has its boot header on the first data track.
    let third = tracks.iter().find(|t| t.number == 3);
    let primary = match third {
        Some(track) => {
            let mut disc = Disc::window(&track.path, track)?;
            if dc_header(&mut disc)?.is_some() { disc } else { Disc::window(&first.path, first)? }
        }
        None => Disc::window(&first.path, first)?,
    };
    dreamcast_hash(primary, || Disc::window(&last.path, last))
}

fn dc_header(disc: &mut Disc) -> Result<Option<[u8; 256]>, String> {
    let mut head = [0; 256];
    let len = disc.read(disc.first_sector(), &mut head)?;
    Ok((len == head.len() && head.starts_with(b"SEGA SEGAKATANA ")).then_some(head))
}

fn dreamcast_hash(mut disc: Disc, last: impl FnOnce() -> Result<Disc, String>) -> Result<String, String> {
    let head = dc_header(&mut disc)?.ok_or("Not a Dreamcast disc")?;
    let name = head[96..112].split(|b| space(b) || *b == 0).next().unwrap_or(&[]);
    if name.is_empty() {
        return Err("Missing Dreamcast boot name".into());
    }
    let (sector, size) = find(&mut disc, name)?.filter(|(_, size)| *size > 0)
        .ok_or("Missing Dreamcast executable")?;
    let mut digest = md5::Context::new();
    digest.consume(head);
    if disc.read(sector, &mut [0])? == 0 {
        disc = last()?;
    }
    digest_file(&mut disc, sector, size.min(MAX_FILE), &mut digest)?;
    Ok(format!("{:x}", digest.compute()))
}

/// rcheevos hashes no more than this of a file (`MAX_BUFFER_SIZE`).
const MAX_FILE: u32 = 64 * 1024 * 1024;
/// A root directory of 2 MiB: a real one has a sector or two.
const MAX_DIRECTORY: u32 = 1024;

/// `rc_hash_psp`: the MD5 of the game's description, then of its executable.
pub(crate) fn psp(path: &Path) -> Result<String, String> {
    let mut disc = Disc::open(path)?;
    let mut md5 = md5::Context::new();
    for name in [b"PSP_GAME\\PARAM.SFO".as_slice(), b"PSP_GAME\\SYSDIR\\EBOOT.BIN"] {
        let (sector, size) = find(&mut disc, name)?.filter(|(_, size)| *size > 0)
            .ok_or("Not a PSP game disc")?;
        digest_file(&mut disc, sector, size.min(MAX_FILE), &mut md5)?;
    }
    Ok(format!("{:x}", md5.compute()))
}

pub(crate) fn psp_sfo(path: &Path) -> Result<Vec<u8>, String> {
    let mut disc = Disc::open(path)?;
    let (mut sector, size) = find(&mut disc, b"PSP_GAME\\PARAM.SFO")?.ok_or("Not a PSP game disc")?;
    let mut out = vec![0; size.min(64 * 1024) as usize];
    for part in out.chunks_mut(SECTOR) {
        if disc.read(sector, part)? < part.len() {
            return Err("Truncated disc".into());
        }
        sector = sector.checked_add(1).ok_or("Damaged disc")?;
    }
    Ok(out)
}

/// The MD5 of the boot executable's name, then of its content.
pub(crate) fn playstation(path: &Path) -> Result<String, String> {
    let mut disc = Disc::open(path)?;
    let found = match boot_name(&mut disc)? {
        Some(name) => find(&mut disc, &name)?.map(|at| (name, at)),
        None => None,
    };
    let (name, (sector, listed)) = match found {
        Some(found) => found,
        None => {
            let at = find(&mut disc, b"PSX.EXE")?.ok_or("Not a PlayStation disc")?;
            (b"PSX.EXE".to_vec(), at)
        }
    };
    let mut head = [0u8; 32];
    if disc.read(sector, &mut head)? < head.len() {
        return Err("Truncated disc".into());
    }
    // The executable's own header gives its size, without the 2048 bytes of that header.
    let size = match head.starts_with(b"PS-X EX") {
        true => u32::from_le_bytes([head[28], head[29], head[30], head[31]]).wrapping_add(2048),
        false => listed,
    };
    let mut md5 = md5::Context::new();
    md5.consume(&name);
    digest_file(&mut disc, sector, size.min(MAX_FILE), &mut md5)?;
    Ok(format!("{:x}", md5.compute()))
}

/// `rc_hash_cd_file`, but a file the image ends in is an error, not the hash of what is left.
fn digest_file(
    disc: &mut Disc,
    first: u32,
    size: u32,
    md5: &mut md5::Context,
) -> Result<(), String> {
    let mut sector = first;
    let mut left = size as usize;
    let mut buffer = [0u8; SECTOR];
    while left > 0 {
        let want = left.min(SECTOR);
        if disc.read(sector, &mut buffer[..want])? < want {
            return Err("Truncated disc".into());
        }
        md5.consume(&buffer[..want]);
        left -= want;
        sector = sector.checked_add(1).ok_or("Damaged disc")?;
    }
    Ok(())
}

/// C's `isspace`.
fn space(b: &u8) -> bool {
    matches!(b, b' ' | 9..=13)
}

fn skip_spaces(text: &[u8]) -> &[u8] {
    &text[text.iter().take_while(|b| space(b)).count()..]
}

/// `rc_hash_find_playstation_executable`: the file the BOOT line of SYSTEM.CNF names.
fn boot_name(disc: &mut Disc) -> Result<Option<Vec<u8>>, String> {
    let Some((sector, _)) = find(disc, b"SYSTEM.CNF")? else {
        return Ok(None);
    };
    let mut buffer = [0u8; SECTOR - 1];
    let n = disc.read(sector, &mut buffer)?;
    let text = buffer[..n].split(|b| *b == 0).next().unwrap_or(&[]);
    for line in text.split_inclusive(|b| *b == b'\n') {
        // BOOT2 is a PlayStation 2's.
        let Some(value) = line
            .strip_prefix(b"BOOT")
            .and_then(|rest| skip_spaces(rest).strip_prefix(b"="))
        else {
            continue;
        };
        let value = skip_spaces(value);
        let value = value.strip_prefix(b"cdrom:").unwrap_or(value);
        let value = &value[value.iter().take_while(|b| **b == b'\\').count()..];
        let end = value.iter().position(|b| space(b) || *b == b';');
        let name = &value[..end.unwrap_or(value.len()).min(63)];
        return Ok((!name.is_empty()).then(|| name.to_vec()));
    }
    Ok(None)
}

/// `rc_cd_find_file_sector`: the first sector and the size of a file, folders split by `\`.
fn find(disc: &mut Disc, path: &[u8]) -> Result<Option<(u32, u32)>, String> {
    let mut buffer = [0u8; SECTOR];
    let mut parts = path
        .split(|b| *b == b'\\')
        .filter(|part| !part.is_empty())
        .peekable();
    // The primary volume descriptor, and in it the root directory's record.
    if disc.read(disc.first_sector().saturating_add(16), &mut buffer[..256])? < 256 {
        return Ok(None);
    }
    let block = u32::from(u16::from_le_bytes([buffer[128], buffer[129]]));
    let (mut sector, length) = record(&buffer[156..]);
    let mut sectors = length
        .checked_div(block)
        .unwrap_or(1)
        .clamp(1, MAX_DIRECTORY);
    while let Some(name) = parts.next() {
        let mut found = None;
        for at in sector..sector.saturating_add(sectors) {
            buffer.fill(0);
            if disc.read(at, &mut buffer)? == 0 {
                break;
            }
            found = listed(&buffer, name);
            if found.is_some() {
                break;
            }
        }
        let Some(found) = found.filter(|(sector, _)| *sector != 0) else {
            return Ok(None);
        };
        if parts.peek().is_none() {
            return Ok(Some(found));
        }
        // rcheevos looks at the first sector only of a folder that is not the root.
        (sector, sectors) = (found.0, 1);
    }
    Ok(None)
}

/// The sector and size in a directory record. Its caller has at least 14 bytes.
fn record(at: &[u8]) -> (u32, u32) {
    let sector = u32::from_le_bytes([at[2], at[3], at[4], 0]);
    (sector, u32::from_le_bytes([at[10], at[11], at[12], at[13]]))
}

/// `name` in one sector of a directory. A record cut by the end of the sector is not one.
fn listed(sector: &[u8; SECTOR], name: &[u8]) -> Option<(u32, u32)> {
    let mut at = 0;
    while at < SECTOR && sector[at] != 0 {
        let here = &sector[at..];
        let same = here
            .get(33..33 + name.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(name));
        let whole = here.get(32).is_some_and(|n| usize::from(*n) == name.len())
            || here.get(33 + name.len()) == Some(&b';');
        if same && whole {
            return Some(record(here));
        }
        at += usize::from(sector[at]);
    }
    None
}
