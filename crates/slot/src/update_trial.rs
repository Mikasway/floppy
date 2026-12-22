//! The trial a new version passes after an update. `launch_frontend.sh` keeps the version before
//! it in `System.prev` and counts, in `System.prev/trial`, the starts that never say they run;
//! after three it puts the old version back and notes the bad one in `Config/update-rejected`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const COPY: &str = "System.prev";
const TRIAL: &str = "System.prev/trial";
const REJECTED: &str = "Config/update-rejected";

/// How long the picture must keep coming. The first one proves little: a game may still be loading
/// behind it. Longer than a stall the watchdog reports, shorter than the wait before slot looks for
/// an update by itself (20 s), so a new version is always judged before the next one is staged.
const PROOF: Duration = Duration::from_secs(10);

/// A gap this long between two frames starts the wait again.
const STALL: Duration = Duration::from_secs(4);

#[derive(Debug)]
pub struct Trial {
    file: PathBuf,
    since: Option<Instant>,
    last: Option<Instant>,
}

impl Trial {
    /// `None` when this version is not on trial, or when the old one is halfway back.
    pub fn open(root: &Path) -> Option<Trial> {
        let file = root.join(TRIAL);
        match std::fs::read(&file) {
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Err(e) => eprintln!("slot: update trial: {e}"),
            Ok(state) if state.trim_ascii() == b"back" => return None,
            Ok(_) => {}
        }
        Some(Trial {
            file,
            since: None,
            last: None,
        })
    }

    /// A frame reached the panel. True once they have kept coming for long enough.
    pub fn frame(&mut self, now: Instant) -> bool {
        let stalled = self.last.is_some_and(|last| now - last >= STALL);
        self.last = Some(now);
        if stalled {
            self.since = None;
        }
        now - *self.since.get_or_insert(now) >= PROOF
    }

    /// Keeps this version.
    pub fn confirm(self) {
        if let Err(e) = std::fs::remove_file(&self.file) {
            eprintln!("slot: update trial: could not confirm this version: {e}");
            return;
        }
        if let Some(Err(e)) = self.file.parent().map(slot_store::sync_fs) {
            eprintln!("slot: update trial: {e}");
        }
        eprintln!("slot: update trial: this version runs, kept");
    }
}

/// The version that was put aside for not starting: it is not offered again.
pub fn rejected(root: &Path) -> Option<String> {
    let text = match std::fs::read_to_string(root.join(REJECTED)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            eprintln!("slot: update-rejected: {e}");
            return None;
        }
    };
    let version = text.trim();
    if !crate::update::plain(version) {
        eprintln!("slot: update-rejected: not a version: {version:?}");
        return None;
    }
    Some(version.to_string())
}

/// Makes room for the next version. A copy still on trial stays.
pub fn drop_copy(root: &Path) {
    match root.join(TRIAL).try_exists() {
        Ok(false) => {}
        Ok(true) => return,
        Err(e) => return eprintln!("slot: update: {TRIAL}: {e}"),
    }
    match std::fs::remove_dir_all(root.join(COPY)) {
        Err(e) if e.kind() != ErrorKind::NotFound => eprintln!("slot: update: {COPY}: {e}"),
        _ => {}
    }
}
