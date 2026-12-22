//! Saves and resume states the card would not take: kept in memory, tried again, and read back
//! if the game is put in again first. Each is known by its file, so another game's save landing
//! never hides one that did not.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use slot_store::{clean_label, write_slot_state, Core, Platform, SlotState};

use crate::card_log::CardWrites;
use crate::persist::{self, SavWrite};
use crate::save_backup;

/// What a write does with the resume state.
pub enum Resume {
    /// Not its turn: the one on the card stays.
    Keep,
    /// The core gave none, though this was the moment to write it.
    Missing,
    Write(Vec<u8>),
}

pub struct Job {
    pub root: PathBuf,
    pub platform: Platform,
    pub core: Core,
    pub stem: String,
    pub sav: Option<Vec<u8>>,
    pub resume: Resume,
    /// What asked for it, for the log.
    pub verb: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// Everything asked for is on the card.
    pub ok: bool,
    /// The save on the card changed from an earlier one.
    pub replaced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum File {
    Sav,
    /// The resume state of one core.
    Resume(Core),
}

impl File {
    /// From the root of the card.
    fn name(self, platform: Platform, stem: &str) -> String {
        match self {
            File::Sav => persist::sav_name(platform, stem),
            File::Resume(core) => format!(
                "States/{}/{}/{stem}/resume.state",
                platform.dir_name(),
                core.as_str()
            ),
        }
    }
}

#[derive(Clone)]
struct Held {
    root: PathBuf,
    platform: Platform,
    stem: String,
    file: File,
    bytes: Arc<Vec<u8>>,
    verb: &'static str,
    /// The save on the card when this one failed: another one there since came from elsewhere.
    was: Option<Vec<u8>>,
    cause: &'static str,
}

impl Held {
    fn on_card(&self) -> Option<Vec<u8>> {
        match self.file {
            File::Sav => persist::read_sav(&self.root, self.platform, &self.stem)
                .ok()
                .flatten(),
            File::Resume(_) => None,
        }
    }
}

#[derive(Default)]
pub struct HeldSaves {
    held: Mutex<Vec<Held>>,
}

impl HeldSaves {
    /// Writes the save, then the resume state, each whatever became of the other.
    pub fn write(&self, job: Job, card: &CardWrites) -> Written {
        let mut out = Written {
            ok: true,
            replaced: false,
        };
        let held = |file, bytes| Held {
            root: job.root.clone(),
            platform: job.platform,
            stem: job.stem.clone(),
            file,
            bytes: Arc::new(bytes),
            verb: job.verb,
            was: None,
            cause: "",
        };
        let mut landed = SavWrite::Same;
        if let Some(sav) = job.sav {
            match self.put(held(File::Sav, sav), card) {
                Some(w) => landed = w,
                None => out.ok = false,
            }
        }
        out.replaced = landed == SavWrite::Replaced;
        let resumed = match job.resume {
            Resume::Keep => {
                // One held from before this save would undo it.
                if landed != SavWrite::Same {
                    self.forget(job.platform, &job.stem, File::Resume(job.core), card);
                }
                true
            }
            Resume::Missing => false,
            Resume::Write(state) => {
                let on_card = self
                    .put(held(File::Resume(job.core), state), card)
                    .is_some();
                out.ok &= on_card;
                on_card
            }
        };
        if !resumed && landed != SavWrite::Same {
            set_aside(&job.root, job.platform, job.core, &job.stem);
        }
        out
    }

    /// [`Self::write`], then the slot emptied: a game whose files are not on the card stays the
    /// one to start next.
    pub fn eject(&self, job: Job, slot: &SlotState, card: &CardWrites) -> bool {
        let root = job.root.clone();
        if !self.write(job, card).ok {
            return false;
        }
        let mut slot = slot.clone();
        slot.cart = None;
        slot.cart_platform = None;
        let written = write_slot_state(&root, &slot);
        if let Err(e) = &written {
            eprintln!("slot: eject: {e}");
        }
        card.wrote("slot.state", &written);
        written.is_ok()
    }

    /// Tries everything held again. True when nothing is left.
    pub fn retry(&self, card: &CardWrites) -> bool {
        let waiting = self.lock().clone();
        for held in waiting {
            // Another console's save may have come since: it is not lost to this one.
            let there = held.on_card();
            if there.is_some() && there != held.was {
                let path = persist::sav_name(held.platform, &held.stem);
                if let Err(e) = save_backup::keep(&held.root, save_backup::BACKUPS, &path) {
                    eprintln!("slot: retry: {path}: no copy kept: {e}");
                }
            }
            self.put(held, card);
        }
        self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn sav(&self, platform: Platform, stem: &str) -> Option<Vec<u8>> {
        self.bytes(platform, stem, File::Sav)
    }

    pub fn resume(&self, platform: Platform, core: Core, stem: &str) -> Option<Vec<u8>> {
        self.bytes(platform, stem, File::Resume(core))
    }

    /// The file to name on the alarm and why it failed: a save before a resume state.
    pub fn failing(&self) -> Option<(String, &'static str)> {
        let held = self.lock();
        let h = held.iter().rfind(|h| h.file == File::Sav).or(held.last())?;
        let ext = match h.file {
            File::Sav => "sav",
            File::Resume(_) => "state",
        };
        Some((format!("{}.{ext}", clean_label(&h.stem)), h.cause))
    }

    fn put(&self, mut held: Held, card: &CardWrites) -> Option<SavWrite> {
        let (root, platform, stem, verb) = (&held.root, held.platform, &held.stem, held.verb);
        let name = held.file.name(platform, stem);
        let written = match held.file {
            File::Sav => persist::write_sav(root, platform, stem, &held.bytes),
            File::Resume(core) => persist::write_resume(root, platform, core, stem, &held.bytes)
                .map(|()| SavWrite::Same),
        };
        let mut all = self.lock();
        all.retain(|h| !(h.platform == platform && h.stem == *stem && h.file == held.file));
        match written {
            Ok(w) => {
                card.ok(&name);
                Some(w)
            }
            Err(e) => {
                eprintln!("slot: {verb}: {name}: {e}");
                card.failed_as(&name, format!("{verb}: {name}: {e}"));
                held.cause = cause(&e);
                held.was = held.on_card();
                all.push(held);
                None
            }
        }
    }

    fn forget(&self, platform: Platform, stem: &str, file: File, card: &CardWrites) {
        self.lock()
            .retain(|h| !(h.platform == platform && h.stem == stem && h.file == file));
        card.ok(&file.name(platform, stem));
    }

    fn bytes(&self, platform: Platform, stem: &str, file: File) -> Option<Vec<u8>> {
        self.lock()
            .iter()
            .find(|h| h.platform == platform && h.stem == stem && h.file == file)
            .map(|h| h.bytes.to_vec())
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Held>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The save moved on without its resume state: on a core whose states hold the save, the old
/// one would bring the old save back.
fn set_aside(root: &std::path::Path, platform: Platform, core: Core, stem: &str) {
    match persist::set_resume_aside(root, platform, core, stem) {
        Ok(true) => eprintln!("slot: resume: {stem}: older than its save, set aside"),
        Ok(false) => {}
        Err(e) => eprintln!("slot: resume: {stem}: could not be set aside: {e}"),
    }
}

fn cause(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::{QuotaExceeded, ReadOnlyFilesystem, StorageFull};
    match e.kind() {
        StorageFull | QuotaExceeded => "card full",
        ReadOnlyFilesystem => "read only",
        _ => "card error",
    }
}
