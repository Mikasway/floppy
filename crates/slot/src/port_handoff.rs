//! What slot leaves for `System/external/port.sh` when a PC game takes the screen.

use std::io::Write;
use std::path::Path;

/// The top of the sound chip's "digital volume": as recorded, where slot keeps it.
const MIXER_TOP: f32 = 63.0;
/// One step of it, in dB, as the driver says (`amixer contents`: a step of -1.16 dB).
const MIXER_STEP_DB: f32 = 1.16;

/// The mixer's step as loud as slot's own `volume`. slot turns its games down in software, which
/// a game run outside it never goes through: it would play at full volume whatever Floppy says.
pub fn mixer_step(volume: u8) -> u8 {
    let gain = crate::audio::volume::gain(volume);
    if gain <= 0.0 {
        return 0;
    }
    (MIXER_TOP + 20.0 * gain.log10() / MIXER_STEP_DB).round().clamp(1.0, MIXER_TOP) as u8
}

/// The note `launch_frontend.sh` reads: the script, the game, and what it is given as its third
/// line, here the mixer's step.
pub fn note(game: &Path, volume: u8) -> String {
    format!("port\n{}\n{}\n", game.display(), mixer_step(volume))
}

/// Where slot tells the slot started after the game which one it was. In /run: a console turned off
/// during the game comes back on the shelf.
const BACK: &str = "slot-port-back";
/// More than any file name.
const BACK_MAX: u64 = 1024;

/// Leaves the game's name for `take_back`. Without it the return is only not shown. Always in a
/// new file: written through a link a game left there, it would wipe what the link names.
pub fn leave_back(run: &Path, stem: &str) {
    let path = run.join(BACK);
    let _ = std::fs::remove_file(&path);
    let new = std::fs::File::create_new(&path);
    if let Err(e) = new.and_then(|mut f| f.write_all(stem.as_bytes())) {
        eprintln!("slot: port: could not leave the game's name for the return: {e}");
    }
}

/// The game slot comes back from, once. A pipe or a huge file put there is not read, only removed.
pub fn take_back(run: &Path) -> Option<String> {
    let path = run.join(BACK);
    let stem = slot_ui::plain_file::read(&path, BACK_MAX);
    std::fs::remove_file(&path).ok()?;
    String::from_utf8(stem.ok()?).ok()
}

/// Whether BaseOS runs its udevd (1.6.0 does, 1.5.5 does not). Without it gptokeyb's SDL takes
/// the console's buttons for a keyboard: the game would start and answer no button, not even
/// the ones that quit it. The sign is the lock it takes at every start, on a /run emptied at every
/// boot: it opens no `udev/control`, and psp.sh writes entries in `udev/data` too.
pub fn pad_is_told(run: &Path) -> bool {
    run.join("udev/baseos-udevd.lock").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mixer_follows_floppys_volume() {
        assert_eq!(mixer_step(0), 0, "muted");
        assert_eq!(mixer_step(100), 63);
        // 60 is -8.9 dB in slot, 50 is -12 dB.
        assert_eq!(mixer_step(60), 55);
        assert_eq!(mixer_step(50), 53);
        assert!((1..=100).all(|v| mixer_step(v) >= mixer_step(v - 1)));
        assert!((1..=100).all(|v| mixer_step(v) >= 1), "a volume above zero is heard");
    }

    #[test]
    fn the_name_left_is_taken_once() {
        let run = tempfile::tempdir().unwrap();
        leave_back(run.path(), "Doom");
        leave_back(run.path(), "Blobby Volley 2");
        assert_eq!(take_back(run.path()).as_deref(), Some("Blobby Volley 2"));
        assert_eq!(take_back(run.path()), None);
    }

    #[test]
    fn a_marker_out_of_all_measure_is_removed_unread() {
        let run = tempfile::tempdir().unwrap();
        for bytes in [vec![b'a'; BACK_MAX as usize + 1], vec![0xff, 0xfe]] {
            std::fs::write(run.path().join(BACK), bytes).unwrap();
            assert_eq!(take_back(run.path()), None);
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
        std::thread::spawn(move || tx.send(take_back(&dir)));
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
        leave_back(run.path(), "Doom");
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
        assert_eq!(take_back(run.path()).as_deref(), Some("Doom"));
    }
}
