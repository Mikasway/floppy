use std::io::Read;
use std::path::Path;

use slot_store::{atomic_write, Core, Platform, StateRing};

use crate::save_backup;

pub trait Snapshot {
    fn state(&self) -> Option<Vec<u8>>;
    fn save_ram(&self) -> Option<Vec<u8>>;
    fn thumb(&self) -> Option<Vec<u8>>;
    fn load(&self, state: Vec<u8>);

    fn reset(&self) {}

    fn resume_trusted(&self) -> bool {
        true
    }

    fn save_ram_trusted(&self) -> bool {
        true
    }
}

/// Both files, the save first: a resume state the card has no room for never costs the save.
pub fn flush(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    state: Option<&[u8]>,
    sav: Option<&[u8]>,
) -> std::io::Result<()> {
    let saved = sav.map_or(Ok(SavWrite::Same), |s| write_sav(root, platform, stem, s));
    let resumed = state.map_or(Ok(()), |s| write_resume(root, platform, core, stem, s));
    saved.and(resumed)
}

pub fn write_resume(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    state: &[u8],
) -> std::io::Result<()> {
    let ring = StateRing::new(root, platform, core, stem);
    if matches!(ring.read_resume(), Ok(Some(old)) if old == state) {
        return Ok(());
    }
    ring.write_resume(state)
}

/// Takes the resume state away from the next launch, kept as `resume-before.state` (the last
/// one only). False when there was none.
pub fn set_resume_aside(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
) -> std::io::Result<bool> {
    let dir = root
        .join("States")
        .join(platform.dir_name())
        .join(core.as_str())
        .join(stem);
    match std::fs::rename(dir.join("resume.state"), dir.join("resume-before.state")) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// What became of the save on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavWrite {
    Same,
    /// The game's first.
    New,
    /// It was another one before.
    Replaced,
}

/// Writes a game's save. An empty one is never written, and one that would lose the save on the
/// card (blank, cut short, or the old one unreadable) puts it in `Backups/saves` first.
pub fn write_sav(
    root: &Path,
    platform: Platform,
    stem: &str,
    sav: &[u8],
) -> std::io::Result<SavWrite> {
    if sav.is_empty() {
        return Ok(SavWrite::Same);
    }
    let old = read_sav(root, platform, stem);
    if matches!(&old, Ok(Some(old)) if old == sav) {
        return Ok(SavWrite::Same);
    }
    if old
        .as_ref()
        .map_or(true, |o| o.as_ref().is_some_and(|o| save_backup::loses(o, sav)))
    {
        save_backup::keep(root, save_backup::BACKUPS, &sav_name(platform, stem))?;
    }
    let path = root.join(sav_name(platform, stem));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_write(&path, sav)?;
    Ok(match old {
        Ok(None) => SavWrite::New,
        _ => SavWrite::Replaced,
    })
}

pub fn read_sav(root: &Path, platform: Platform, stem: &str) -> std::io::Result<Option<Vec<u8>>> {
    let srm = crate::root::saves_dir(root)
        .join(platform.dir_name())
        .join(format!("{stem}.srm"));
    for path in [root.join(sav_name(platform, stem)), srm] {
        match std::fs::read(&path) {
            Ok(bytes) if bytes.starts_with(RZIP_MAGIC) => return unrzip(&bytes).map(Some),
            // An empty file holds no save: the RetroArch one beside it may.
            Ok(bytes) if bytes.is_empty() => {}
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

const RZIP_MAGIC: &[u8] = b"#RZIPv\x01#";

fn unrzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "bad rzip save");
    let total = bytes.get(12..20).ok_or_else(bad)?;
    let total = u64::from_le_bytes(total.try_into().map_err(|_| bad())?);
    let mut rest = &bytes[20..];
    let mut out = Vec::new();
    while let Some((len, body)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        let chunk = body.get(..len).ok_or_else(bad)?;
        flate2::read::ZlibDecoder::new(chunk).read_to_end(&mut out)?;
        rest = &body[len..];
    }
    if out.len() as u64 == total {
        Ok(out)
    } else {
        Err(bad())
    }
}

pub fn read_resume(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
) -> std::io::Result<Option<Vec<u8>>> {
    StateRing::new(root, platform, core, stem).read_resume()
}

/// A game's save, from the root of the card.
pub fn sav_name(platform: Platform, stem: &str) -> String {
    format!("Saves/{}/{stem}.sav", platform.dir_name())
}
