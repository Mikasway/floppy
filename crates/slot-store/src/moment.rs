//! The moments slot keeps by itself beside the ring: one only of each kind, replaced by the next,
//! never counted among the ten.
//!
//! Its file carries its date (`<kind>_<stamp>.state`), so the new one is whole on the card before
//! the old one goes: power lost in between leaves one of the two readable.

use std::path::PathBuf;

use crate::atomic::{atomic_write, sync_dir};
use crate::ring::{is_stamp, StateEntry, StateRing, STATE_EXT, THUMB_EXT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moment {
    /// Before the last state was loaded: a load made by mistake then costs nothing.
    BeforeLoad,
    /// Where the last resumed session began, which is where the one before was left.
    SessionStart,
}

impl Moment {
    pub const ALL: [Moment; 2] = [Moment::BeforeLoad, Moment::SessionStart];

    fn prefix(self) -> &'static str {
        match self {
            Moment::BeforeLoad => "before-load_",
            Moment::SessionStart => "session-start_",
        }
    }
}

impl StateEntry {
    /// Which of them this is, `None` for a save of the player's.
    pub fn moment(&self) -> Option<Moment> {
        let name = self.state.file_name()?.to_str()?;
        Moment::ALL.into_iter().find(|m| name.starts_with(m.prefix()))
    }
}

impl StateRing {
    pub fn keep_moment(
        &self,
        moment: Moment,
        state: &[u8],
        thumb_png: &[u8],
        stamp: &str,
    ) -> std::io::Result<()> {
        if !is_stamp(stamp) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not a state stamp: {stamp}"),
            ));
        }
        std::fs::create_dir_all(&self.dir)?;
        let name = format!("{}{stamp}", moment.prefix());
        let (thumb, kept) = (self.path(&name, THUMB_EXT), self.path(&name, STATE_EXT));
        atomic_write(&thumb, thumb_png)?;
        if let Err(e) = atomic_write(&kept, state) {
            // No picture is left waiting for a state that never came.
            if !kept.is_file() {
                let _ = std::fs::remove_file(&thumb);
            }
            return Err(e);
        }
        self.drop_moments(moment, Some(stamp))
    }

    /// The one kept, the latest when a cut write left two.
    pub fn moment(&self, moment: Moment) -> Option<StateEntry> {
        let stamp = self
            .moment_files(moment)
            .into_iter()
            .filter(|(_, ext, path)| ext == STATE_EXT && path.is_file())
            .map(|(stamp, _, _)| stamp)
            .max()?;
        let name = format!("{}{stamp}", moment.prefix());
        Some(StateEntry {
            state: self.path(&name, STATE_EXT),
            thumb: self.path(&name, THUMB_EXT),
            stamp,
            protected: false,
        })
    }

    /// Every one kept, of each kind.
    pub fn moments(&self) -> Vec<StateEntry> {
        Moment::ALL.into_iter().filter_map(|m| self.moment(m)).collect()
    }

    pub fn remove_moment(&self, moment: Moment) -> std::io::Result<()> {
        self.drop_moments(moment, None)
    }

    fn drop_moments(&self, moment: Moment, keep: Option<&str>) -> std::io::Result<()> {
        let mut gone = false;
        let mut failed = None;
        // States first: a picture never outlives its state by more than a cut.
        let mut files = self.moment_files(moment);
        files.sort_by_key(|(_, ext, _)| ext != STATE_EXT);
        for (stamp, ext, path) in files {
            if keep == Some(stamp.as_str()) {
                continue;
            }
            match std::fs::remove_file(&path) {
                Ok(()) => gone = true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                // A state that stays would still be shown; a picture left behind is only litter.
                Err(e) if ext == STATE_EXT => failed = Some(e),
                Err(_) => {}
            }
        }
        if gone {
            sync_dir(&self.dir.join(moment.prefix()));
        }
        failed.map_or(Ok(()), Err)
    }

    /// Every `<kind>_<stamp>.state` and `.png` in the ring's folder: stamp, extension, path.
    fn moment_files(&self, moment: Moment) -> Vec<(String, String, PathBuf)> {
        let Ok(dir) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        dir.flatten()
            .filter_map(|entry| {
                // Only files: a folder by that name is nothing this wrote, and is left alone.
                if entry.file_type().ok()?.is_dir() {
                    return None;
                }
                let path = entry.path();
                let ext = path.extension()?.to_str()?.to_string();
                let stamp = path.file_stem()?.to_str()?.strip_prefix(moment.prefix())?.to_string();
                ((ext == STATE_EXT || ext == THUMB_EXT) && is_stamp(&stamp)).then_some((stamp, ext, path))
            })
            .collect()
    }
}
