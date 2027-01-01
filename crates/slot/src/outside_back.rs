//! The game another program played, for the slot started after it: it comes back out of the slot. In
//! /run: a console turned off during the game comes back on the shelf.

use std::path::Path;

use slot_store::{Platform, Recent};

const BACK: &str = "slot-back";
/// More than any file name.
const BACK_MAX: u64 = 1024;

/// Leaves the game's name for `take`. Without it the return is only not shown.
pub fn leave(run: &Path, game: &Recent) {
    let note = format!("{}\n{}", game.platform.dir_name(), game.stem);
    if let Err(e) = crate::loading_mark::write_new(&run.join(BACK), note) {
        eprintln!("slot: could not leave the game's name for the return: {e}");
    }
}

/// The game slot comes back from, once. A pipe or a huge file put there is not read, only removed.
/// None for a PSP game PPSSPP could not start: psp.sh marked it broken, and nothing was played.
pub fn take(run: &Path, root: Option<&Path>) -> Option<Recent> {
    let path = run.join(BACK);
    let note = slot_ui::plain_file::read(&path, BACK_MAX);
    std::fs::remove_file(&path).ok()?;
    let note = String::from_utf8(note.ok()?).ok()?;
    let (dir, stem) = note.split_once('\n')?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == dir)?;
    let broken = || root.is_some_and(|root| root.join("System/PPSSPP/broken").exists());
    if platform == Platform::Psp && broken() {
        return None;
    }
    Some(Recent { platform, stem: stem.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(stem: &str) -> Recent {
        Recent { platform: Platform::Port, stem: stem.into() }
    }

    #[test]
    fn the_name_left_is_taken_once() {
        let run = tempfile::tempdir().unwrap();
        leave(run.path(), &game("Doom"));
        leave(run.path(), &game("Blobby Volley 2"));
        assert_eq!(take(run.path(), None), Some(game("Blobby Volley 2")));
        assert_eq!(take(run.path(), None), None);
    }

    #[test]
    fn a_marker_out_of_all_measure_is_removed_unread() {
        let run = tempfile::tempdir().unwrap();
        for bytes in [vec![b'a'; BACK_MAX as usize + 1], vec![0xff, 0xfe]] {
            std::fs::write(run.path().join(BACK), bytes).unwrap();
            assert_eq!(take(run.path(), None), None);
            assert!(!run.path().join(BACK).exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_in_place_of_the_marker_holds_nothing_up() {
        use std::os::unix::ffi::OsStrExt;
        let run = tempfile::tempdir().unwrap();
        let path = run.path().join(BACK);
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        let (tx, rx) = std::sync::mpsc::channel();
        let dir = run.path().to_path_buf();
        std::thread::spawn(move || tx.send(take(&dir, None)));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(None));
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_marker_is_not_written_through() {
        let run = tempfile::tempdir().unwrap();
        let theirs = run.path().join("theirs");
        std::fs::write(&theirs, "kept").unwrap();
        std::os::unix::fs::symlink(&theirs, run.path().join(BACK)).unwrap();
        leave(run.path(), &game("Doom"));
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
        assert_eq!(take(run.path(), None), Some(game("Doom")));
    }
}
