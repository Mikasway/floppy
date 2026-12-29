//! The collections the page renamed or deleted, for the application to follow in what it keeps
//! under their names: the child's shelf, the hidden ones, the shelf in front.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// A name, and the one it goes by now, if any.
type Named = (String, Option<String>);

/// By card, in the order the page did them.
static TOLD: LazyLock<Mutex<HashMap<PathBuf, Vec<Named>>>> = LazyLock::new(Mutex::default);

/// Once the card has the change.
pub(super) fn tell(root: &Path, name: &str, to: Option<&str>) {
    let mut told = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    told.entry(root.to_owned()).or_default().push((name.into(), to.map(str::to_string)));
}

/// Each is given once.
pub(crate) fn take(root: &Path) -> Vec<Named> {
    TOLD.lock().unwrap_or_else(|e| e.into_inner()).remove(root).unwrap_or_default()
}
