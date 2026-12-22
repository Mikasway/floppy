//! Saves and resume states the card would not take: kept in memory, tried again, and read back
//! if the game is put in again first. Each is known by its file, so another game's save landing
//! never hides one that did not. What another console, a computer or the web page put on the
//! card meanwhile wins over what is held.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use slot_store::{clean_label, write_slot_state, Core, Platform, SlotState, StateRing};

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
    /// The game's save is not the one of the last write.
    pub changed: bool,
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
    /// The save on the card when this one failed, `None` when it could not be read: another
    /// one there since came from elsewhere.
    was: Option<Option<Vec<u8>>>,
    cause: &'static str,
}

impl Held {
    fn is(&self, platform: Platform, stem: &str, file: File) -> bool {
        self.platform == platform && self.stem == stem && self.file == file
    }

    fn on_card(&self) -> Option<Option<Vec<u8>>> {
        persist::read_sav(&self.root, self.platform, &self.stem).ok()
    }

    /// The card could not be read when this save failed: one there now may be from elsewhere.
    fn keep_unknown(&self) {
        let there = self.on_card().flatten();
        if there.is_some_and(|there| there != *self.bytes) {
            let name = self.file.name(self.platform, &self.stem);
            if let Err(e) = save_backup::keep(&self.root, save_backup::BACKUPS, &name) {
                eprintln!("slot: retry: {name}: no copy kept: {e}");
            }
        }
    }

    /// The game's save on the card was changed or taken away by something else.
    fn outdated(&self) -> bool {
        match (&self.was, self.on_card()) {
            (Some(was), Some(now)) => *was != now,
            _ => false,
        }
    }
}

#[derive(Default)]
struct Inner {
    held: Vec<Held>,
    /// Games whose save moved on since their last resume state: on a core whose states hold
    /// the save, that state would bring the old save back.
    ahead: Vec<(Platform, String)>,
}

#[derive(Default)]
pub struct HeldSaves {
    inner: Mutex<Inner>,
}

