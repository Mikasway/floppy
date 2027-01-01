//! Background library preparation. A fingerprint avoids re-reading unchanged ROMs at boot.
use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use slot_store::Platform;

use crate::md5;
use crate::storage;

#[derive(Serialize, Deserialize)]
struct Entry {
    size: u64,
    modified_ns: u128,
    hash: String,
    #[serde(default)]
    checked_at: u64,
    #[serde(default)]
    badge_version: u8,
    /// Set for a game made away from the card: its path only names it, no file is there, and
    /// its hash is the one of its last start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    console: Option<u32>,
}

type Index = BTreeMap<PathBuf, Entry>;

/// Held from the read of the index to its write: both workers write it, and a made game lost
/// from it could not be hashed again before its next start.
fn writing() -> MutexGuard<'static, ()> {
    static INDEX: Mutex<()> = Mutex::new(());
    INDEX.lock().unwrap_or_else(|e| e.into_inner())
}

/// The RetroAchievements console a Floppy platform's ROM is identified as. Every Game Boy ROM
/// is taken as a Game Boy Color one: its memory is the Color's at the same addresses, and a
/// Color ROM accepts both consoles' sets.
pub fn console_for(platform: Platform) -> Option<u32> {
    match platform {
        Platform::Gba => Some(5),
        Platform::Gb | Platform::Gbc => Some(6),
        Platform::Nes => Some(7),
        Platform::Snes => Some(3),
        Platform::Md => Some(1),
        Platform::Sms => Some(11),
        Platform::Gg => Some(15),
        Platform::NeoGeo => Some(27),
        Platform::Ps1 => Some(12),
        #[cfg(feature = "nds")]
        Platform::Nds => Some(18),
        Platform::Dc => Some(40),
        Platform::Tic80 => Some(65),
        Platform::Psp => Some(41),
        _ => None,
    }
}

/// The size and date of a ROM. A disc sheet's count the image it names, too: a patch can change
/// the .bin alone.
fn fingerprint(path: &Path) -> Result<(u64, u128), String> {
    let mut whole = file_fingerprint(path)?;
    for file in crate::disc::behind(path) {
        let (size, modified) = file_fingerprint(&file)?;
        whole = (whole.0.wrapping_add(size), whole.1.wrapping_add(modified));
    }
    Ok(whole)
}

fn file_fingerprint(path: &Path) -> Result<(u64, u128), String> {
    let metadata = path.metadata().map_err(|_| "Cannot read ROM metadata")?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Ok((metadata.len(), modified))
}

/// The hash a cached fingerprint still vouches for, without reading the ROM.
pub(crate) fn cached_hash(dir: &Path, path: &Path) -> Option<String> {
    let index: Index = storage::read(&dir.join("library.json")).ok()?;
    if let Some(made) = index.get(path).filter(|e| e.console.is_some()) {
        return Some(made.hash.clone());
    }
    let (size, modified_ns) = fingerprint(path).ok()?;
    index
        .get(path)
        .filter(|e| e.size == size && e.modified_ns == modified_ns && modified_ns != 0)
        .map(|e| e.hash.clone())
}

/// Every ROM path in the index with its hash, for the shelf's per-game counts.
pub(crate) fn hashes(dir: &Path) -> BTreeMap<PathBuf, String> {
    let index: Index = storage::read(&dir.join("library.json")).unwrap_or_default();
    index
        .into_iter()
        .map(|(path, entry)| (path, entry.hash))
        .collect()
}

/// The hash of the game `key` names, from `file`, where it was just made. The one kept from its
/// last start is never taken for it: its patch or its original may have changed.
pub(crate) fn made_hash(
    dir: &Path,
    key: &Path,
    file: &Path,
    console: u32,
) -> Result<String, String> {
    let hash = content_hash(file, console)?;
    let _writing = writing();
    let index_path = dir.join("library.json");
    let mut index: Index = storage::read(&index_path).unwrap_or_default();
    let kept = index.get(key);
    if !kept.is_some_and(|e| e.hash == hash && e.console == Some(console)) {
        index.insert(
            key.into(),
            Entry {
                size: 0,
                modified_ns: 0,
                hash: hash.clone(),
                checked_at: 0,
                badge_version: 0,
                console: Some(console),
            },
        );
        let _ = storage::write(&index_path, &index);
    }
    Ok(hash)
}

