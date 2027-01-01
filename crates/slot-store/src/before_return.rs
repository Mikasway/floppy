//! The copy made before an older version of slot is put back. An older one reads the card well
//! enough, but writes its files again without what it does not know: the settings added since,
//! and in the lists the games of the consoles added since.

use std::io;
use std::path::{Path, PathBuf};

use crate::atomic::{atomic_copy, sync_fs};
use crate::collections::COLLECTIONS_DIR;
use crate::protect::KEEP_EXT;
use crate::ring::{STATE_EXT, THUMB_EXT};

pub const RETURNS: &str = "Backups/return";

/// What slot writes again whole. The files that hold a password are not among them: no copy of
/// one is made.
const REWRITTEN: [&str; 10] = [
    "slot.state",
    "recents.txt",
    "favorites.txt",
    "finished.txt",
    "controls.txt",
    "shortcuts.txt",
    "carousel.txt",
    "visibility.txt",
    "selected_core.txt",
    "video_mode.txt",
];

/// Copies them to a new folder of `Backups/return`, which comes back, with the protected states
/// too when `states`: for a version that does not know their mark and pushes them out. A copy
/// that fails is taken away whole.
pub fn keep_before_return(root: &Path, states: bool) -> io::Result<PathBuf> {
    let home = root.join(RETURNS);
    let stamp = crate::stamp::stamp_now();
    let to = (1u32..)
        .map(|n| home.join(if n == 1 { stamp.clone() } else { format!("{stamp}-{n}") }))
        .find(|p| !p.exists())
        .unwrap_or_else(|| home.join(&stamp));
    let kept = copy_all(root, &to, states).and_then(|()| sync_fs(&to));
    if let Err(e) = kept {
        let _ = std::fs::remove_dir_all(&to);
        return Err(e);
    }
    Ok(to)
}

fn copy_all(root: &Path, to: &Path, states: bool) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    let config = Path::new(crate::config::CONFIG_DIR);
    for name in REWRITTEN {
        copy(root, to, &config.join(name))?;
    }
    for name in names(&root.join(COLLECTIONS_DIR))? {
        if name.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) {
            copy(root, to, &Path::new(COLLECTIONS_DIR).join(name))?;
        }
    }
    if states {
        copy_protected(root, to, Path::new("States"), 3)?;
    }
    Ok(())
}

/// `States/<system>/<core>/<game>/`: `deeper` folders down to the states.
fn copy_protected(root: &Path, to: &Path, dir: &Path, deeper: u8) -> io::Result<()> {
    for name in names(&root.join(dir))? {
        let path = dir.join(&name);
        if deeper > 0 {
            if root.join(&path).is_dir() {
                copy_protected(root, to, &path, deeper - 1)?;
            }
        } else if name.extension().is_some_and(|e| e == KEEP_EXT) {
            for ext in [STATE_EXT, THUMB_EXT, KEEP_EXT] {
                copy(root, to, &path.with_extension(ext))?;
            }
        }
    }
    Ok(())
}

fn names(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match std::fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| Ok(PathBuf::from(e?.file_name()))).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// A file that is not on the card has nothing to lose.
fn copy(root: &Path, to: &Path, rel: &Path) -> io::Result<()> {
    let from = root.join(rel);
    if !from.try_exists()? {
        return Ok(());
    }
    let to = to.join(rel);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_copy(&from, &to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn what_an_older_version_writes_again_is_copied_and_no_password_is() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        put(root, "Config/slot.state", b"cart=\nnew_key=1\n");
        put(root, "Config/favorites.txt", b"dc/Crazy Taxi\n");
        put(root, "Config/wifi.conf", b"psk=secret\n");
        put(root, "Collections/Races.txt", b"dc/Crazy Taxi\n");
        put(root, "Collections/Races.png", b"cover");
        let first = keep_before_return(root, false).unwrap();
        let at = |rel: &str| std::fs::read(first.join(rel)).ok();
        assert_eq!(at("Config/slot.state").unwrap(), b"cart=\nnew_key=1\n");
        assert_eq!(at("Config/favorites.txt").unwrap(), b"dc/Crazy Taxi\n");
        assert_eq!(at("Collections/Races.txt").unwrap(), b"dc/Crazy Taxi\n");
        assert!(at("Config/wifi.conf").is_none() && at("Collections/Races.png").is_none());
        // The next copy, in the same second too, takes the place of none.
        assert_ne!(keep_before_return(root, false).unwrap(), first);
        assert!(first.join("Config/slot.state").is_file());
    }

    #[test]
    fn protected_states_are_copied_only_for_a_version_that_would_push_them_out() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let game = "States/GBA/mgba/Emerald";
        for (stamp, kept) in [("2026-12-01_10-00-00", true), ("2026-12-02_10-00-00", false)] {
            put(root, &format!("{game}/{stamp}.state"), stamp.as_bytes());
            put(root, &format!("{game}/{stamp}.png"), b"picture");
            if kept {
                put(root, &format!("{game}/{stamp}.keep"), b"");
            }
        }
        let without = keep_before_return(root, false).unwrap();
        assert!(!without.join("States").exists());
        let with = keep_before_return(root, true).unwrap().join(game);
        for ext in ["state", "png", "keep"] {
            assert!(with.join(format!("2026-12-01_10-00-00.{ext}")).is_file(), "{ext}");
        }
        assert!(!with.join("2026-12-02_10-00-00.state").exists());
    }

    #[test]
    fn a_copy_that_fails_says_so() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Config/slot.state", b"cart=\n");
        std::fs::write(d.path().join("Backups"), b"").unwrap();
        assert!(keep_before_return(d.path(), true).is_err());
        assert!(d.path().join("Config/slot.state").is_file());
    }
}
