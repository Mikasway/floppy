use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::atomic::{atomic_write, sync_dir};
use crate::core::Core;
use crate::platform::Platform;
use crate::protect::KEEP_EXT;

pub const RING_MAX: usize = 10;

pub(crate) const STATE_EXT: &str = "state";
pub(crate) const THUMB_EXT: &str = "png";
const RESUME: &str = "resume";
const ASIDE: &str = "resume-before";
const REFUSED: &str = "resume-refused";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StateEntry {
    pub stamp: String,
    pub state: PathBuf,
    pub thumb: PathBuf,
    /// By the player: no save pushes it out.
    pub protected: bool,
}

pub struct StateRing {
    pub(crate) dir: PathBuf,
}

impl StateRing {
    pub fn new(root: &Path, platform: Platform, core: Core, stem: &str) -> Self {
        StateRing {
            dir: root
                .join("States")
                .join(platform.dir_name())
                .join(core.as_str())
                .join(stem),
        }
    }

    pub fn push(&self, state: &[u8], thumb_png: &[u8], stamp: &str) -> std::io::Result<()> {
        self.put_back(state, thumb_png, stamp)?;
        self.evict()
    }

    /// [`Self::push`], and none goes to make room.
    pub fn put_back(&self, state: &[u8], thumb_png: &[u8], stamp: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        // The mark of a state gone from the card by hand is not this one's.
        let _ = std::fs::remove_file(self.path(stamp, KEEP_EXT));
        atomic_write(&self.path(stamp, THUMB_EXT), thumb_png)?;
        atomic_write(&self.path(stamp, STATE_EXT), state)
    }

    pub fn list(&self) -> std::io::Result<Vec<StateEntry>> {
        let dir = match std::fs::read_dir(&self.dir) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };

        let mut entries = Vec::new();
        let mut kept = HashSet::new();
        for entry in dir {
            let path = entry?.path();
            let ext = path.extension().and_then(|e| e.to_str());
            if ext == Some(KEEP_EXT) {
                kept.extend(path.file_stem().and_then(|s| s.to_str()).map(str::to_string));
            }
            if ext != Some(STATE_EXT) {
                continue;
            }
            let Some(stamp) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_stamp(stamp) {
                continue;
            }
            entries.push(self.entry(stamp));
        }
        for e in &mut entries {
            e.protected = kept.contains(&e.stamp);
        }
        entries.sort_by(|a, b| b.stamp.cmp(&a.stamp));
        Ok(entries)
    }

    /// Where the state of that date is, or would be.
    pub fn entry(&self, stamp: &str) -> StateEntry {
        StateEntry {
            thumb: self.path(stamp, THUMB_EXT),
            state: self.path(stamp, STATE_EXT),
            stamp: stamp.to_string(),
            protected: false,
        }
    }

    pub fn read(&self, stamp: &str) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
        let state = std::fs::read(self.stamped(stamp, STATE_EXT)?)?;
        let thumb = std::fs::read(self.path(stamp, THUMB_EXT)).unwrap_or_default();
        Ok((state, thumb))
    }

    pub fn remove(&self, stamp: &str) -> std::io::Result<()> {
        std::fs::remove_file(self.stamped(stamp, STATE_EXT)?)?;
        let _ = std::fs::remove_file(self.path(stamp, THUMB_EXT));
        let _ = std::fs::remove_file(self.path(stamp, KEEP_EXT));
        Ok(())
    }

    pub fn write_resume(&self, state: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        atomic_write(&self.path(RESUME, STATE_EXT), state)
    }

    pub fn read_resume(&self) -> std::io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.path(RESUME, STATE_EXT)) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn resume_len(&self) -> Option<u64> {
        let meta = std::fs::metadata(self.path(RESUME, STATE_EXT)).ok()?;
        Some(meta.len())
    }

    pub fn has_resume(&self) -> bool {
        self.path(RESUME, STATE_EXT).is_file()
    }

    pub fn retire_resume(&self, stamp: &str) -> std::io::Result<Option<PathBuf>> {
        let from = self.path(RESUME, STATE_EXT);
        if !from.exists() {
            return Ok(None);
        }
        let to = self.free_refused(stamp);
        std::fs::rename(&from, &to)?;
        sync_dir(&to);
        Ok(Some(to))
    }

    /// Takes the resume state away from the next launch, kept as `resume-before.state` (the
    /// last one only). False when there was none.
    pub fn set_resume_aside(&self) -> std::io::Result<bool> {
        self.rename_resume(RESUME, ASIDE)
    }

    /// Undoes [`Self::set_resume_aside`].
    pub fn bring_resume_back(&self) -> std::io::Result<bool> {
        self.rename_resume(ASIDE, RESUME)
    }

    fn rename_resume(&self, from: &str, to: &str) -> std::io::Result<bool> {
        let to = self.path(to, STATE_EXT);
        match std::fs::rename(self.path(from, STATE_EXT), &to) {
            Ok(()) => {
                sync_dir(&to);
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn free_refused(&self, stamp: &str) -> PathBuf {
        let base = format!("{REFUSED}-{stamp}");
        let first = self.path(&base, STATE_EXT);
        if !first.exists() {
            return first;
        }
        (2u32..)
            .map(|n| self.path(&format!("{base}-{n}"), STATE_EXT))
            .find(|p| !p.exists())
            .unwrap_or(first)
    }

    /// One goes for one that came. Protected ones given back to the ring may make it longer than
    /// ten: they do not all go at the next save.
    fn evict(&self) -> std::io::Result<()> {
        let loose = self.loose()?;
        match loose.last().filter(|_| loose.len() > RING_MAX) {
            Some(old) => self.remove(&old.stamp),
            None => Ok(()),
        }
    }

    pub(crate) fn path(&self, stem: &str, ext: &str) -> PathBuf {
        self.dir.join(format!("{stem}.{ext}"))
    }

    pub(crate) fn stamped(&self, stamp: &str, ext: &str) -> std::io::Result<PathBuf> {
        if !is_stamp(stamp) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not a state stamp: {stamp}"),
            ));
        }
        Ok(self.path(stamp, ext))
    }
}

pub fn is_stamp(s: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00_00-00-00";
    s.len() == SHAPE.len()
        && s.bytes().zip(SHAPE).all(|(c, shape)| match shape {
            b'0' => c.is_ascii_digit(),
            _ => c == *shape,
        })
}
