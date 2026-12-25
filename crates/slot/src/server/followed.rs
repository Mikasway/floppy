//! The games the page renamed or purged, for the application to follow in the marks it holds.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use slot_store::{Platform, SlotState};

type Followed = (Platform, String, Option<String>);

/// By card, in the order the page did them.
fn told() -> MutexGuard<'static, HashMap<PathBuf, Vec<Followed>>> {
    static TOLD: LazyLock<Mutex<HashMap<PathBuf, Vec<Followed>>>> = LazyLock::new(Mutex::default);
    TOLD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Before the card's own lists change: a mark written in between is then found there.
pub(super) fn tell(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    let one = (platform, stem.to_string(), to.map(str::to_string));
    told().entry(root.to_owned()).or_default().push(one);
}

/// Each game is followed once.
pub(crate) fn follow(root: &Path, state: &mut SlotState) {
    let games = told().remove(root).unwrap_or_default();
    for (platform, stem, to) in games {
        state.follow_marks(platform, &stem, to.as_deref());
    }
}

/// What an earlier page left there.
pub(crate) fn forget(root: &Path) {
    told().remove(root);
}
