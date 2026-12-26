//! How long a game run outside slot was played: a PSP game in PPSSPP, or a PC game. slot stops
//! before it and starts again after it, and leaves itself the time it started. In /run: a console
//! turned off during the game loses that time. A pause in the game counts, slot cannot see it.

use std::path::Path;
use std::time::Duration;

use slot_store::{Platform, Recent};

const NOTE: &str = "slot-outside-since";
/// More than any file name.
const NOTE_MAX: u64 = 1024;

/// A clock two runs of slot share, that setting the date does not move.
pub fn clock() -> Duration {
    #[cfg(unix)]
    {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `t` is a valid timespec for the call to fill.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    }
    #[cfg(not(unix))]
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
}

/// Without the note the time is only not counted.
pub fn leave(run: &Path, game: &Recent, now: Duration) {
    let note = format!("{}\n{}\n{}\n", now.as_secs(), game.platform.dir_name(), game.stem);
    if let Err(e) = crate::loading_mark::write_new(&run.join(NOTE), &note) {
        eprintln!("slot: could not leave the time the game started: {e}");
    }
}

/// The game slot comes back from and how long it was away, once.
pub fn take(run: &Path, now: Duration) -> Option<(Recent, Duration)> {
    let path = run.join(NOTE);
    let note = slot_ui::plain_file::read(&path, NOTE_MAX);
    std::fs::remove_file(&path).ok()?;
    let note = String::from_utf8(note.ok()?).ok()?;
    let mut lines = note.lines();
    let since = Duration::from_secs(lines.next()?.parse().ok()?);
    let dir = lines.next()?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == dir)?;
    let stem = lines.next()?.to_string();
    Some((Recent { platform, stem }, now.checked_sub(since)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Recent {
        Recent { platform: Platform::Psp, stem: "Été 2 (France)".into() }
    }

    #[test]
    fn the_time_away_is_given_once() {
        let run = tempfile::tempdir().unwrap();
        leave(run.path(), &game(), Duration::from_secs(1_000));
        leave(run.path(), &game(), Duration::from_secs(2_000));
        let back = take(run.path(), Duration::from_secs(5_600));
        assert_eq!(back, Some((game(), Duration::from_secs(3_600))));
        assert_eq!(take(run.path(), Duration::from_secs(5_600)), None);
    }

    #[test]
    fn a_note_that_cannot_be_right_is_removed_and_counts_nothing() {
        let run = tempfile::tempdir().unwrap();
        let later = "9000\nPSP\nGame\n".to_string();
        for note in [later, "x\nPSP\nGame\n".into(), "1\nXYZ\nGame\n".into(), "1\n".repeat(900)] {
            std::fs::write(run.path().join(NOTE), note).unwrap();
            assert_eq!(take(run.path(), Duration::from_secs(5_600)), None);
            assert!(!run.path().join(NOTE).exists());
        }
    }

    #[test]
    fn the_clock_goes_forward() {
        let first = clock();
        assert!(first > Duration::ZERO && clock() >= first);
    }
}
