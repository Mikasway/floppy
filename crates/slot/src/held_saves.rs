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
    fn keep_unknown(&self) -> std::io::Result<()> {
        let there = self.on_card().flatten();
        if self.was.is_some() || there.is_none_or(|there| there == *self.bytes) {
            return Ok(());
        }
        let name = self.file.name(self.platform, &self.stem);
        save_backup::keep(&self.root, save_backup::BACKUPS, &name)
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
    /// Saves that gave way to another on the card, still to be copied to `Backups/saves`.
    to_copy: Vec<Held>,
    /// Games whose save moved on since this core's last resume state: on a core whose states
    /// hold the save, that state would bring the old save back.
    ahead: Vec<(Platform, String, Core)>,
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
            let before = self.find(job.platform, &job.stem, File::Sav);
            let before = before.filter(|h| !h.outdated() || self.give_way(h, card));
            let known = before.as_ref().is_some_and(|h| *h.bytes == sav);
            let new = held(File::Sav, sav);
            let landed = match before.map_or(Ok(()), |h| h.keep_unknown()) {
                Ok(()) => self.put(new, card),
                Err(e) => {
                    self.hold(new, &e, card);
                    None
                }
            };
            out.ok = landed.is_some();
            out.changed = !known && landed != Some(SavWrite::Same);
        }
        if out.changed {
            self.set_ahead(job.platform, job.core, &job.stem, true);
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
                    self.set_ahead(job.platform, job.core, &job.stem, false);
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
        self.copy_aside(card);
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
            if file == File::Sav {
                if let Err(e) = held.keep_unknown() {
                    self.hold(held, &e, card);
                    continue;
                }
            }
            let root = held.root.clone();
            match (self.put(held, card), file) {
                (Some(_), File::Resume(core)) => self.set_ahead(platform, core, &stem, false),
                (None, File::Resume(core)) => self.set_aside(&root, platform, core, &stem),
                _ => {}
            }
        }
        self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        let inner = self.lock();
        inner.held.is_empty() && inner.to_copy.is_empty()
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
        self.ahead(platform, core, stem) && self.find(platform, stem, File::Resume(core)).is_none()
    }

    /// This core's resume state on the card is older than the game's save.
    pub fn ahead(&self, platform: Platform, core: Core, stem: &str) -> bool {
        self.lock()
            .ahead
            .iter()
            .any(|(p, s, c)| *p == platform && s == stem && *c == core)
    }

    /// The core refused this resume state, or another core takes the game: it must not come back.
    pub fn forget_resume(&self, platform: Platform, core: Core, stem: &str, card: &CardWrites) {
        self.forget(platform, stem, File::Resume(core), card);
    }

    /// The file to name on the alarm and why it failed: a save before a resume state.
    pub fn failing(&self) -> Option<(String, &'static str)> {
        let inner = self.lock();
        let held = &inner.held;
        let h = held
            .iter()
            .rfind(|h| h.file == File::Sav)
            .or(inner.to_copy.last())
            .or(held.last())?;
        let ext = match h.file {
            File::Sav => "sav",
            File::Resume(_) => "state",
        };
        Some((format!("{}.{ext}", clean_label(&h.stem)), h.cause))
    }

    fn put(&self, mut held: Held, card: &CardWrites) -> Option<SavWrite> {
        let (root, platform, stem) = (&held.root, held.platform, &held.stem);
        let written = match held.file {
            File::Sav => persist::write_sav(root, platform, stem, &held.bytes),
            File::Resume(core) => persist::write_resume(root, platform, core, stem, &held.bytes)
                .map(|()| SavWrite::Same),
        };
        match written {
            Ok(w) => {
                let all = &mut self.lock().held;
                all.retain(|h| !h.is(platform, stem, held.file));
                if held.file == File::Sav {
                    for h in all.iter_mut() {
                        if h.platform == platform && h.stem == *stem {
                            h.was = Some(Some(held.bytes.to_vec()));
                        }
                    }
                }
                card.ok(&held.file.name(platform, stem));
                Some(w)
            }
            Err(e) => {
                held.was = held.on_card();
                self.hold(held, &e, card);
                None
            }
        }
    }

    /// Keeps in memory what `e` kept from the card, in place of what was held for that file.
    fn hold(&self, mut held: Held, e: &std::io::Error, card: &CardWrites) {
        let name = held.file.name(held.platform, &held.stem);
        let verb = held.verb;
        eprintln!("slot: {verb}: {name}: {e}");
        card.failed_as(&name, format!("{verb}: {name}: {e}"));
        held.cause = cause(e);
        let all = &mut self.lock().held;
        all.retain(|h| !h.is(held.platform, &held.stem, held.file));
        all.push(held);
    }

    /// The card's save came from elsewhere since: what is held is not written over it, a save
    /// goes to `Backups/saves`. Always false: it is no longer held.
    fn give_way(&self, held: &Held, card: &CardWrites) -> bool {
        let name = held.file.name(held.platform, &held.stem);
        eprintln!("slot: {name}: changed on the card meanwhile, held copy not written over it");
        if held.file == File::Sav {
            self.lock().to_copy.push(held.clone());
        }
        self.forget(held.platform, &held.stem, held.file, card);
        self.copy_aside(card);
        false
    }

    /// Copies to `Backups/saves` the saves that gave way; one refused stays for the next time.
    fn copy_aside(&self, card: &CardWrites) {
        let waiting = self.lock().to_copy.clone();
        for held in waiting {
            let name = held.file.name(held.platform, &held.stem);
            // Not the save's own name: the game's next save landing must not clear the alarm.
            let what = format!("{}/{name}", save_backup::BACKUPS);
            match save_backup::store(&held.root, &name, &held.bytes) {
                Ok(()) => {
                    card.ok(&what);
                    let left = &mut self.lock().to_copy;
                    left.retain(|h| !Arc::ptr_eq(&h.bytes, &held.bytes));
                }
                Err(e) => {
                    eprintln!("slot: {what}: {e}");
                    for h in &mut self.lock().to_copy {
                        if Arc::ptr_eq(&h.bytes, &held.bytes) {
                            h.cause = cause(&e);
                        }
                    }
                }
            }
        }
        for held in &self.lock().to_copy {
            let name = held.file.name(held.platform, &held.stem);
            let what = format!("{}/{name}", save_backup::BACKUPS);
            card.failed_as(&what, format!("{what}: {}", held.cause));
        }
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
        if !self.ahead(platform, core, stem) {
            return;
        }
        match StateRing::new(root, platform, core, stem).set_resume_aside() {
            Ok(had) => {
                if had {
                    eprintln!("slot: resume: {stem}: older than its save, set aside");
                }
                self.set_ahead(platform, core, stem, false);
            }
            Err(e) => eprintln!("slot: resume: {stem}: could not be set aside: {e}"),
        }
    }

    fn set_ahead(&self, platform: Platform, core: Core, stem: &str, on: bool) {
        let ahead = &mut self.lock().ahead;
        ahead.retain(|(p, s, c)| !(*p == platform && s == stem && *c == core));
        if on {
            ahead.push((platform, stem.to_owned(), core));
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
