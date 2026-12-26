//! The games the page renamed or purged, for the application to follow in the lists it holds.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use slot_store::{Platform, SlotState};

type Followed = (Platform, String, Option<String>, Stays);

/// Whether the card's Recents, Favorites and Finished still name the game as before: yes until
/// they were written.
#[derive(Clone)]
pub(super) struct Stays(Arc<Mutex<[bool; 3]>>);

impl Stays {
    pub(super) fn set(&self, stays: [bool; 3]) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = stays;
    }

    fn get(&self) -> [bool; 3] {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// By card, in the order the page did them.
fn told() -> MutexGuard<'static, HashMap<PathBuf, Vec<Followed>>> {
    static TOLD: LazyLock<Mutex<HashMap<PathBuf, Vec<Followed>>>> = LazyLock::new(Mutex::default);
    TOLD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Before the card's own lists change: a line written in between is then found there.
pub(super) fn tell(root: &Path, platform: Platform, stem: &str, to: Option<&str>) -> Stays {
    let stays = Stays(Arc::new(Mutex::new([true; 3])));
    let one = (platform, stem.to_string(), to.map(str::to_string), stays.clone());
    told().entry(root.to_owned()).or_default().push(one);
    stays
}

/// Each game is followed once.
pub(crate) fn follow(root: &Path, state: &mut SlotState) {
    let games = told().remove(root).unwrap_or_default();
    for (platform, stem, to, stays) in games {
        state.follow_lists(platform, &stem, to.as_deref(), stays.get());
    }
}

/// What an earlier page left there.
pub(crate) fn forget(root: &Path) {
    told().remove(root);
}