pub(crate) fn hash(dir: &Path, path: &Path, console: u32) -> Result<String, String> {
    if let Some(hash) = cached_hash(dir, path) {
        return Ok(hash);
    }
    let (size, modified_ns) = fingerprint(path)?;
    let hash = content_hash(path, console)?;
    let _writing = writing();
    let index_path = dir.join("library.json");
    let mut index: Index = storage::read(&index_path).unwrap_or_default();
    // Fingerprinting is a convenience cache; a failure here must not stop identification.
    index.insert(
        path.into(),
        Entry {
            size,
            modified_ns,
            hash: hash.clone(),
            checked_at: 0,
            badge_version: 0,
            console: None,
        },
    );
    let _ = storage::write(&index_path, &index);
    Ok(hash)
}

/// The library's ROMs still to prepare, with their console, from Floppy's own scan of every
/// platform with achievements, and the made games already played.
pub(crate) fn pending(root: &Path, dir: &Path, now: u64) -> VecDeque<(PathBuf, u32)> {
    let index: Index = storage::read(&dir.join("library.json")).unwrap_or_default();
    // Refresh definitions and server unlocks weekly, and reconsider unknown ROMs.
    let due = |entry: &Entry| {
        entry.checked_at == 0
            || entry.badge_version < 2
            || now.saturating_sub(entry.checked_at) >= 7 * 86400
            || !dir.join(format!("{}.json", entry.hash)).exists()
    };
    let mut roms: Vec<(PathBuf, u32)> = slot_store::scan(root)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|cart| Some((cart.rom, console_for(cart.platform)?)))
        // RetroAchievements has no hash for a PlayStation .pbp: it would fail on every scan.
        .filter(|(path, console)| *console != 12 || !crate::disc::has_ext(path, "pbp"))
        .filter(|(path, _)| {
            let Some(entry) = index.get(path) else {
                return true;
            };
            fingerprint(path).ok() != Some((entry.size, entry.modified_ns)) || due(entry)
        })
        .collect();
    let made = index.iter().filter(|(_, entry)| due(entry));
    roms.extend(made.filter_map(|(key, entry)| Some((key.clone(), entry.console?))));
    roms.sort();
    roms.dedup();
    roms.into()
}

pub(crate) fn checked(dir: &Path, path: &Path, now: u64) {
    let _writing = writing();
    let index_path = dir.join("library.json");
    let mut index: Index = storage::read(&index_path).unwrap_or_default();
    if let Some(entry) = index.get_mut(path) {
        entry.checked_at = now;
        entry.badge_version = 2;
    }
    let _ = storage::write(&index_path, &index);
}

const MAX_ROM: u64 = 64 * 1024 * 1024;

fn neo_hash(path: &Path, size: u64) -> Result<String, String> {
    use std::io::{Seek, SeekFrom};
    const HEADER: u64 = 4096;
    let mut file = std::fs::File::open(path).map_err(|_| "Cannot open ROM")?;
    let mut magic = [0u8; 4];
    if size <= HEADER || file.read_exact(&mut magic).is_err() || &magic != b"NEO\x01" {
        return Err("Not a valid .neo file".into());
    }
    file.seek(SeekFrom::Start(HEADER))
        .map_err(|_| "Cannot read ROM")?;
    digest(&mut file.take((size - HEADER).min(MAX_ROM)), 0)
}

/// MD5 of everything `rom` yields after its first `skip` bytes.
fn digest(rom: &mut dyn Read, skip: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; 64 * 1024];
    let mut md5 = md5::Context::new();
    let mut skip = skip;
    loop {
        let n = rom.read(&mut buffer).map_err(|_| "Cannot read ROM")?;
        if n == 0 {
            break;
        }
        let from = skip.min(n);
        skip -= from;
        md5.consume(&buffer[from..n]);
    }
    Ok(format!("{:x}", md5.compute()))
}

