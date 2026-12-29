//! Silent Start: a console turned on with it says nothing until the player asks for sound, with
//! a volume key or the mute. The volume and the mute on the card are not touched meanwhile.

use std::path::Path;

/// Left in /run, emptied when the console goes off, once this start needs no more silence: slot
/// starts again after a PC game or a new language, and must not go quiet each time.
const HEARD: &str = "slot-heard";

pub fn begins_quiet(run: &Path, asked: bool) -> bool {
    asked && !run.join(HEARD).exists()
}

/// Without the mark slot is only quiet again at its next start. An existing one is left alone.
pub fn heard(run: &Path) {
    let _ = std::fs::File::create_new(run.join(HEARD));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_start_is_quiet_and_only_when_asked() {
        let run = tempfile::tempdir().unwrap();
        assert!(!begins_quiet(run.path(), false));
        assert!(begins_quiet(run.path(), true));
        assert!(begins_quiet(run.path(), true), "a start that nobody unmuted is still quiet");
        heard(run.path());
        heard(run.path());
        assert!(!begins_quiet(run.path(), true));
    }
}
