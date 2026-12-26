//! Which build of a core this console opens: the print of its file. A state is only good for the
//! very build that made it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use slot_store::Core;

use crate::save_shelter::{print_of, Print};

/// The prints of the cores' files, each read again only once it changed.
#[derive(Default)]
pub struct Cores(HashMap<PathBuf, (u64, SystemTime, Print)>);

impl Cores {
    /// `None` when there is no such core here, or it does not read.
    pub fn of(&mut self, root: &Path, core: Core) -> Option<Print> {
        let path = crate::core::file(root, core)?;
        let meta = std::fs::metadata(&path).ok()?;
        let (len, at) = (meta.len(), meta.modified().ok()?);
        if let Some((_, _, print)) = self.0.get(&path).filter(|c| (c.0, c.1) == (len, at)) {
            return Some(*print);
        }
        let print = print_of(std::fs::File::open(&path).ok()?).ok()?;
        self.0.insert(path, (len, at, print));
        Some(print)
    }
}
