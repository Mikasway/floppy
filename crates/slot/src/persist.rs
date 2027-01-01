use std::io::Read;
use std::path::Path;

use slot_store::{atomic_write, Core, Platform, StateRing};

use crate::core_file::CoreFile;
use crate::{rzip, save_backup};

pub trait Snapshot {
    fn state(&self) -> Option<Vec<u8>>;
    fn save_ram(&self) -> Option<Vec<u8>>;
    fn thumb(&self) -> Option<Vec<u8>>;

    /// The state, and the save at that same instant when the core can tell it.
    fn state_and_save(&self) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        self.state().map(|state| (state, None))
    }
    fn load(&self, state: Vec<u8>);

    fn reset(&self) {}

    /// The saves of the game that a state loaded since the last call replaced by its own.
    fn displaced(&self) -> Vec<Vec<u8>> {
        Vec::new()
    }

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
    // Its size first: anything may have been put there.
    let same_len = ring.resume_len() == Some(state.len() as u64);
    if same_len && matches!(ring.read_resume(), Ok(Some(old)) if old == state) {
        return Ok(());
    }
    ring.write_resume(state)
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
    write_over(root, &sav_name(platform, stem), old, sav, save_backup::loses)
}

/// [`write_sav`] for a file a core keeps by itself.
pub fn write_core_file(
    root: &Path,
    file: CoreFile,
    stem: &str,
    sav: &[u8],
) -> std::io::Result<SavWrite> {
    if sav.is_empty() {
        return Ok(SavWrite::Same);
    }
    let loses = |old: &[u8], new: &[u8]| file.loses(old, new);
    write_over(root, &file.name(stem), read_core_file(root, file, stem), sav, loses)
}

/// Puts `sav` in `name`, from the root of the card, where `old` is what reading it gave.
fn write_over(
    root: &Path,
    name: &str,
    old: std::io::Result<Option<Vec<u8>>>,
    sav: &[u8],
    loses: impl Fn(&[u8], &[u8]) -> bool,
) -> std::io::Result<SavWrite> {
    if matches!(&old, Ok(Some(old)) if old == sav) {
        return Ok(SavWrite::Same);
    }
    let mut moved = None;
    match &old {
        Ok(Some(old)) if loses(old, sav) => {
            save_backup::keep(root, save_backup::BACKUPS, name)?;
        }
        // Whatever the card still gives of it is kept, but it never stops the good one.
        Err(e) => {
            eprintln!("slot: {name}: unreadable, replaced: {e}");
            if save_backup::keep(root, save_backup::BACKUPS, name).is_err() {
                match save_backup::move_away(root, name) {
                    Ok(to) => moved = Some(to),
                    Err(e) => eprintln!("slot: {name}: no copy kept: {e}"),
                }
            }
        }
        Ok(_) => {}
    }
    let path = root.join(name);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if let Err(e) = atomic_write(&path, sav) {
        // No room for the new one either: the old one goes back, it may read again.
        if let Some(moved) = moved {
            let _ = std::fs::rename(moved, &path);
        }
        return Err(e);
    }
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
        match read_save_file(&path) {
            // An empty file holds no save: the RetroArch one beside it may.
            Ok(bytes) if bytes.is_empty() => {}
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

pub fn read_core_file(
    root: &Path,
    file: CoreFile,
    stem: &str,
) -> std::io::Result<Option<Vec<u8>>> {
    match read_save_file(&root.join(file.name(stem))) {
        Ok(bytes) => Ok(Some(bytes).filter(|bytes| !bytes.is_empty())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A whole save file, RetroArch's compressed ones unpacked. A file no save comes near in size is
/// not read: it would take the memory of the game.
pub(crate) fn read_save_file(path: &Path) -> std::io::Result<Vec<u8>> {
    use crate::sync::files::MAX_FILE;
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    if file.metadata()?.len() <= MAX_FILE {
        (&file).take(MAX_FILE + 1).read_to_end(&mut bytes)?;
    }
    if file.metadata()?.len() > MAX_FILE || bytes.len() as u64 > MAX_FILE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "save file too big",
        ));
    }
    match bytes.starts_with(rzip::MAGIC) {
        true => rzip::unpack(&bytes),
        false => Ok(bytes),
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