impl HeldSaves {
    /// Writes the save, then the resume state, each whatever became of the other.
    pub fn write(&self, job: Job, card: &CardWrites) -> Written {
        let mut out = Written {
            ok: true,
            changed: false,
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
        if let Some(sav) = job.sav {
            // The game went on from the card's: the held one is not this one's past.
            if let Some(h) = self.find(job.platform, &job.stem, File::Sav) {
                if h.outdated() {
                    self.give_way(&h, card);
                }
            }
            let known = self.bytes(job.platform, &job.stem, File::Sav).as_ref() == Some(&sav);
            let landed = self.put(held(File::Sav, sav), card);
            out.ok = landed.is_some();
            out.changed = !known && landed != Some(SavWrite::Same);
        }
        if out.changed {
            self.set_ahead(job.platform, &job.stem, true);
        }
        let resume = File::Resume(job.core);
        let stale = match job.resume {
            // One held from before this save would undo it.
            Resume::Keep => out.changed && self.forget(job.platform, &job.stem, resume, card),
            Resume::Missing => true,
            Resume::Write(state) => {
                let landed = self.put(held(resume, state), card).is_some();
                out.ok &= landed;
                if landed {
                    self.set_ahead(job.platform, &job.stem, false);
                }
                !landed
            }
        };
        if stale {
            self.set_aside(&job.root, job.platform, job.core, &job.stem);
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
        let waiting: Vec<_> = self
            .lock()
            .held
            .iter()
            .map(|h| (h.platform, h.stem.clone(), h.file))
            .collect();
        for (platform, stem, file) in waiting {
            // Read again each time: a save that just landed changes what its resume waits for.
            let Some(held) = self.find(platform, &stem, file) else {
                continue;
            };
            if held.outdated() {
                self.give_way(&held, card);
                continue;
            }
            if file == File::Sav && held.was.is_none() {
                held.keep_unknown();
            }
            let root = held.root.clone();
            match (self.put(held, card), file) {
                (Some(_), File::Resume(_)) => self.set_ahead(platform, &stem, false),
                (None, File::Resume(core)) => self.set_aside(&root, platform, core, &stem),
                _ => {}
            }
        }
        self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().held.is_empty()
    }

    /// The save to start the game from rather than the card's.
    pub fn sav(&self, platform: Platform, stem: &str, card: &CardWrites) -> Option<Vec<u8>> {
        self.newest(platform, stem, File::Sav, card)
    }

    pub fn resume(
        &self,
        platform: Platform,
        core: Core,
        stem: &str,
        card: &CardWrites,
    ) -> Option<Vec<u8>> {
        self.newest(platform, stem, File::Resume(core), card)
    }

    /// [`Self::ahead`], with no resume state held that will make up for it.
    pub fn wants_resume(&self, platform: Platform, core: Core, stem: &str) -> bool {
        self.ahead(platform, stem) && self.find(platform, stem, File::Resume(core)).is_none()
    }

    /// The resume state on the card is older than the game's save.
    pub fn ahead(&self, platform: Platform, stem: &str) -> bool {
        self.lock()
            .ahead
            .iter()
            .any(|(p, s)| *p == platform && s == stem)
    }

    /// The core refused this resume state, or another core takes the game: it must not come back.
    pub fn forget_resume(&self, platform: Platform, core: Core, stem: &str, card: &CardWrites) {
        self.forget(platform, stem, File::Resume(core), card);
    }

    /// The file to name on the alarm and why it failed: a save before a resume state.
    pub fn failing(&self) -> Option<(String, &'static str)> {
        let inner = self.lock();
        let held = &inner.held;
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
        if written.is_err() {
            held.was = held.on_card();
        }
        let all = &mut self.lock().held;
        all.retain(|h| !h.is(platform, &held.stem, held.file));
        match written {
            Ok(w) => {
                if held.file == File::Sav {
                    for h in all.iter_mut() {
                        if h.platform == platform && h.stem == held.stem {
                            h.was = Some(Some(held.bytes.to_vec()));
                        }
                    }
                }
                card.ok(&name);
                Some(w)
            }
            Err(e) => {
                eprintln!("slot: {verb}: {name}: {e}");
                card.failed_as(&name, format!("{verb}: {name}: {e}"));
                held.cause = cause(&e);
                all.push(held);
                None
            }
        }
    }

    /// The card's save came from elsewhere since: what is held is not written over it, a save
    /// goes to `Backups/saves`.
    fn give_way(&self, held: &Held, card: &CardWrites) {
        let name = held.file.name(held.platform, &held.stem);
        if held.file == File::Sav {
            if let Err(e) = save_backup::store(&held.root, &name, &held.bytes) {
                eprintln!("slot: {name}: changed on the card, held copy not kept yet: {e}");
                return;
            }
        }
        eprintln!("slot: {name}: changed on the card meanwhile, held copy not written over it");
        self.forget(held.platform, &held.stem, held.file, card);
    }

    fn newest(
        &self,
        platform: Platform,
        stem: &str,
        file: File,
        card: &CardWrites,
    ) -> Option<Vec<u8>> {
        let held = self.find(platform, stem, file)?;
        if held.outdated() {
            self.give_way(&held, card);
            return None;
        }
        Some(held.bytes.to_vec())
    }

    /// Whether there was one.
    fn forget(&self, platform: Platform, stem: &str, file: File, card: &CardWrites) -> bool {
        let held = &mut self.lock().held;
        let before = held.len();
        held.retain(|h| !h.is(platform, stem, file));
        card.ok(&file.name(platform, stem));
        held.len() < before
    }

    /// Takes the card's resume state away when the save moved on without it.
    fn set_aside(&self, root: &Path, platform: Platform, core: Core, stem: &str) {
        if !self.ahead(platform, stem) {
            return;
        }
        match StateRing::new(root, platform, core, stem).set_resume_aside() {
            Ok(had) => {
                if had {
                    eprintln!("slot: resume: {stem}: older than its save, set aside");
                }
                self.set_ahead(platform, stem, false);
            }
            Err(e) => eprintln!("slot: resume: {stem}: could not be set aside: {e}"),
        }
    }

    fn set_ahead(&self, platform: Platform, stem: &str, on: bool) {
        let ahead = &mut self.lock().ahead;
        ahead.retain(|(p, s)| !(*p == platform && s == stem));
        if on {
            ahead.push((platform, stem.to_owned()));
        }
    }

    fn find(&self, platform: Platform, stem: &str, file: File) -> Option<Held> {
        let inner = self.lock();
        inner
            .held
            .iter()
            .find(|h| h.is(platform, stem, file))
            .cloned()
    }

    fn bytes(&self, platform: Platform, stem: &str, file: File) -> Option<Vec<u8>> {
        self.find(platform, stem, file).map(|h| h.bytes.to_vec())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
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