/// How many leading bytes RetroAchievements leaves out of a ROM's hash (rcheevos rc_hash): an
/// iNES or FDS header on an NES ROM, a copier's 512-byte header on a Super Nintendo one.
fn header_skip(name: &str, size: u64, head: &[u8]) -> usize {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "nes" | "fds" | "fc" | "unf" | "unif"
            if head.starts_with(b"NES\x1a") || head.starts_with(b"FDS\x1a") =>
        {
            16
        }
        "sfc" | "smc" | "swc" | "fig" if size % 0x2000 == 512 => 512,
        _ => 0,
    }
}

/// A ROM's RetroAchievements hash: its decompressed bytes for a cartridge kept in a .zip, the
/// set's name for an arcade (Neo Geo) .zip, which FinalBurn Neo plays as a romset, the boot
/// executable for a disc.
pub(crate) fn content_hash(path: &Path, console: u32) -> Result<String, String> {
    match console {
        12 => return crate::disc_hash::playstation(path),
        18 => return crate::ds_hash::hash(path),
        40 => return crate::disc_hash::dreamcast(path),
        // A .pbp is hashed whole, as far as rcheevos reads a file.
        41 if crate::disc::has_ext(path, "pbp") => {
            crate::disc::regular(path)?;
            let file = std::fs::File::open(path).map_err(|_| "Cannot open ROM")?;
            return digest(&mut file.take(MAX_ROM), 0);
        }
        41 => return crate::disc_hash::psp(path),
        _ => {}
    }
    let size = path
        .metadata()
        .map_err(|_| "Cannot read ROM metadata")?
        .len();
    let zip = slot_store::archive::is_zip(path);
    if console == 27 {
        if zip {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem.is_empty() {
                return Err("Unnamed arcade set".into());
            }
            return Ok(format!("{:x}", md5::compute(stem.as_bytes())));
        }
        // A Geolith .neo: its ROM data after the 4 KiB header (rc_hash_neogeo_cart).
        return neo_hash(path, size);
    }
    slot_store::archive::with_rom(path, |rom, len, name| {
        if len == 0 || len > MAX_ROM {
            return Err(std::io::Error::other("Unsupported ROM size"));
        }
        let mut head = [0u8; 16];
        let mut filled = 0;
        while filled < head.len() {
            match rom.read(&mut head[filled..])? {
                0 => break,
                n => filled += n,
            }
        }
        let skip = header_skip(name, len, &head[..filled]);
        let mut whole = std::io::Read::chain(&head[..filled], rom);
        digest(&mut whole, skip).map_err(std::io::Error::other)
    })
    .map_err(|e| {
        if zip {
            format!("Cannot read zipped ROM: {e}")
        } else {
            format!("Cannot read ROM: {e}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md5_hex(data: &[u8]) -> String {
        format!("{:x}", md5::compute(data))
    }

    fn zip_with(path: &Path, name: &str, data: &[u8]) {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn zipped_cartridges_hash_their_rom_and_arcade_sets_their_name() {
        let root = tempfile::tempdir().unwrap();
        let mut nes = b"NES\x1a".to_vec();
        nes.extend([0u8; 12]);
        nes.extend((0..40_000u32).map(|i| i as u8));
        let plain = root.path().join("Game.nes");
        std::fs::write(&plain, &nes).unwrap();
        let zipped = root.path().join("Game.zip");
        zip_with(&zipped, "Game (USA).nes", &nes);
        let want = md5_hex(&nes[16..]);
        assert_eq!(content_hash(&plain, 7).unwrap(), want);
        assert_eq!(
            content_hash(&zipped, 7).unwrap(),
            want,
            "the archive is never hashed"
        );

        let mut snes = vec![0xffu8; 512];
        snes.extend(vec![0x42u8; 0x8000]);
        let copier = root.path().join("Copier.zip");
        zip_with(&copier, "copier.smc", &snes);
        assert_eq!(content_hash(&copier, 3).unwrap(), md5_hex(&snes[512..]));

        let gba = vec![0x24u8; 70_000];
        let packed = root.path().join("Adventure.zip");
        zip_with(&packed, "Adventure.gba", &gba);
        assert_eq!(content_hash(&packed, 5).unwrap(), md5_hex(&gba));

        let set = root.path().join("mslug.zip");
        zip_with(&set, "201-p1.p1", b"program");
        assert_eq!(content_hash(&set, 27).unwrap(), md5_hex(b"mslug"));
    }

    /// An index from before made games is read whole, and stays so once one is in it.
    #[test]
    fn an_index_from_before_made_games_loses_nothing() {
        let d = tempfile::tempdir().unwrap();
        let rom = d.path().join("Games/GBA/Game.gba");
        std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
        std::fs::write(&rom, b"a game").unwrap();
        let (size, date) = fingerprint(&rom).unwrap();
        let entry = |path: &Path, checked: u64| {
            let path = serde_json::to_string(path).unwrap();
            format!(
                r#"{path}:{{"size":{size},"modified_ns":{date},"hash":"0a","checked_at":{checked},"badge_version":2}}"#
            )
        };
        let gone = d.path().join("Games/GBA/Gone.gba");
        let old = format!("{{{},{}}}", entry(&rom, 1000), entry(&gone, 5));
        std::fs::write(d.path().join("library.json"), &old).unwrap();
        std::fs::write(d.path().join("0a.json"), b"").unwrap();
        assert_eq!(cached_hash(d.path(), &rom).as_deref(), Some("0a"));
        assert!(pending(d.path(), d.path(), 1001).is_empty());

        let made = d.path().join("made.gba");
        std::fs::write(&made, b"a game, translated").unwrap();
        let key = rom.with_file_name("Game [FR]");
        let hash = made_hash(d.path(), &key, &made, 5).unwrap();
        assert_eq!(hash, md5_hex(b"a game, translated"));
        // The ROMs' entries are written back as they were.
        let kept = std::fs::read_to_string(d.path().join("library.json")).unwrap();
        for one in [entry(&rom, 1000), entry(&gone, 5)] {
            assert!(kept.contains(&one), "{kept}");
        }
        assert_eq!(cached_hash(d.path(), &key), Some(hash.clone()));
        assert_eq!(pending(d.path(), d.path(), 1001), [(key.clone(), 5)]);
        // Prepared, it waits a week; its file away from the card is not looked for.
        std::fs::remove_file(&made).unwrap();
        std::fs::write(d.path().join(format!("{hash}.json")), b"").unwrap();
        checked(d.path(), &key, 1001);
        assert!(pending(d.path(), d.path(), 1002).is_empty());
        let week = 1001 + 7 * 86400;
        assert!(pending(d.path(), d.path(), week).contains(&(key.clone(), 5)));
        assert_eq!(super::hash(d.path(), &key, 5), Ok(hash));
        assert!(
            made_hash(d.path(), &key, &made, 5).is_err(),
            "the last one was taken for it"
        );
    }

    #[test]
    fn every_achievement_platform_has_a_console() {
        assert_eq!(console_for(Platform::Gba), Some(5));
        assert_eq!(console_for(Platform::Gb), Some(6));
        assert_eq!(console_for(Platform::Snes), Some(3));
        assert_eq!(console_for(Platform::NeoGeo), Some(27));
        assert_eq!(console_for(Platform::Ps1), Some(12));
        assert_eq!(console_for(Platform::Psp), Some(41));
        // A game of a console refused there would panic as it starts.
        for console in Platform::ALL.into_iter().filter_map(console_for) {
            assert!(crate::supported_console(console), "{console}");
        }
        #[cfg(feature = "nds")]
        assert_eq!(console_for(Platform::Nds), Some(18));
        assert_eq!(console_for(Platform::Dc), Some(40));
        assert_eq!(console_for(Platform::Tic80), Some(65));
        assert_eq!(console_for(Platform::Gbav), None);
    }
}
