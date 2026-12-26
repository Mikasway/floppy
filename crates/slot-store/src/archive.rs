//! Cartridge ROMs kept in a .zip. The archive stays on the card as it is: its headers, its CRC
//! and its title are read through the ROM inside, and a game is unpacked to a temporary file
//! only to be played. An archive without a cartridge ROM inside (a Neo Geo romset) is read as
//! the file it is.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::platform::Platform;

pub fn is_zip(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

/// An entry of the folder macOS adds to its zips, or a hidden file.
pub fn is_left_behind(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    name.starts_with("__MACOSX/") || file.starts_with('.')
}

/// A ROM a cartridge platform takes, outside what [`is_left_behind`].
fn is_rom_entry(name: &str) -> bool {
    if is_left_behind(name) {
        return false;
    }
    let file = name.rsplit('/').next().unwrap_or(name);
    Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            Platform::ALL.iter().any(|p| {
                p.takes_zip() && p.extensions().iter().any(|k| ext.eq_ignore_ascii_case(k))
            })
        })
}

fn to_io(e: zip::result::ZipError) -> io::Error {
    match e {
        zip::result::ZipError::Io(e) => e,
        e => io::Error::new(io::ErrorKind::InvalidData, e.to_string()),
    }
}

fn rom_index(archive: &mut zip::ZipArchive<File>) -> Option<usize> {
    (0..archive.len()).find(|&i| {
        archive
            .by_index_raw(i)
            .is_ok_and(|e| e.is_file() && is_rom_entry(e.name()))
    })
}

/// Runs `f` over the ROM: the file itself, or the cartridge ROM inside a .zip, with that ROM's
/// size and file name.
pub fn with_rom<T>(
    path: &Path,
    f: impl FnOnce(&mut dyn Read, u64, &str) -> io::Result<T>,
) -> io::Result<T> {
    let mut file = File::open(path)?;
    if !is_zip(path) {
        let len = file.metadata()?.len();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        return f(&mut file, len, name);
    }
    let mut archive = zip::ZipArchive::new(file).map_err(to_io)?;
    let Some(i) = rom_index(&mut archive) else {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        return f(&mut file, len, name);
    };
    let mut entry = archive.by_index(i).map_err(to_io)?;
    let len = entry.size();
    let name = entry
        .name()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    f(&mut entry, len, &name)
}

/// Fills `buf` from `off` bytes into the ROM.
pub fn read_rom_at(path: &Path, off: u64, buf: &mut [u8]) -> io::Result<()> {
    with_rom(path, |rom, _, _| {
        let skipped = io::copy(&mut rom.take(off), &mut io::sink())?;
        if skipped < off {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        rom.read_exact(buf)
    })
}

/// The ROM's own size, unpacked.
pub fn rom_len(path: &Path) -> io::Result<u64> {
    with_rom(path, |_, len, _| Ok(len))
}

/// The ROM to hand a core: the file itself, or the cartridge ROM unpacked into `dir` as
/// `<stem>.<its extension>`, the only file left there, so one game at a time takes the space.
pub fn playable_rom(path: &Path, stem: &str, dir: &Path) -> io::Result<PathBuf> {
    if !is_zip(path) {
        return Ok(path.to_path_buf());
    }
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(to_io)?;
    let Some(i) = rom_index(&mut archive) else {
        // A romset: the core opens the archive itself.
        return Ok(path.to_path_buf());
    };
    let mut entry = archive.by_index(i).map_err(to_io)?;
    let ext = Path::new(entry.name())
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("rom")
        .to_owned();
    write_playable(&mut entry, stem, &ext, dir)
}

/// `rom` written into `dir` as `<stem>.<ext>`, the only file left there.
pub fn write_playable(
    rom: &mut dyn Read,
    stem: &str,
    ext: &str,
    dir: &Path,
) -> io::Result<PathBuf> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let out = dir.join(format!("{stem}.{ext}"));
    let part = dir.join(format!("{stem}.{ext}.part"));
    let mut file = File::create(&part)?;
    io::copy(rom, &mut file)?;
    drop(file);
    std::fs::rename(&part, &out)?;
    Ok(out)
}
