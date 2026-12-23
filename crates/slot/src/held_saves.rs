//! Saves and resume states the card would not take: kept in memory and off the card
//! ([`crate::save_shelter`]), tried again, and read back if the game is put in again first. Each
//! is known by its file, so another game's save landing never hides one that did not. What
//! another console, a computer or the web page put on the card meanwhile wins over what is held.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use slot_store::{clean_label, write_slot_state, Core, Platform, SlotState, StateRing};

use crate::card_log::CardWrites;
use crate::persist::{self, SavWrite};
use crate::save_backup;
use crate::save_shelter::{
    print, print_of, Kept, Kind, Missing, Place, Print, Shelter, IN_BACKUPS,
};

/// No core's state comes near: a bigger file is somebody's own, moved but never read.
const STATE_MAX: u64 = 256 << 20;
/// Stands for the print of such a file.
const TOO_BIG: Print = [0; 32];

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
    /// As the alarm names it.
    fn label(self, stem: &str) -> String {
        let ext = match self {
            File::Sav => "sav",
            File::Resume(_) => "state",
        };
        format!("{}.{ext}", clean_label(stem))
    }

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

/// The card's resume state, seen from one held.
#[derive(Clone, Copy, PartialEq, Eq)]
enum There {
    /// None, the same, or the older one it was refused over: it may be written over.
    Known,
    /// Put there since: it wins.
    Sent,
    /// Nothing says which came first: it is copied, or moved, before it is written over.
    Unknown,
}

#[derive(Clone)]
struct Held {
    root: PathBuf,
    platform: Platform,
    stem: String,
    file: File,
    bytes: Arc<Vec<u8>>,
    verb: &'static str,
    /// The save on the card when this one failed, `None` when that is not known: another one
    /// there since came from elsewhere.
    was: Option<Option<Print>>,
    /// For a resume state, the one on the card when this one failed, as `was` is for the save.
    over: Option<Option<Print>>,
    cause: &'static str,
    /// Held since before slot started: the card may have been anywhere in between.
    restored: bool,
    /// Off the card too, or nowhere to put it.
    safe: bool,
    /// Where it is copied when it gives way.
    under: &'static str,
}

impl Held {
    fn is(&self, platform: Platform, stem: &str, file: File) -> bool {
        self.platform == platform && self.stem == stem && self.file == file
    }

    fn same_game(&self, other: &Held) -> bool {
        self.platform == other.platform && self.stem == other.stem
    }

    /// The card's save, `None` when nothing can be said of it: a card pulled out leaves an
    /// empty folder, which is not a save taken away.
    fn on_card(&self) -> Option<Option<Print>> {
        let there = persist::read_sav(&self.root, self.platform, &self.stem).ok()?;
        if there.is_none() && !crate::root::saves_dir(&self.root).is_dir() {
            return None;
        }
        Some(there.map(|sav| print(&sav)))
    }

    /// The card could not be read when this save failed: one there now may be from elsewhere.
    fn keep_unknown(&self) -> std::io::Result<()> {
        let there = self.on_card().flatten();
        if self.was.is_some() || there.is_none_or(|there| there == print(&self.bytes)) {
            return Ok(());
        }
        let name = self.file.name(self.platform, &self.stem);
        save_backup::keep(&self.root, save_backup::BACKUPS, &name)
    }

    /// The card's resume state of `core`, `None` when nothing can be said of it, as for
    /// [`Self::on_card`].
    fn state_on_card(&self, core: Core) -> Option<Option<Print>> {
        let there = self.read_state(core).ok()?;
        if there.is_none() && !crate::root::saves_dir(&self.root).is_dir() {
            return None;
        }
        Some(there)
    }

    /// Never all in memory: anything may have been put there.
    fn read_state(&self, core: Core) -> std::io::Result<Option<Print>> {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        let name = File::Resume(core).name(self.platform, &self.stem);
        let read = std::fs::File::open(self.root.join(name)).and_then(|file| {
            match file.metadata()?.len() > STATE_MAX {
                true => Ok(TOO_BIG),
                false => print_of(file),
            }
        });
        match read {
            Ok(print) => Ok(Some(print)),
            Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// What the card's resume state is to this one.
    fn there(&self, core: Core) -> There {
        match (self.read_state(core), self.over) {
            // One taken away leaves its place to this one.
            (Ok(None), _) => There::Known,
            // One too big is nobody's to start from, and looks like any other as big.
            (Err(_) | Ok(Some(TOO_BIG)), _) => There::Unknown,
            (Ok(Some(there)), Some(over)) if over == Some(there) => There::Known,
            (Ok(Some(there)), _) if there == print(&self.bytes) => There::Known,
            (Ok(Some(_)), Some(_)) => There::Sent,
            (Ok(Some(_)), None) => There::Unknown,
        }
    }

    /// The card was given another resume state since it refused this one.
    fn resent(&self) -> bool {
        matches!(self.file, File::Resume(core) if self.there(core) == There::Sent)
    }

    /// Copies the card's resume state, for this one to take its place.
    fn keep_card_state(&self, core: Core) -> std::io::Result<()> {
        let name = self.file.name(self.platform, &self.stem);
        match self.read_state(core) {
            Ok(None) => Ok(()),
            // Nothing to read, nor room to find.
            Ok(Some(TOO_BIG)) => save_backup::move_away(&self.root, &name).map(|_| ()),
            Ok(Some(there)) if there == print(&self.bytes) => Ok(()),
            Ok(Some(_)) => {
                save_backup::keep_once(&self.root, save_backup::BACKUPS, &name)?;
                crate::backup_purge::purge(&self.root, save_backup::BACKUPS, &name);
                Ok(())
            }
            Err(e) => match std::fs::metadata(self.root.join(&name)) {
                Ok(there) if there.is_file() => {
                    save_backup::move_away(&self.root, &name).map(|_| ())
                }
                Ok(_) => Ok(()),
                Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(_) => Err(e),
            },
        }
    }

    fn kept(&self, ahead: &[(Platform, String, Core)]) -> Kept {
        let mine = |(p, s, _): &&(Platform, String, Core)| {
            self.file == File::Sav && *p == self.platform && *s == self.stem
        };
        Kept {
            kind: match self.file {
                File::Sav => Kind::Sav,
                File::Resume(core) => Kind::Resume(core),
            },
            platform: self.platform,
            stem: self.stem.clone(),
            was: self.was,
            ahead: ahead
                .iter()
                .filter(mine)
                .map(|(_, _, core)| *core)
                .collect(),
            over: self.over,
            bytes: self.bytes.clone(),
        }
    }

    /// The game's save on the card was changed or taken away by something else.
    fn outdated(&self) -> bool {
        let Some(now) = self.on_card() else {
            return false;
        };
        let other = match self.was {
            Some(was) => was != now,
            None => self.restored && now.is_some(),
        };
        // Its own, landed just before a cut.
        other && !(self.file == File::Sav && now == Some(print(&self.bytes)))
    }
}

#[derive(Default)]
struct Inner {
    held: Vec<Held>,
    /// What gave way to another on the card, still to be copied to `Backups/saves`.
    to_copy: Vec<Held>,
    /// Games whose save moved on since this core's last resume state: on a core whose states
    /// hold the save, that state would bring the old save back.
    ahead: Vec<(Platform, String, Core)>,
    /// Resume states from elsewhere that won over a held one: a game started from that one is
    /// not theirs, and copies them before it writes its own.
    unseen: Vec<(Platform, String, Core)>,
    /// Saves a loaded state replaced, for the next write to see to before it goes over the
    /// card's.
    displaced: Vec<(Platform, String, Vec<u8>)>,
    /// The save each game last had on the card, for when it can no longer be read.
    seen: Vec<(Platform, String, Option<Print>)>,
    /// Saves of an earlier run that do not come back.
    missing: Vec<Missing>,
    unread: Vec<Unread>,
}

/// A file on the card a game was opened without: nothing of it can be read.
#[derive(Clone)]
struct Unread {
    /// Which opening it was: a later one of the same game may have gone wrong again.
    opening: Arc<()>,
    root: PathBuf,
    platform: Platform,
    stem: String,
    file: File,
    cause: &'static str,
}

impl Unread {
    /// Not the file's own name: a write of it held and landed is another matter.
    fn alarm(&self) -> String {
        format!("read {}", self.file.name(self.platform, &self.stem))
    }

    /// It reads again, or is no longer there. A card pulled out says nothing of it.
    fn over(&self) -> bool {
        let read = match self.file {
            File::Sav => persist::read_sav(&self.root, self.platform, &self.stem),
            File::Resume(core) => persist::read_resume(&self.root, self.platform, core, &self.stem),
        };
        match read {
            Ok(Some(_)) => true,
            Ok(None) => crate::root::saves_dir(&self.root).is_dir(),
            Err(_) => false,
        }
    }
}

#[derive(Default)]
pub struct HeldSaves {
    inner: Mutex<Inner>,
    shelter: Mutex<Option<Shelter>>,
}

impl HeldSaves {
    /// Takes back what an earlier run could not write to this card, and tries it again. Before
    /// any game is opened.
    pub fn open_shelter(&self, place: &Place, root: &Path, card: &CardWrites) {
        let (shelter, opened) = Shelter::open(place, root);
        *self.shelter.lock().unwrap_or_else(|e| e.into_inner()) = Some(shelter);
        let ahead: Vec<_> = opened
            .kept
            .into_iter()
            .flat_map(|kept| self.take_back(kept, root))
            .collect();
        // Once all are back: a resume state may say that the card's is newer than it.
        for (platform, stem, core) in ahead {
            self.set_ahead(platform, core, &stem, true);
            let held = self.find(platform, &stem, File::Resume(core));
            // Nor when nothing says which came first: it is copied then.
            if !held.is_some_and(|h| h.over.is_none() || h.there(core) != There::Known) {
                self.set_aside(root, platform, core, &stem);
            }
        }
        self.lock().missing = opened.missing;
        self.retry(card);
    }

    /// The resume states on the card that are older than what is taken back.
    fn take_back(&self, kept: Kept, root: &Path) -> Vec<(Platform, String, Core)> {
        let held = Held {
            root: root.to_owned(),
            platform: kept.platform,
            stem: kept.stem,
            file: match kept.kind {
                Kind::Resume(core) | Kind::AsideState(core) => File::Resume(core),
                Kind::Sav | Kind::Aside => File::Sav,
            },
            bytes: kept.bytes,
            verb: "sheltered",
            was: kept.was,
            over: kept.over,
            cause: "card error",
            restored: true,
            safe: true,
            under: save_backup::BACKUPS,
        };
        eprintln!(
            "slot: {}: taken back from an earlier run",
            held.file.name(held.platform, &held.stem)
        );
        if matches!(kept.kind, Kind::Aside | Kind::AsideState(_)) {
            self.lock().to_copy.push(held);
            return Vec::new();
        }
        let outdated = held.outdated();
        let (platform, stem) = (held.platform, held.stem.clone());
        // What the next save goes on from, should the card still not be read by then.
        if let Some(was) = held.was {
            self.set_seen(platform, &stem, was);
        }
        self.lock().held.push(held);
        let ahead = kept.ahead.into_iter().filter(|_| !outdated);
        ahead.map(|core| (platform, stem.clone(), core)).collect()
    }

    /// A save of an earlier run that does not come back, one at a time: the next after
    /// [`Self::let_go_missing`].
    pub fn missing(&self) -> Option<Missing> {
        self.lock().missing.first().cloned()
    }

    pub fn let_go_missing(&self) {
        let missing = &mut self.lock().missing;
        missing.drain(..missing.len().min(1));
    }

    /// What reading the game's save gave as it was opened. One that cannot be read stays on the
    /// alarm until [`Self::read_again`] finds it whole or a new one takes its place.
    pub fn read_sav(
        &self,
        root: &Path,
        platform: Platform,
        stem: &str,
        read: Result<(), &std::io::Error>,
        card: &CardWrites,
    ) {
        self.was_read(root, platform, stem, File::Sav, read, card);
    }

    /// [`Self::read_sav`] for the resume state of one core.
    pub fn read_resume(
        &self,
        root: &Path,
        platform: Platform,
        core: Core,
        stem: &str,
        read: Result<(), &std::io::Error>,
        card: &CardWrites,
    ) {
        self.was_read(root, platform, stem, File::Resume(core), read, card);
    }

    fn was_read(
        &self,
        root: &Path,
        platform: Platform,
        stem: &str,
        file: File,
        read: Result<(), &std::io::Error>,
        card: &CardWrites,
    ) {
        self.reads(platform, stem, file, card);
        let Err(e) = read else { return };
        let unread = Unread {
            opening: Arc::new(()),
            root: root.to_owned(),
            platform,
            stem: stem.to_owned(),
            file,
            cause: match e.kind() {
                std::io::ErrorKind::InvalidData => "copy unreadable",
                _ => "card error",
            },
        };
        let what = unread.alarm();
        eprintln!("slot: {what}: {e}");
        card.failed_as(&what, format!("{what}: {e}"));
        self.lock().unread.push(unread);
    }

    /// Takes the file off the alarm: it reads, or another took its place.
    fn reads(&self, platform: Platform, stem: &str, file: File, card: &CardWrites) {
        let it = |u: &Unread| u.platform == platform && u.stem == stem && u.file == file;
        self.let_go_unread(it, card);
    }

    fn let_go_unread(&self, which: impl Fn(&Unread) -> bool, card: &CardWrites) {
        self.lock().unread.retain(|u| {
            let goes = which(u);
            if goes {
                card.ok(&u.alarm());
            }
            !goes
        });
    }

    /// Some game was opened without its save or its resume state.
    pub fn unread(&self) -> bool {
        !self.lock().unread.is_empty()
    }

    /// Reads those again, but for the game in the slot: opened without its save, it writes none
    /// until it is opened again, whatever the card gives by now.
    pub fn read_again(&self, playing: Option<(Platform, &str)>, card: &CardWrites) {
        let all = self.lock().unread.clone();
        let out = |u: &&Unread| playing != Some((u.platform, u.stem.as_str()));
        for unread in all.iter().filter(out).filter(|u| u.over()) {
            eprintln!("slot: {}: no longer in trouble", unread.alarm());
            self.let_go_unread(|u| Arc::ptr_eq(&u.opening, &unread.opening), card);
        }
    }

    /// Something held is nowhere but in memory.
    pub fn exposed(&self) -> bool {
        let inner = self.lock();
        inner.held.iter().chain(&inner.to_copy).any(|h| !h.safe)
    }

    /// The save the game was started from, `None` when the card has none.
    pub fn saw(&self, platform: Platform, stem: &str, sav: Option<&[u8]>) {
        self.set_seen(platform, stem, sav.map(print));
    }

    /// Has the shelter hold what is held here, no more and no less.
    fn shelter(&self) {
        let mut shelter = self.shelter.lock().unwrap_or_else(|e| e.into_inner());
        let Some(shelter) = shelter.as_mut() else {
            return;
        };
        let all: Vec<_> = {
            let inner = self.lock();
            let held = inner.held.iter().map(|h| h.kept(&inner.ahead));
            held.chain(inner.to_copy.iter().map(|h| Kept {
                kind: match h.file {
                    File::Sav => Kind::Aside,
                    File::Resume(core) => Kind::AsideState(core),
                },
                ahead: Vec::new(),
                ..h.kept(&[])
            }))
            .collect()
        };
        let safe = shelter.keep(&all);
        let mut inner = self.lock();
        let Inner { held, to_copy, .. } = &mut *inner;
        for h in held.iter_mut().chain(to_copy) {
            if let Some(i) = all.iter().position(|k| Arc::ptr_eq(&k.bytes, &h.bytes)) {
                h.safe = safe[i];
            }
        }
    }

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
            over: None,
            cause: "",
            restored: false,
            safe: true,
            under: save_backup::BACKUPS,
        };
        if let Some(sav) = job.sav {
            let _one = save_backup::exclusive();
            // The game went on from the card's: the held one is not this one's past.
            let before = self.find(job.platform, &job.stem, File::Sav);
            let before = before.filter(|h| !h.outdated() || self.give_way(h, card));
            let known = before.as_ref().is_some_and(|h| *h.bytes == sav);
            let new = held(File::Sav, sav);
            let landed = match before.map_or(Ok(()), |h| h.keep_unknown()) {
                Ok(()) => {
                    self.copy_displaced(&new, card);
                    self.put(new, card)
                }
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
            Resume::Keep => {
                out.changed
                    && self.find(job.platform, &job.stem, resume).is_some()
                    && self.copy_unseen(&held(resume, Vec::new()), job.core, card)
                    && self.forget(job.platform, &job.stem, resume, card)
            }
            Resume::Missing => self.copy_unseen(&held(resume, Vec::new()), job.core, card),
            Resume::Write(state) => {
                let _one = save_backup::exclusive();
                let mut new = held(resume, state);
                let mut unseen = self.saw_state(job.platform, job.core, &job.stem);
                if let Some(before) = self.find(job.platform, &job.stem, resume) {
                    // The game went on from the held one: the card's was not seen by it.
                    let there = before.there(job.core);
                    if there == There::Sent {
                        self.give_way(&before, card);
                    }
                    unseen |= there != There::Known;
                    new.over = before.over.filter(|_| !unseen);
                }
                let kept = match unseen {
                    true => new.keep_card_state(job.core),
                    false => Ok(()),
                };
                let landed = match &kept {
                    Ok(()) => self.put(new, card).is_some(),
                    Err(e) => {
                        // It goes with the save there now, as after a refused write.
                        let seen = || self.seen(job.platform, &job.stem);
                        new.was = new.on_card().or_else(seen);
                        self.hold(new, e, card);
                        false
                    }
                };
                out.ok &= landed;
                if landed {
                    self.set_ahead(job.platform, job.core, &job.stem, false);
                }
                // One that could not be copied stays where it is.
                !landed && kept.is_ok()
            }
        };
        if stale {
            self.set_aside(&job.root, job.platform, job.core, &job.stem);
        }
        self.shelter();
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
        {
            let _one = save_backup::exclusive();
            self.copy_aside(card);
        }
        let mut waiting: Vec<_> = self
            .lock()
            .held
            .iter()
            .map(|h| (h.platform, h.stem.clone(), h.file))
            .collect();
        waiting.sort_by_key(|(_, _, file)| *file != File::Sav);
        for (platform, stem, file) in waiting {
            let _one = save_backup::exclusive();
            // Read again each time: a save that just landed changes what its resume waits for.
            let Some(held) = self.find(platform, &stem, file) else {
                continue;
            };
            if held.outdated() {
                self.give_way(&held, card);
                if let File::Resume(core) = file {
                    // One may have come with that save.
                    self.lock().unseen.push((platform, stem, core));
                }
                continue;
            }
            if file == File::Sav {
                if let Err(e) = held.keep_unknown() {
                    self.hold(held, &e, card);
                    continue;
                }
            }
            if let File::Resume(core) = file {
                let there = held.there(core);
                if there == There::Sent {
                    self.give_way(&held, card);
                    self.lock().unseen.push((platform, stem, core));
                    continue;
                }
                if there == There::Unknown {
                    if let Err(e) = held.keep_card_state(core) {
                        self.hold(held, &e, card);
                        continue;
                    }
                }
            }
            let root = held.root.clone();
            match (self.put(held, card), file) {
                (Some(_), File::Resume(core)) => self.set_ahead(platform, core, &stem, false),
                (None, File::Resume(core)) => self.set_aside(&root, platform, core, &stem),
                _ => {}
            }
        }
        self.shelter();
        self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        let inner = self.lock();
        inner.held.is_empty() && inner.to_copy.is_empty()
    }

    /// The save to start the game from rather than the card's.
    pub fn sav(&self, platform: Platform, stem: &str, card: &CardWrites) -> Option<Vec<u8>> {
        let sav = self.newest(platform, stem, File::Sav, card);
        self.shelter();
        sav
    }

    pub fn resume(
        &self,
        platform: Platform,
        core: Core,
        stem: &str,
        card: &CardWrites,
    ) -> Option<Vec<u8>> {
        let resume = self.newest(platform, stem, File::Resume(core), card);
        // With none held, the game starts from the card's, unless that one is too old.
        if resume.is_none() && !self.ahead(platform, core, stem) {
            self.saw_state(platform, core, stem);
        }
        self.shelter();
        resume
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
        self.shelter();
    }

    /// The file to name on the alarm and why it failed: one that is nowhere but in memory
    /// first, then a save the game was opened without, then a save before a resume state.
    pub fn failing(&self) -> Option<(String, &'static str)> {
        let inner = self.lock();
        let held = &inner.held;
        let saves = held.iter().rev().filter(|h| h.file == File::Sav);
        let all: Vec<_> = saves
            .chain(inner.to_copy.iter().rev())
            .chain(held.iter().rev().filter(|h| h.file != File::Sav))
            .collect();
        if let Some(h) = all.iter().find(|h| !h.safe) {
            return Some((h.file.label(&h.stem), "don't turn off"));
        }
        let unread = |sav: bool| {
            let mut last = inner.unread.iter().rev();
            last.find(|u| (u.file == File::Sav) == sav)
                .map(|u| (u.file.label(&u.stem), u.cause))
        };
        unread(true)
            .or_else(|| all.first().map(|h| (h.file.label(&h.stem), h.cause)))
            .or_else(|| unread(false))
    }

    /// Saves of the game that a loaded state replaced by its own since the last write.
    pub fn displaced(&self, platform: Platform, stem: &str, saves: Vec<Vec<u8>>) {
        let all = &mut self.lock().displaced;
        for sav in saves {
            let sav = (platform, stem.to_owned(), sav);
            if !all.contains(&sav) {
                all.push(sav);
            }
        }
    }

    /// Copies those to `Backups/before-load`, before `new` goes over the card's. One the card
    /// refuses waits with what gave way, in the shelter too.
    fn copy_displaced(&self, new: &Held, card: &CardWrites) {
        {
            let mut inner = self.lock();
            let all = std::mem::take(&mut inner.displaced);
            // The very save being written stays for the next: a rewind may have left it since.
            let goes = |(p, s, sav): &(Platform, String, Vec<u8>)| {
                *p == new.platform && *s == new.stem && !save_backup::same_save(sav, &new.bytes)
            };
            let (its, others) = all.into_iter().partition(goes);
            inner.displaced = others;
            for (_, _, sav) in its {
                if inner
                    .to_copy
                    .iter()
                    .any(|h| new.same_game(h) && *h.bytes == sav)
                {
                    continue;
                }
                inner.to_copy.push(Held {
                    bytes: Arc::new(sav),
                    under: save_backup::LOAD,
                    ..new.clone()
                });
            }
        }
        if self.owes_a_copy(new) {
            self.copy_aside(card);
        }
    }

    /// A save that `new` would replace on the card is still to be copied.
    fn owes_a_copy(&self, new: &Held) -> bool {
        let owed = |h: &Held| {
            h.under == save_backup::LOAD
                && h.same_game(new)
                && !save_backup::same_save(&h.bytes, &new.bytes)
        };
        self.lock().to_copy.iter().any(owed)
    }

    fn put(&self, mut held: Held, card: &CardWrites) -> Option<SavWrite> {
        let (root, platform, stem) = (&held.root, held.platform, &held.stem);
        let written = match held.file {
            File::Sav if self.owes_a_copy(&held) => Err(std::io::Error::other(
                "the save it replaces is not copied yet",
            )),
            File::Sav => persist::write_sav(root, platform, stem, &held.bytes),
            File::Resume(core) => persist::write_resume(root, platform, core, stem, &held.bytes)
                .map(|()| SavWrite::Same),
        };
        match written {
            Ok(w) => {
                let landed = held.file == File::Sav && !held.bytes.is_empty();
                let now = landed.then(|| print(&held.bytes));
                {
                    let all = &mut self.lock().held;
                    all.retain(|h| !h.is(platform, stem, held.file));
                    let its = |h: &&mut Held| h.platform == platform && h.stem == *stem;
                    for h in all.iter_mut().filter(its).filter(|_| landed) {
                        h.was = Some(now);
                    }
                }
                if landed {
                    self.set_seen(platform, stem, now);
                }
                card.ok(&held.file.name(platform, stem));
                if held.file != File::Sav || landed {
                    self.reads(platform, stem, held.file, card);
                }
                Some(w)
            }
            Err(e) => {
                held.was = match held.on_card() {
                    Some(now) => {
                        self.set_seen(platform, stem, now);
                        Some(now)
                    }
                    None => self.seen(platform, stem).or(held.was),
                };
                if let File::Resume(core) = held.file {
                    held.over = held.state_on_card(core).or(held.over);
                }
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
        // As safe as the one before, until the shelter has its say.
        if let Some(before) = all
            .iter()
            .find(|h| h.is(held.platform, &held.stem, held.file))
        {
            held.safe = before.safe;
        }
        all.retain(|h| !h.is(held.platform, &held.stem, held.file));
        all.push(held);
    }

    /// The card's save or resume state came from elsewhere since: what is held is not written
    /// over it, and goes to `Backups/saves`. Always false: it is not to be written.
    fn give_way(&self, held: &Held, card: &CardWrites) -> bool {
        let name = held.file.name(held.platform, &held.stem);
        eprintln!("slot: {name}: changed on the card meanwhile, held copy not written over it");
        if let (File::Resume(core), true) = (held.file, held.resent()) {
            // The card's was chosen after the save: it is not one from before it.
            self.set_ahead(held.platform, core, &held.stem, false);
        }
        self.lock().to_copy.push(held.clone());
        self.forget(held.platform, &held.stem, held.file, card);
        self.copy_aside(card);
        false
    }

    /// Copies to `Backups/saves` what gave way; one refused stays for the next time.
    fn copy_aside(&self, card: &CardWrites) {
        let waiting = self.lock().to_copy.clone();
        for held in waiting {
            let name = held.file.name(held.platform, &held.stem);
            // Not the save's own name: the game's next save landing must not clear the alarm.
            let what = format!("{}/{name}", held.under);
            // A save's stay there for good, as before; states are too big for that.
            let for_good = held.under == save_backup::BACKUPS && held.file == File::Sav;
            let stored = match held.under {
                save_backup::BACKUPS if for_good => {
                    save_backup::store(&held.root, &name, &held.bytes)
                }
                under => save_backup::store_newest(&held.root, under, &name, &held.bytes),
            };
            match stored {
                Ok(_) => {
                    if !for_good {
                        crate::backup_purge::purge(&held.root, held.under, &name);
                    }
                    card.ok(&what);
                    let mut inner = self.lock();
                    let left = &mut inner.to_copy;
                    left.retain(|h| !Arc::ptr_eq(&h.bytes, &held.bytes));
                    // The game was left with it: what it starts from now is another.
                    if held.restored && held.file == File::Sav {
                        inner.missing.push(Missing {
                            file: Some(format!("{}.sav", held.stem)),
                            cause: IN_BACKUPS,
                        });
                    }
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
            let what = format!("{}/{name}", held.under);
            card.failed_as(&what, format!("{what}: {}", held.cause));
        }
    }

    /// Before the card's resume state is set aside for a save made without it: one the game
    /// never saw is copied. Without that copy it stays there, for the next write to see to, and
    /// what was held goes to `Backups/saves` when it can: false then. `new` is of that game.
    fn copy_unseen(&self, new: &Held, core: Core, card: &CardWrites) -> bool {
        let _one = save_backup::exclusive();
        let (platform, stem) = (new.platform, &new.stem);
        let before = self.find(platform, stem, new.file);
        let marked = self.saw_state(platform, core, stem);
        let sent = before.as_ref().map(|h| h.there(core));
        if !marked && sent.is_none_or(|there| there == There::Known) {
            return true;
        }
        let Err(e) = new.keep_card_state(core) else {
            return true;
        };
        eprintln!("slot: resume: {stem}: the card's not copied, left there: {e}");
        if let Some(before) = before {
            self.give_way(&before, card);
        }
        self.set_ahead(platform, core, stem, true);
        self.lock().unseen.push((platform, stem.clone(), core));
        false
    }

    fn newest(
        &self,
        platform: Platform,
        stem: &str,
        file: File,
        card: &CardWrites,
    ) -> Option<Vec<u8>> {
        let held = self.find(platform, stem, file)?;
        let _one = save_backup::exclusive();
        if held.outdated() || held.resent() {
            self.give_way(&held, card);
            return None;
        }
        if let File::Resume(core) = file {
            if held
                .read_state(core)
                .is_ok_and(|there| there == Some(TOO_BIG))
            {
                if let Err(e) = held.keep_card_state(core) {
                    eprintln!("slot: resume: {stem}: a file too big stays there: {e}");
                }
            }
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
            // Pulled out, it says nothing of what it has: the state may be back with it.
            Ok(false) if !crate::root::saves_dir(root).is_dir() => {}
            Ok(had) => {
                if had {
                    eprintln!("slot: resume: {stem}: older than its save, set aside");
                }
                self.set_ahead(platform, core, stem, false);
                // Any there from now on came from elsewhere, were it that very one.
                let mut inner = self.lock();
                let its = |h: &&mut Held| h.is(platform, stem, File::Resume(core));
                for h in inner.held.iter_mut().filter(its) {
                    h.over = Some(None);
                }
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

    /// The card's resume state is known to the game from now on. Whether it was not.
    fn saw_state(&self, platform: Platform, core: Core, stem: &str) -> bool {
        let unseen = &mut self.lock().unseen;
        let before = unseen.len();
        unseen.retain(|(p, s, c)| !(*p == platform && s == stem && *c == core));
        unseen.len() < before
    }

    fn set_seen(&self, platform: Platform, stem: &str, sav: Option<Print>) {
        let seen = &mut self.lock().seen;
        seen.retain(|(p, s, _)| !(*p == platform && s == stem));
        seen.push((platform, stem.to_owned(), sav));
    }

    fn seen(&self, platform: Platform, stem: &str) -> Option<Option<Print>> {
        let inner = self.lock();
        let seen = inner
            .seen
            .iter()
            .find(|(p, s, _)| *p == platform && s == stem);
        seen.map(|(_, _, sav)| *sav)
    }

    fn find(&self, platform: Platform, stem: &str, file: File) -> Option<Held> {
        let inner = self.lock();
        inner
            .held
            .iter()
            .find(|h| h.is(platform, stem, file))
            .cloned()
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

#[cfg(test)]
mod tests {
    use super::*;

    const GBA: Platform = Platform::Gba;

    /// A resume state refused over `there`, the game's save on the card.
    fn refused_over(root: &Path, there: &[u8]) -> (HeldSaves, CardWrites) {
        persist::write_sav(root, GBA, "Emerald", &[1; 32]).unwrap();
        persist::write_resume(root, GBA, Core::Mgba, "Emerald", there).unwrap();
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        let one = Held {
            root: root.to_owned(),
            platform: GBA,
            stem: "Emerald".into(),
            file: File::Resume(Core::Mgba),
            bytes: Arc::new(vec![1; 64]),
            verb: "test",
            was: Some(Some(print(&[1; 32]))),
            over: Some(Some(print(there))),
            cause: "",
            restored: false,
            safe: true,
            under: save_backup::BACKUPS,
        };
        held.hold(one, &std::io::ErrorKind::StorageFull.into(), &card);
        (held, card)
    }

    fn resume(root: &Path) -> Option<Vec<u8>> {
        persist::read_resume(root, GBA, Core::Mgba, "Emerald").unwrap()
    }

    /// Nobody sent anything: the card's is only older.
    #[test]
    fn a_held_resume_state_takes_the_place_of_the_one_it_was_refused_over() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        assert!(held.retry(&card));
        assert_eq!(resume(d.path()), Some(vec![1; 64]));
        assert!(!d.path().join("Backups").exists());
    }

    /// Set aside, then the very same given back by the page: that is a choice too.
    #[test]
    fn the_old_resume_state_sent_again_is_not_written_over() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        held.set_ahead(GBA, Core::Mgba, "Emerald", true);
        held.set_aside(d.path(), GBA, Core::Mgba, "Emerald");
        assert_eq!(resume(d.path()), None);
        persist::write_resume(d.path(), GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
        assert!(held.retry(&card));
        assert_eq!(resume(d.path()), Some(vec![2; 64]));
        assert!(d.path().join("Backups/saves").is_dir());
    }

    /// A pulled card leaves an empty folder: what it had is not known, nor what it has then.
    #[test]
    fn a_card_pulled_out_says_nothing_of_its_resume_state() {
        let d = tempfile::tempdir().unwrap();
        let (held, _) = refused_over(d.path(), &[2; 64]);
        let one = held.lock().held[0].clone();
        std::fs::remove_dir_all(d.path().join("Saves")).unwrap();
        std::fs::remove_dir_all(d.path().join("States")).unwrap();
        assert_eq!(one.state_on_card(Core::Mgba), None);
        assert!(!one.resent());
    }

    /// A save and its resume state refused by a card that only read, slot turned off, then
    /// another resume state put there.
    fn sheltered(place: &Place, root: &Path, over: Option<Option<Print>>) {
        refused_over(root, &[2; 64]);
        // The card only read: neither landed, nor was the old state set aside.
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(place, root, &card);
        let kept = |kind, bytes: Vec<u8>, ahead, over| Kept {
            kind,
            platform: GBA,
            stem: "Emerald".into(),
            was: Some(Some(print(&[1; 32]))),
            ahead,
            over,
            bytes: Arc::new(bytes),
        };
        {
            let mut shelter = held.shelter.lock().unwrap();
            shelter.as_mut().unwrap().keep(&[
                kept(Kind::Sav, vec![3; 32], vec![Core::Mgba], None),
                kept(Kind::Resume(Core::Mgba), vec![3; 64], Vec::new(), over),
            ]);
        }
        persist::write_resume(root, GBA, Core::Mgba, "Emerald", &[4; 64]).unwrap();
    }

    /// The card's own, renamed nowhere, must be compared before it is set aside at the start.
    #[test]
    fn a_resume_state_put_there_while_off_is_not_set_aside() {
        let d = tempfile::tempdir().unwrap();
        let place = Place::sound(d.path().join("own"));
        let root = d.path().join("card");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        sheltered(&place, &root, Some(Some(print(&[2; 64]))));
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(&place, &root, &card);
        assert!(held.is_empty());
        assert_eq!(resume(&root), Some(vec![4; 64]));
        assert!(!held.ahead(GBA, Core::Mgba, "Emerald"));
        assert!(root.join("Backups/saves").is_dir());
    }

    /// Never read: it would fill the memory, then the card.
    #[test]
    fn a_file_no_core_makes_is_only_moved() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        held.lock().held[0].over = None;
        let name = File::Resume(Core::Mgba).name(GBA, "Emerald");
        let big = std::fs::File::create(d.path().join(&name)).unwrap();
        big.set_len(STATE_MAX + 1).unwrap();
        drop(big);
        assert!(held.retry(&card));
        assert_eq!(resume(d.path()), Some(vec![1; 64]));
        let there = save_backup::copies(d.path(), save_backup::BACKUPS, &name).0;
        let sizes: Vec<_> = there
            .iter()
            .map(|c| std::fs::metadata(&c.path).unwrap().len())
            .collect();
        assert_eq!(sizes, [STATE_MAX + 1]);
    }

    /// Both folders gone with the card: that its state was there is not forgotten.
    #[test]
    fn a_card_pulled_out_has_nothing_set_aside() {
        let d = tempfile::tempdir().unwrap();
        let (held, _) = refused_over(d.path(), &[2; 64]);
        held.lock().held[0].over = None;
        std::fs::remove_dir_all(d.path().join("Saves")).unwrap();
        std::fs::remove_dir_all(d.path().join("States")).unwrap();
        held.set_ahead(GBA, Core::Mgba, "Emerald", true);
        held.set_aside(d.path(), GBA, Core::Mgba, "Emerald");
        assert!(held.ahead(GBA, Core::Mgba, "Emerald"));
        assert_eq!(held.lock().held[0].over, None);
    }

    /// The very same start with nothing known of the card's: copied, not set aside.
    #[test]
    fn a_resume_state_of_unknown_age_is_copied_at_the_start() {
        let d = tempfile::tempdir().unwrap();
        let place = Place::sound(d.path().join("own"));
        let root = d.path().join("card");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        sheltered(&place, &root, None);
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(&place, &root, &card);
        assert!(held.is_empty());
        assert_eq!(resume(&root), Some(vec![3; 64]));
        let name = File::Resume(Core::Mgba).name(GBA, "Emerald");
        let there = save_backup::copies(&root, save_backup::BACKUPS, &name).0;
        assert_eq!(std::fs::read(&there[0].path).unwrap(), vec![4; 64]);
    }

    /// What the running game writes: its save, and its resume state when it is time.
    fn job(root: &Path, sav: u8, resume: Resume) -> Job {
        Job {
            root: root.to_owned(),
            platform: GBA,
            core: Core::Mgba,
            stem: "Emerald".into(),
            sav: Some(vec![sav; 32]),
            resume,
            verb: "test",
        }
    }

    fn state_path(root: &Path) -> PathBuf {
        root.join(File::Resume(Core::Mgba).name(GBA, "Emerald"))
    }

    fn send(root: &Path, state: u8) {
        persist::write_resume(root, GBA, Core::Mgba, "Emerald", &[state; 64]).unwrap();
    }

    fn send_big(root: &Path, len: u64) {
        let big = std::fs::File::create(state_path(root)).unwrap();
        big.set_len(len).unwrap();
    }

    /// How long the copies of the resume state in `Backups/saves` are, and how each begins.
    fn resumes_kept(root: &Path) -> Vec<(u64, u8)> {
        use std::io::Read;
        let name = File::Resume(Core::Mgba).name(GBA, "Emerald");
        let there = save_backup::copies(root, save_backup::BACKUPS, &name).0;
        let read = |c: &save_backup::Copy| {
            let mut file = std::fs::File::open(&c.path).unwrap();
            let mut first = [0];
            file.read_exact(&mut first).unwrap();
            (file.metadata().unwrap().len(), first[0])
        };
        there.iter().map(read).collect()
    }

    /// The game runs from the held state (1) while the page sends a save, then a state (4).
    #[test]
    fn a_save_and_a_resume_state_sent_together_do_not_cost_the_state() {
        for over in [Some(Some(print(&[2; 64]))), None] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            held.lock().held[0].over = over;
            persist::write_sav(d.path(), GBA, "Emerald", &[9; 32]).unwrap();
            send(d.path(), 4);
            assert!(held.retry(&card));
            assert_eq!(resume(d.path()), Some(vec![4; 64]));
            held.write(job(d.path(), 1, Resume::Write(vec![3; 64])), &card);
            assert_eq!(resume(d.path()), Some(vec![3; 64]));
            let kept = resumes_kept(d.path());
            assert!(kept.contains(&(64, 4)), "over {over:?}: {kept:?}");
            assert!(kept.contains(&(64, 1)), "over {over:?}: {kept:?}");
        }
    }

    /// A save made in the game, its resume state for later: the card's (4) was seen by nobody.
    #[test]
    fn a_save_made_in_the_game_does_not_cost_the_state_sent() {
        for over in [Some(Some(print(&[2; 64]))), None] {
            for later in [Resume::Keep, Resume::Missing] {
                let missing = matches!(later, Resume::Missing);
                let d = tempfile::tempdir().unwrap();
                let (held, card) = refused_over(d.path(), &[2; 64]);
                held.lock().held[0].over = over;
                send(d.path(), 4);
                held.write(job(d.path(), 5, later), &card);
                let kept = resumes_kept(d.path());
                assert!(
                    kept.contains(&(64, 4)),
                    "over {over:?}, missing {missing}: {kept:?}"
                );
            }
        }
    }

    /// The same with no room for a copy: all waits, and nothing old comes back over the save.
    #[test]
    fn a_save_made_in_the_game_leaves_the_state_sent_until_it_is_copied() {
        for launched in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            held.lock().held[0].over = None;
            send(d.path(), 4);
            std::fs::write(d.path().join("Backups"), b"").unwrap();
            held.write(job(d.path(), 5, Resume::Keep), &card);
            assert_eq!(resume(d.path()), Some(vec![4; 64]), "gone from its place");
            assert!(!held.is_empty(), "let go of without a copy");
            if launched {
                let from = held.resume(GBA, Core::Mgba, "Emerald", &card);
                assert_eq!(from, None, "older than the save");
            }
            assert!(held.ahead(GBA, Core::Mgba, "Emerald"));
            std::fs::remove_file(d.path().join("Backups")).unwrap();
            assert!(held.retry(&card));
            assert_eq!(resume(d.path()), Some(vec![4; 64]), "undone by an old one");
            held.write(job(d.path(), 5, Resume::Write(vec![3; 64])), &card);
            assert_eq!(resume(d.path()), Some(vec![3; 64]));
            let kept = resumes_kept(d.path());
            assert!(
                kept.contains(&(64, 4)) && kept.contains(&(64, 1)),
                "{kept:?}"
            );
        }
    }

    /// Makes the file one that is there and does not read, while what this gives is held.
    #[cfg(windows)]
    fn unreadable(path: &Path) -> std::fs::File {
        let file = std::fs::File::options().read(true).write(true).open(path);
        let file = file.unwrap();
        file.lock().unwrap();
        file
    }

    #[cfg(unix)]
    fn unreadable(path: &Path) -> std::fs::File {
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::File::open(path).unwrap();
        file.set_permissions(std::fs::Permissions::from_mode(0o000))
            .unwrap();
        file
    }

    /// Sent (4), then on a part of the card that no longer reads.
    #[test]
    fn a_resume_state_that_does_not_read_is_moved_before_it_is_replaced() {
        for write in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            send(d.path(), 4);
            let guard = unreadable(&state_path(d.path()));
            assert!(std::fs::read(state_path(d.path())).is_err(), "it reads");
            let last = match write {
                true => {
                    held.write(job(d.path(), 1, Resume::Write(vec![3; 64])), &card);
                    3
                }
                false => {
                    held.retry(&card);
                    1
                }
            };
            drop(guard);
            assert_eq!(resume(d.path()), Some(vec![last; 64]));
            let name = File::Resume(Core::Mgba).name(GBA, "Emerald");
            let there = save_backup::copies(d.path(), save_backup::BACKUPS, &name).0;
            assert_eq!(there.len(), 1, "write {write}: replaced with no copy");
        }
    }

    /// There when the state was refused, then another as big: one looks like the other.
    #[test]
    fn a_big_file_is_moved_even_when_one_was_there_before() {
        for write in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            held.lock().held[0].over = Some(Some(TOO_BIG));
            send_big(d.path(), STATE_MAX + 2);
            match write {
                true => {
                    held.write(job(d.path(), 1, Resume::Write(vec![3; 64])), &card);
                }
                false => assert!(held.retry(&card)),
            }
            let last = if write { 3 } else { 1 };
            assert_eq!(resume(d.path()), Some(vec![last; 64]));
            assert_eq!(
                resumes_kept(d.path()),
                [(STATE_MAX + 2, 0)],
                "write {write}"
            );
        }
    }

    /// It is no core's state: the held one stays the one to start from, and lands.
    #[test]
    fn a_big_file_sent_meanwhile_does_not_win() {
        for launched in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            send_big(d.path(), STATE_MAX + 1);
            if launched {
                let from = held.resume(GBA, Core::Mgba, "Emerald", &card);
                assert_eq!(from, Some(vec![1; 64]), "the big file won");
            }
            assert!(held.retry(&card));
            assert_eq!(std::fs::metadata(state_path(d.path())).unwrap().len(), 64);
            assert_eq!(resumes_kept(d.path()), [(STATE_MAX + 1, 0)]);
        }
    }
}
