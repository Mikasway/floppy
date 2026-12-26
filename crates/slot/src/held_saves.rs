//! Saves and resume states the card would not take: kept in memory and off the card
//! ([`crate::save_shelter`]), tried again, and read back if the game is put in again first. Each
//! is known by its file, so another game's save landing never hides one that did not. What
//! another console, a computer or the web page put on the card meanwhile wins over what is held.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use slot_store::{clean_label, write_slot_state, Core, Platform, SlotState, StateRing};

use crate::card_here::{Away, Here};
use crate::card_log::CardWrites;
use crate::core_file::CoreFile;
use crate::failing_names::Named;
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
    /// The one a core keeps by itself.
    Own(CoreFile),
    /// The resume state of one core.
    Resume(Core),
}

impl File {
    /// What a game on `core` saves while it runs. Nestopia only does for a cartridge.
    fn save_of(core: Core) -> File {
        match core {
            Core::Fbneo => File::Own(CoreFile::Romset),
            _ => File::Sav,
        }
    }

    fn is_save(self) -> bool {
        matches!(self, File::Sav | File::Own(_))
    }

    /// The save this file goes by. A resume state never went by a save of a core's own: one an
    /// older slot kept, or that goes back to one, must not look outdated.
    fn save(self) -> File {
        match self {
            File::Own(_) => self,
            _ => File::Sav,
        }
    }

    /// As the alarm names it.
    fn label(self, stem: &str) -> String {
        let ext = match self {
            File::Sav => "sav",
            File::Own(file) => file.end(),
            File::Resume(_) => "state",
        };
        format!("{}.{ext}", clean_label(stem))
    }

    /// From the root of the card.
    fn name(self, platform: Platform, stem: &str) -> String {
        match self {
            File::Sav => persist::sav_name(platform, stem),
            File::Own(file) => file.name(stem),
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
    /// The card it is for, the one in when slot started, if that is known.
    here: Option<Here>,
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

    /// An error when its card is not there: nothing of what is counts, nor is written over.
    fn card_in(&self) -> std::io::Result<()> {
        card_in(self.here.as_ref())
    }

    fn gone(&self) -> bool {
        self.card_in().is_err()
    }

    /// A card pulled out leaves an empty folder: what is not there was not taken away.
    fn pulled_out(&self) -> bool {
        self.gone() || !crate::root::saves_dir(&self.root).is_dir()
    }

    fn read_save(&self) -> std::io::Result<Option<Vec<u8>>> {
        match self.file.save() {
            File::Own(file) => persist::read_core_file(&self.root, file, &self.stem),
            _ => persist::read_sav(&self.root, self.platform, &self.stem),
        }
    }

    /// The card's save, `None` when nothing can be said of it.
    fn on_card(&self) -> Option<Option<Print>> {
        if self.gone() {
            return None;
        }
        let there = self.read_save().ok()?;
        if there.is_none() && self.pulled_out() {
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
        save_backup::keep(&self.root, save_backup::BACKUPS, &name).map(|_| ())
    }

    /// The card's resume state of `core`, `None` when nothing can be said of it, as for
    /// [`Self::on_card`].
    fn state_on_card(&self, core: Core) -> Option<Option<Print>> {
        let there = self.read_state(core).ok()?;
        if there.is_none() && self.pulled_out() {
            return None;
        }
        Some(there)
    }

    /// Never all in memory: anything may have been put there.
    fn read_state(&self, core: Core) -> std::io::Result<Option<Print>> {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        self.card_in()?;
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
            (Ok(None), _) if self.pulled_out() => There::Unknown,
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

    /// Copies the card's resume state, for this one to take its place. An error when the card
    /// is out: nothing says it has none.
    fn keep_card_state(&self, core: Core) -> std::io::Result<()> {
        #[cfg(test)]
        assert!(!tests::CUT.get(), "the power went");
        let name = File::Resume(core).name(self.platform, &self.stem);
        let none = || match self.pulled_out() {
            true => Err(std::io::Error::other("the card has no saves folder")),
            false => Ok(()),
        };
        self.card_in()?;
        match self.read_state(core) {
            Ok(None) => none(),
            // Nothing to read, nor room to find.
            Ok(Some(TOO_BIG)) => save_backup::move_away(&self.root, &name).map(|_| ()),
            Ok(Some(there)) if there == print(&self.bytes) => Ok(()),
            Ok(Some(_)) => {
                save_backup::keep_and_check(&self.root, save_backup::BACKUPS, &name)?;
                crate::backup_purge::purge(&self.root, save_backup::BACKUPS, &name);
                Ok(())
            }
            Err(e) => match std::fs::metadata(self.root.join(&name)) {
                Ok(there) if there.is_file() => {
                    save_backup::move_away(&self.root, &name).map(|_| ())
                }
                Ok(_) => Ok(()),
                Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => none(),
                Err(_) => Err(e),
            },
        }
    }

    fn kept(&self, ahead: &[(Platform, String, Core)]) -> Kept {
        let mine = |(p, s, _): &&(Platform, String, Core)| {
            self.file.is_save() && *p == self.platform && *s == self.stem
        };
        Kept {
            kind: match self.file {
                File::Sav => Kind::Sav,
                File::Own(file) => Kind::Own(file),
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
        other && !(self.file.is_save() && now == Some(print(&self.bytes)))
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
    /// Resume states on the card that no game started from: put there meanwhile, or not read.
    /// Each stays here, and in the shelter, until it is copied or a game does start from it.
    unseen: Vec<(Platform, String, Core)>,
    /// The game last put in, when it is to start from the card's resume state.
    starting: Option<(Platform, String, Core)>,
    /// Saves a loaded state replaced, for the next write to see to before it goes over the
    /// card's.
    displaced: Vec<(Platform, String, Vec<u8>)>,
    /// The save each game last had on the card, for when it can no longer be read.
    seen: Vec<(Platform, String, File, Option<Print>)>,
    /// Saves of an earlier run that do not come back.
    missing: Vec<Missing>,
    /// Those that were said, for the shelter to let go too.
    heard: Vec<Missing>,
    unread: Vec<Unread>,
}

impl Inner {
    fn seen(&self, platform: Platform, stem: &str, file: File) -> Option<Option<Print>> {
        let its = |(p, s, f, _): &&(Platform, String, File, Option<Print>)| {
            *p == platform && s == stem && *f == file
        };
        self.seen.iter().find(its).map(|(_, _, _, sav)| *sav)
    }
}

/// A file on the card a game was opened without: nothing of it can be read.
#[derive(Clone)]
struct Unread {
    /// Which opening it was: a later one of the same game may have gone wrong again.
    opening: Arc<()>,
    root: PathBuf,
    /// The card in when slot started, if that is known.
    here: Option<Here>,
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
        if self.here.as_ref().is_some_and(Here::gone) {
            return false;
        }
        let read = match self.file {
            File::Sav => persist::read_sav(&self.root, self.platform, &self.stem),
            File::Own(file) => persist::read_core_file(&self.root, file, &self.stem),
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
    here: Mutex<Option<Here>>,
}

impl HeldSaves {
    /// Takes back what an earlier run could not write to this card, and tries it again. Before
    /// any game is opened.
    pub fn open_shelter(&self, place: &Place, root: &Path, card: &CardWrites) {
        let (shelter, opened) = Shelter::open(place, root);
        if opened.here.is_none() {
            eprintln!("slot: no card seen at the start: one pulled out later will not be noticed");
        }
        *self.here.lock().unwrap_or_else(|e| e.into_inner()) = opened.here;
        *self.shelter.lock().unwrap_or_else(|e| e.into_inner()) = Some(shelter);
        let ahead: Vec<_> = opened
            .kept
            .into_iter()
            .flat_map(|kept| self.take_back(kept, root))
            .collect();
        // All of them before any is seen to: the shelter forgets what is not said here.
        for (platform, stem, core) in &ahead {
            self.set_ahead(*platform, *core, stem, true);
        }
        // Once all are back: a resume state may say that the card's is newer than it.
        for (platform, stem, core) in ahead {
            self.set_ahead(platform, core, &stem, true);
            let goes = match self.find(platform, &stem, File::Resume(core)) {
                // Nor when nothing says which came first: it is copied then.
                Some(h) => h.over.is_some() && h.there(core) == There::Known,
                // It may have been put there while slot was off.
                None => {
                    self.mark_unseen(platform, core, &stem);
                    self.copy_unseen(&self.blank(root, platform, &stem, core), core, card)
                }
            };
            if goes {
                self.set_aside(root, platform, core, &stem);
            }
        }
        self.lock().missing = opened.missing;
        self.retry(card);
        self.name_the_card();
    }

    /// Once the card has what waited for it, as far as it takes it.
    fn name_the_card(&self) {
        let here = {
            let mut shelter = self.shelter.lock().unwrap_or_else(|e| e.into_inner());
            shelter.as_mut().and_then(Shelter::name_the_card)
        };
        let Some(here) = here else {
            return;
        };
        {
            let mut inner = self.lock();
            let Inner { held, to_copy, .. } = &mut *inner;
            for h in held.iter_mut().chain(to_copy) {
                h.here = Some(here.clone());
            }
        }
        *self.here.lock().unwrap_or_else(|e| e.into_inner()) = Some(here);
        self.shelter();
    }

    /// The resume states on the card that are older than what is taken back.
    fn take_back(&self, kept: Kept, root: &Path) -> Vec<(Platform, String, Core)> {
        let held = Held {
            root: root.to_owned(),
            here: self.here(),
            platform: kept.platform,
            stem: kept.stem,
            file: match kept.kind {
                Kind::Resume(core) | Kind::AsideState(core) | Kind::Unseen(core) => {
                    File::Resume(core)
                }
                Kind::Sav | Kind::Aside => File::Sav,
                Kind::Own(file) | Kind::AsideOwn(file) => File::Own(file),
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
        if matches!(kept.kind, Kind::Aside | Kind::AsideOwn(_) | Kind::AsideState(_)) {
            self.lock().to_copy.push(held);
            return Vec::new();
        }
        let outdated = held.outdated();
        let (platform, stem) = (held.platform, held.stem.clone());
        let ahead = kept.ahead.into_iter().filter(|_| !outdated);
        let ahead: Vec<_> = ahead.map(|core| (platform, stem.clone(), core)).collect();
        // What the next save goes on from, should the card still not be read by then.
        if let Some(was) = held.was {
            self.set_seen(platform, &stem, held.file.save(), was);
        }
        match kept.kind {
            Kind::Unseen(core) => self.mark_unseen(platform, core, &stem),
            _ => self.lock().held.push(held),
        }
        ahead
    }

    /// A save of an earlier run that does not come back, one at a time: the next after
    /// [`Self::let_go_missing`].
    pub fn missing(&self) -> Option<Missing> {
        self.lock().missing.first().cloned()
    }

    pub fn let_go_missing(&self) {
        {
            let mut inner = self.lock();
            if inner.missing.is_empty() {
                return;
            }
            let said = inner.missing.remove(0);
            inner.heard.push(said);
        }
        // Asked on the thread that draws: with a save being written, that write sees to it.
        if let Ok(mut shelter) = self.shelter.try_lock() {
            self.tell_heard(shelter.as_mut());
        }
    }

    fn tell_heard(&self, shelter: Option<&mut Shelter>) {
        let heard = std::mem::take(&mut self.lock().heard);
        if let Some(shelter) = shelter {
            heard.iter().for_each(|missing| shelter.heard(missing));
        }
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

    /// [`Self::read_sav`] for a file a core keeps by itself.
    pub fn read_core_file(
        &self,
        root: &Path,
        file: CoreFile,
        stem: &str,
        read: Result<(), &std::io::Error>,
        card: &CardWrites,
    ) {
        self.was_read(root, file.platform(), stem, File::Own(file), read, card);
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
        let Err(e) = read else {
            if let File::Resume(core) = file {
                let from = self.lock().starting.take();
                if from.is_some_and(|(p, s, c)| (p, s.as_str(), c) == (platform, stem, core)) {
                    self.saw_state(platform, core, stem);
                    self.shelter();
                }
            }
            return;
        };
        let unread = Unread {
            opening: Arc::new(()),
            root: root.to_owned(),
            here: self.here(),
            platform,
            stem: stem.to_owned(),
            file,
            cause: match e.kind() {
                std::io::ErrorKind::InvalidData => "copy unreadable",
                _ => away(e).map_or("card error", Away::cause),
            },
        };
        if let File::Resume(core) = file {
            self.mark_unseen(platform, core, stem);
            self.shelter();
        }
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
        self.set_seen(platform, stem, File::Sav, sav.map(print));
    }

    /// [`Self::saw`] for a file a core keeps by itself.
    pub fn saw_core_file(&self, file: CoreFile, stem: &str, sav: Option<&[u8]>) {
        self.set_seen(file.platform(), stem, File::Own(file), sav.map(print));
    }

    /// Has the shelter hold what is held here, no more and no less.
    fn shelter(&self) {
        let mut shelter = self.shelter.lock().unwrap_or_else(|e| e.into_inner());
        let Some(shelter) = shelter.as_mut() else {
            return;
        };
        self.tell_heard(Some(shelter));
        let all: Vec<_> = {
            let inner = self.lock();
            shelter.no_longer_ahead(&inner.ahead);
            let held = inner.held.iter().map(|h| h.kept(&inner.ahead));
            held.chain(inner.to_copy.iter().map(|h| Kept {
                kind: match h.file {
                    File::Sav => Kind::Aside,
                    File::Own(file) => Kind::AsideOwn(file),
                    File::Resume(core) => Kind::AsideState(core),
                },
                ahead: Vec::new(),
                ..h.kept(&[])
            }))
            .chain(inner.unseen.iter().map(|it| Kept {
                kind: Kind::Unseen(it.2),
                platform: it.0,
                stem: it.1.clone(),
                was: inner.seen(it.0, &it.1, File::Sav),
                ahead: Vec::from_iter(inner.ahead.contains(it).then_some(it.2)),
                over: None,
                bytes: Arc::default(),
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
        self.write_when(job, None, card)
    }

    /// Writes only the save, `file`, that a core made as it closed: the resume state written just before
    /// has it already.
    pub fn write_closed(&self, file: CoreFile, job: Job, card: &CardWrites) -> Written {
        self.write_when(job, Some(file), card)
    }

    fn write_when(&self, job: Job, closed: Option<CoreFile>, card: &CardWrites) -> Written {
        let mut out = Written {
            ok: true,
            changed: false,
        };
        let here = self.here();
        let held = |file, bytes| Held {
            root: job.root.clone(),
            here: here.clone(),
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
        let save = closed.map_or_else(|| File::save_of(job.core), File::Own);
        if let Some(sav) = job.sav {
            let _one = save_backup::exclusive();
            // The game went on from the card's: the held one is not this one's past.
            let before = self.find(job.platform, &job.stem, save);
            let before = before.filter(|h| !h.outdated() || self.give_way(h, card));
            let known = before.as_ref().is_some_and(|h| *h.bytes == sav);
            let new = held(save, sav);
            let kept = match &before {
                Some(h) => h.keep_unknown(),
                None => Ok(()),
            };
            let kept = kept.and_then(|()| {
                self.copy_displaced(&new, card);
                self.keep_unseen(&new, before.as_ref())
            });
            let landed = match kept {
                Ok(()) => self.put(new, card),
                Err(e) => {
                    self.hold(new, &e, card);
                    None
                }
            };
            out.ok = landed.is_some();
            out.changed = !known && landed != Some(SavWrite::Same);
        }
        if closed.is_some() {
            self.shelter();
            return out;
        }
        if out.changed {
            self.set_ahead(job.platform, job.core, &job.stem, true);
            if self.unseen(job.platform, job.core, &job.stem) {
                // Known to be older than the save, were the power to go while it is copied.
                self.shelter();
            }
        }
        let resume = File::Resume(job.core);
        let stale = match job.resume {
            // One held from before this save would undo it.
            Resume::Keep => {
                out.changed
                    && self.find(job.platform, &job.stem, resume).is_some()
                    && self.copy_unseen(&held(resume, Vec::new()), job.core, card)
                    && {
                        self.forget(job.platform, &job.stem, resume, card);
                        true
                    }
            }
            Resume::Missing => self.copy_unseen(&held(resume, Vec::new()), job.core, card),
            Resume::Write(state) => {
                let _one = save_backup::exclusive();
                let mut new = held(resume, state);
                let mut unseen = self.unseen(job.platform, job.core, &job.stem);
                if let Some(before) = self.find(job.platform, &job.stem, resume) {
                    // The game went on from the held one: the card's was not seen by it.
                    let there = before.there(job.core);
                    if there != There::Known {
                        let ahead = self.ahead(job.platform, job.core, &job.stem);
                        if there == There::Sent {
                            self.make_way(&before, card);
                        }
                        self.set_ahead(job.platform, job.core, &job.stem, ahead);
                        self.mark_unseen(job.platform, job.core, &job.stem);
                        // Before the copies, were the power to go meanwhile.
                        self.shelter();
                        self.copy_aside(card);
                        unseen = true;
                    }
                    new.over = before.over.filter(|_| !unseen);
                }
                let kept = match unseen {
                    true => new.keep_card_state(job.core),
                    false => Ok(()),
                };
                match kept.is_ok() {
                    true => self.saw_state(job.platform, job.core, &job.stem),
                    false => self.mark_unseen(job.platform, job.core, &job.stem),
                }
                let landed = match &kept {
                    Ok(()) => self.put(new, card).is_some(),
                    Err(e) => {
                        // It goes with the save there now, as after a refused write.
                        let seen = || self.seen(job.platform, &job.stem, File::Sav);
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
        let written = card_in(self.here().as_ref()).and_then(|()| write_slot_state(&root, &slot));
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
        waiting.sort_by_key(|(_, _, file)| !file.is_save());
        for (platform, stem, file) in waiting {
            let _one = save_backup::exclusive();
            // Read again each time: a save that just landed changes what its resume waits for.
            let Some(held) = self.find(platform, &stem, file) else {
                continue;
            };
            if held.outdated() {
                self.give_way(&held, card);
                continue;
            }
            if file.is_save() {
                if let Err(e) = held.keep_unknown() {
                    self.hold(held, &e, card);
                    continue;
                }
            }
            if let File::Resume(core) = file {
                let there = held.there(core);
                if there == There::Sent {
                    self.give_way(&held, card);
                    continue;
                }
                if there == There::Unknown || self.unseen(platform, core, &stem) {
                    if let Err(e) = held.keep_card_state(core) {
                        self.hold(held, &e, card);
                        continue;
                    }
                    self.saw_state(platform, core, &stem);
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

    /// [`Self::sav`] for a file a core keeps by itself.
    pub fn core_file(&self, file: CoreFile, stem: &str, card: &CardWrites) -> Option<Vec<u8>> {
        let sav = self.newest(file.platform(), stem, File::Own(file), card);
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
        // With none held, the game starts from the card's, unless that one is too old. Seen once
        // it is read: the card may be out, or the game started afresh.
        let from_card = resume.is_none() && !self.ahead(platform, core, stem);
        self.lock().starting = from_card.then(|| (platform, stem.to_owned(), core));
        if from_card && self.here().is_some_and(|here| here.gone()) {
            // It will read as none.
            self.mark_unseen(platform, core, stem);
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

    /// The core did not take the resume state it was given: one still on the card was seen by
    /// no game, whatever was read of it.
    pub fn refused_resume(&self, root: &Path, platform: Platform, core: Core, stem: &str) {
        let name = File::Resume(core).name(platform, stem);
        if root.join(name).try_exists().unwrap_or(true) {
            self.mark_unseen(platform, core, stem);
        }
    }

    /// Moves aside the card's resume state that `core` refused, or that a link leaves behind.
    /// Where it went.
    pub fn retire_resume(
        &self,
        root: &Path,
        platform: Platform,
        core: Core,
        stem: &str,
        stamp: &str,
    ) -> std::io::Result<Option<PathBuf>> {
        self.card_in()?;
        StateRing::new(root, platform, core, stem).retire_resume(stamp)
    }

    /// No card where the one slot started with was. Which one is in is not looked at: that reads
    /// the card, and a bad one takes its time.
    pub fn card_out(&self) -> bool {
        self.here().is_some_and(|here| here.out())
    }

    /// An error when the card is not the one slot started with. For what is written beside the
    /// saves, and before a game starts from what is there: it would be taken for that card's.
    pub fn card_in(&self) -> std::io::Result<()> {
        card_in(self.here().as_ref())
    }

    /// The first of [`Self::all_failing`].
    pub fn failing(&self) -> Option<Named> {
        self.all_failing().into_iter().next()
    }

    /// The files to name on the alarm and why each failed: only those that are nowhere but in
    /// memory while there are any. Then the saves games were opened without, the other saves,
    /// and the resume states.
    pub fn all_failing(&self) -> Vec<Named> {
        let inner = self.lock();
        let held = &inner.held;
        let saves = held.iter().rev().filter(|h| h.file.is_save());
        let all: Vec<_> = saves
            .chain(inner.to_copy.iter().rev())
            .chain(held.iter().rev().filter(|h| !h.file.is_save()))
            .collect();
        let exposed = all.iter().filter(|h| !h.safe);
        let mut named: Vec<Named> = exposed
            .map(|h| (h.file.label(&h.stem), "don't turn off"))
            .collect();
        if named.is_empty() {
            let unread = |sav: bool| {
                let its = inner.unread.iter().rev().filter(move |u| u.file.is_save() == sav);
                its.map(|u| (u.file.label(&u.stem), u.cause))
            };
            let held = all.iter().map(|h| (h.file.label(&h.stem), h.cause));
            named = unread(true).chain(held).chain(unread(false)).collect();
        }
        // One name for the same game on two consoles, or for its states on two cores.
        let mut said = std::collections::HashSet::new();
        named.retain(|(file, _)| said.insert(file.clone()));
        named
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
        let written = held.card_in().and_then(|()| match held.file {
            File::Sav if self.owes_a_copy(&held) => Err(std::io::Error::other(
                "the save it replaces is not copied yet",
            )),
            File::Sav => persist::write_sav(root, platform, stem, &held.bytes),
            File::Own(file) => persist::write_core_file(root, file, stem, &held.bytes),
            File::Resume(core) => persist::write_resume(root, platform, core, stem, &held.bytes)
                .map(|()| SavWrite::Same),
        });
        match written {
            Ok(w) => {
                let landed = held.file.is_save() && !held.bytes.is_empty();
                let now = landed.then(|| print(&held.bytes));
                {
                    let all = &mut self.lock().held;
                    all.retain(|h| !h.is(platform, stem, held.file));
                    let its = |h: &&mut Held| {
                        h.platform == platform && h.stem == *stem && h.file.save() == held.file
                    };
                    for h in all.iter_mut().filter(its).filter(|_| landed) {
                        h.was = Some(now);
                    }
                }
                if landed {
                    self.set_seen(platform, stem, held.file, now);
                }
                card.ok(&held.file.name(platform, stem));
                if !held.file.is_save() || landed {
                    self.reads(platform, stem, held.file, card);
                }
                Some(w)
            }
            Err(e) => {
                held.was = match held.on_card() {
                    Some(now) => {
                        self.set_seen(platform, stem, held.file.save(), now);
                        Some(now)
                    }
                    None => self.seen(platform, stem, held.file.save()).or(held.was),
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
        self.make_way(held, card);
        self.copy_aside(card);
        false
    }

    /// [`Self::give_way`], the copy still to be made.
    fn make_way(&self, held: &Held, card: &CardWrites) {
        let name = held.file.name(held.platform, &held.stem);
        eprintln!("slot: {name}: changed on the card meanwhile, held copy not written over it");
        if let (File::Resume(core), true) = (held.file, held.resent()) {
            // The card's was chosen after the save: it is not one from before it.
            self.set_ahead(held.platform, core, &held.stem, false);
        }
        // One may have come with a save, or be on its way.
        let its = |core: &Core| match held.file {
            File::Resume(its) => *core == its,
            File::Sav => core.runs(held.platform),
            File::Own(file) => *core == file.core(),
        };
        for core in Core::ALL.into_iter().filter(its) {
            self.mark_unseen(held.platform, core, &held.stem);
        }
        self.lock().to_copy.push(held.clone());
        self.forget(held.platform, &held.stem, held.file, card);
    }

    /// Copies to `Backups/saves` what gave way; one refused stays for the next time.
    fn copy_aside(&self, card: &CardWrites) {
        let waiting = self.lock().to_copy.clone();
        for held in waiting {
            let name = held.file.name(held.platform, &held.stem);
            // Not the save's own name: the game's next save landing must not clear the alarm.
            let what = format!("{}/{name}", held.under);
            // A save's stay there for good, as before; states are too big for that.
            let for_good = held.under == save_backup::BACKUPS && held.file.is_save();
            let stored = held.card_in().and_then(|()| match held.under {
                save_backup::BACKUPS if for_good => {
                    save_backup::store(&held.root, &name, &held.bytes)
                }
                under => save_backup::store_newest(&held.root, under, &name, &held.bytes),
            });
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
                    if held.restored && held.file.is_save() {
                        let end = match held.file {
                            File::Own(file) => file.end(),
                            _ => "sav",
                        };
                        inner.missing.push(Missing {
                            file: Some(format!("{}.{end}", held.stem)),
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
    /// never saw is copied, and what was held goes to `Backups/saves` when it can. False without
    /// that copy: it stays there, for the next write to see to. `new` is of that game.
    fn copy_unseen(&self, new: &Held, core: Core, card: &CardWrites) -> bool {
        let _one = save_backup::exclusive();
        let (platform, stem) = (new.platform, &new.stem);
        let before = self.find(platform, stem, new.file);
        let there = before.as_ref().map_or(There::Known, |h| h.there(core));
        if !self.unseen(platform, core, stem) && there == There::Known {
            return true;
        }
        let ahead = self.ahead(platform, core, stem);
        // Older than the save, or the card's was chosen after it.
        if let Some(before) = before.filter(|_| ahead || there == There::Sent) {
            self.make_way(&before, card);
        }
        self.set_ahead(platform, core, stem, ahead);
        self.mark_unseen(platform, core, stem);
        // Before the copies, were the power to go meanwhile.
        self.shelter();
        self.copy_aside(card);
        if let Err(e) = new.keep_card_state(core) {
            eprintln!("slot: resume: {stem}: the card's not copied, left there: {e}");
            return false;
        }
        self.saw_state(platform, core, stem);
        true
    }

    /// Copies the card's save before `new` goes over it, when no game started from it nor wrote
    /// it: a computer or another console put it there with the game on.
    fn keep_unseen(&self, new: &Held, before: Option<&Held>) -> std::io::Result<()> {
        if new.bytes.is_empty() || new.gone() {
            return Ok(());
        }
        // One that does not read is seen to as it is written over.
        let there = new.read_save();
        let Ok(Some(there)) = there else {
            return Ok(());
        };
        let known = self.seen(new.platform, &new.stem, new.file) == Some(Some(print(&there)))
            || there == *new.bytes
            || before.is_some_and(|h| there == *h.bytes);
        // That write makes its own copy of one it would lose.
        let loses = match new.file {
            File::Own(file) => file.loses(&there, &new.bytes),
            _ => save_backup::loses(&there, &new.bytes),
        };
        if known || loses {
            return Ok(());
        }
        let name = new.file.name(new.platform, &new.stem);
        eprintln!("slot: {name}: not the one the game had, copied before it is written over");
        save_backup::keep_once(&new.root, save_backup::BACKUPS, &name)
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
        let card = self.blank(root, platform, stem, core);
        if card.gone() {
            return;
        }
        match StateRing::new(root, platform, core, stem).set_resume_aside() {
            // Pulled out, it says nothing of what it has: the state may be back with it.
            Ok(false) if card.pulled_out() => {}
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

    /// The card's resume state is one no game started from: see [`Inner::unseen`].
    fn mark_unseen(&self, platform: Platform, core: Core, stem: &str) {
        let it = (platform, stem.to_owned(), core);
        let mut inner = self.lock();
        // What the game being opened read is not that one.
        inner.starting = inner.starting.take().filter(|starting| *starting != it);
        if !inner.unseen.contains(&it) {
            inner.unseen.push(it);
        }
    }

    fn unseen(&self, platform: Platform, core: Core, stem: &str) -> bool {
        let is = |(p, s, c): &(Platform, String, Core)| *p == platform && s == stem && *c == core;
        self.lock().unseen.iter().any(is)
    }

    /// It is copied, or the game starts from it.
    fn saw_state(&self, platform: Platform, core: Core, stem: &str) {
        let is = |(p, s, c): &(Platform, String, Core)| *p == platform && s == stem && *c == core;
        self.lock().unseen.retain(|it| !is(it));
    }

    fn set_seen(&self, platform: Platform, stem: &str, file: File, sav: Option<Print>) {
        let seen = &mut self.lock().seen;
        seen.retain(|(p, s, f, _)| !(*p == platform && s == stem && *f == file));
        seen.push((platform, stem.to_owned(), file, sav));
    }

    fn seen(&self, platform: Platform, stem: &str, file: File) -> Option<Option<Print>> {
        self.lock().seen(platform, stem, file)
    }

    fn find(&self, platform: Platform, stem: &str, file: File) -> Option<Held> {
        let inner = self.lock();
        inner
            .held
            .iter()
            .find(|h| h.is(platform, stem, file))
            .cloned()
    }

    fn here(&self) -> Option<Here> {
        let here = self.here.lock().unwrap_or_else(|e| e.into_inner());
        here.clone()
    }

    /// No resume state at all, to see to the card's.
    fn blank(&self, root: &Path, platform: Platform, stem: &str, core: Core) -> Held {
        Held {
            root: root.to_owned(),
            here: self.here(),
            platform,
            stem: stem.to_owned(),
            file: File::Resume(core),
            bytes: Arc::default(),
            verb: "start",
            was: None,
            over: None,
            cause: "",
            restored: false,
            safe: true,
            under: save_backup::BACKUPS,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn card_in(here: Option<&Here>) -> std::io::Result<()> {
    here.map_or(Ok(()), |here| Ok(here.check()?))
}

fn away(e: &std::io::Error) -> Option<&Away> {
    e.get_ref()?.downcast_ref()
}

pub(crate) fn cause(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::{QuotaExceeded, ReadOnlyFilesystem, StorageFull};
    if let Some(away) = away(e) {
        return away.cause();
    }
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

    thread_local! {
        /// The power goes as the card's resume state is about to be copied.
        pub(super) static CUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A resume state refused over `there`, the game's save on the card.
    fn refused_over(root: &Path, there: &[u8]) -> (HeldSaves, CardWrites) {
        persist::write_sav(root, GBA, "Emerald", &[1; 32]).unwrap();
        persist::write_resume(root, GBA, Core::Mgba, "Emerald", there).unwrap();
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        let one = Held {
            root: root.to_owned(),
            here: None,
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

    /// The shelter was busy as a loss was said to its end: its word goes with the next write.
    #[test]
    fn a_loss_heard_while_the_shelter_is_busy_is_let_go_later() {
        let d = tempfile::tempdir().unwrap();
        let (place, root) = (Place::sound(d.path().join("own")), d.path().join("card"));
        std::fs::create_dir_all(root.join("Config")).unwrap();
        std::fs::create_dir_all(&place.dir).unwrap();
        let word = place.dir.join("a.lost");
        std::fs::write(&word, b"damaged").unwrap();
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(&place, &root, &card);
        assert!(held.missing().is_some(), "setup");
        let busy = held.shelter.lock().unwrap();
        held.let_go_missing();
        assert!(word.exists() && held.missing().is_none(), "setup");
        drop(busy);
        held.shelter();
        assert!(!word.exists());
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

    /// A file where the folder should be: every write under it fails.
    fn block(root: &Path, dir: &str) {
        std::fs::write(root.join(dir), b"").unwrap();
    }

    fn unblock(root: &Path, dir: &str) {
        std::fs::remove_file(root.join(dir)).unwrap();
    }

    /// Whether the card's resume state of the time (4) is among the copies.
    fn sent_is_kept(root: &Path) -> bool {
        resumes_kept(root).contains(&(64, 4))
    }

    /// Slot started on the card, its shelter beside it.
    fn started(d: &Path) -> (HeldSaves, CardWrites) {
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        let mut place = Place::sound(d.join("own"));
        place.mounted = |root| root.join("Config").is_dir();
        held.open_shelter(&place, &d.join("card"), &card);
        (held, card)
    }

    /// [`started`] with a resume state (1) refused over an older one (2), then another sent (4).
    fn started_then_sent(d: &Path) -> (HeldSaves, CardWrites) {
        let root = d.join("card");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        let (refused, _) = refused_over(&root, &[2; 64]);
        let one = refused.lock().held[0].clone();
        let (held, card) = started(d);
        held.saw(GBA, "Emerald", Some(&[1; 32]));
        let one = Held {
            here: held.here(),
            ..one
        };
        held.hold(one, &std::io::ErrorKind::StorageFull.into(), &card);
        held.shelter();
        send(&root, 4);
        (held, card)
    }

    /// Only the save was refused, its resume state landed; the page then sends both.
    #[test]
    fn a_state_sent_with_a_save_that_wins_is_copied_with_no_state_held() {
        for retried in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            {
                let mut inner = held.lock();
                inner.held[0].file = File::Sav;
                inner.held[0].bytes = Arc::new(vec![7; 32]);
            }
            persist::write_sav(d.path(), GBA, "Emerald", &[9; 32]).unwrap();
            send(d.path(), 4);
            if retried {
                assert!(held.retry(&card));
            }
            held.write(job(d.path(), 8, Resume::Write(vec![3; 64])), &card);
            assert_eq!(resume(d.path()), Some(vec![3; 64]));
            assert!(sent_is_kept(d.path()), "retried {retried}");
        }
    }

    /// Let go of for a newer save while another was sent: neither is lost.
    #[test]
    fn the_held_state_is_copied_too_when_a_save_leaves_both_behind() {
        for over in [Some(Some(print(&[2; 64]))), None] {
            for later in [Resume::Keep, Resume::Missing] {
                let missing = matches!(later, Resume::Missing);
                let d = tempfile::tempdir().unwrap();
                let (held, card) = refused_over(d.path(), &[2; 64]);
                held.lock().held[0].over = over;
                send(d.path(), 4);
                held.write(job(d.path(), 5, later), &card);
                held.retry(&card);
                let kept = resumes_kept(d.path());
                let both = kept.contains(&(64, 4)) && kept.contains(&(64, 1));
                assert!(both, "over {over:?}, missing {missing}: {kept:?}");
                assert_eq!(resume(d.path()), None, "older than the save");
            }
        }
    }

    /// Power cut with the save held and the old state still on the card, another sent while off:
    /// it is copied before it is set aside, or left there.
    #[test]
    fn a_state_sent_around_a_cut_is_not_set_aside_without_a_copy() {
        for full in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().join("card");
            std::fs::create_dir_all(root.join("Config")).unwrap();
            refused_over(&root, &[2; 64]);
            let (held, _) = started(d.path());
            held.shelter.lock().unwrap().as_mut().unwrap().keep(&[Kept {
                kind: Kind::Sav,
                platform: GBA,
                stem: "Emerald".into(),
                was: Some(Some(print(&[1; 32]))),
                ahead: vec![Core::Mgba],
                over: None,
                bytes: Arc::new(vec![3; 32]),
            }]);
            drop(held);
            send(&root, 4);
            if full {
                block(&root, "Backups");
                let (held, _) = started(d.path());
                assert_eq!(resume(&root), Some(vec![4; 64]), "gone with no copy");
                assert!(held.ahead(GBA, Core::Mgba, "Emerald"), "it would be loaded");
                unblock(&root, "Backups");
                drop(held);
            }
            let (held, _) = started(d.path());
            assert!(held.is_empty());
            assert!(sent_is_kept(&root), "full {full}");
            assert_eq!(resume(&root), None);
        }
    }

    /// Pulled out as the game writes, then back with what was sent on it.
    #[test]
    fn a_card_pulled_out_does_not_pass_for_one_with_nothing_sent() {
        for retried in [false, true] {
            for later in [0, 1, 2] {
                let d = tempfile::tempdir().unwrap();
                let (held, card) = refused_over(d.path(), &[2; 64]);
                send(d.path(), 4);
                if retried {
                    held.retry(&card);
                }
                let away = d.path().join("away");
                std::fs::create_dir(&away).unwrap();
                for dir in ["Saves", "States"] {
                    std::fs::rename(d.path().join(dir), away.join(dir)).unwrap();
                    block(d.path(), dir);
                }
                let later = match later {
                    0 => Resume::Keep,
                    1 => Resume::Missing,
                    _ => Resume::Write(vec![5; 64]),
                };
                held.write(job(d.path(), 5, later), &card);
                for dir in ["Saves", "States"] {
                    unblock(d.path(), dir);
                    std::fs::rename(away.join(dir), d.path().join(dir)).unwrap();
                }
                held.retry(&card);
                held.write(job(d.path(), 6, Resume::Write(vec![3; 64])), &card);
                assert_eq!(resume(d.path()), Some(vec![3; 64]));
                assert!(sent_is_kept(d.path()), "retried {retried}");
            }
        }
    }

    /// Both sent, then the game put in before the card is tried again: it does not start from
    /// that state, older than its save as far as is known.
    #[test]
    fn a_state_left_out_of_a_launch_is_copied_before_it_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        held.lock().held[0].over = None;
        held.set_ahead(GBA, Core::Mgba, "Emerald", true);
        persist::write_sav(d.path(), GBA, "Emerald", &[9; 32]).unwrap();
        send(d.path(), 4);
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        assert!(held.ahead(GBA, Core::Mgba, "Emerald"));
        held.write(job(d.path(), 8, Resume::Write(vec![3; 64])), &card);
        assert_eq!(resume(d.path()), Some(vec![3; 64]));
        assert!(sent_is_kept(d.path()));
    }

    /// Opened without its resume state, which the card did not give that time.
    #[test]
    fn a_state_that_did_not_read_at_the_launch_is_copied_before_it_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        persist::write_sav(d.path(), GBA, "Emerald", &[1; 32]).unwrap();
        send(d.path(), 4);
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        let e = std::io::Error::other("no answer");
        held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Err(&e), &card);
        held.write(job(d.path(), 1, Resume::Write(vec![3; 64])), &card);
        assert_eq!(resume(d.path()), Some(vec![3; 64]));
        assert!(sent_is_kept(d.path()));
    }

    /// Cut between the save made in the game and the copy of the state sent: still older than
    /// the save at the next start, and still to be copied.
    #[test]
    fn a_cut_before_the_copy_forgets_nothing_of_a_state_sent() {
        for retried in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().join("card");
            let (held, card) = started_then_sent(d.path());
            if retried {
                assert!(held.retry(&card));
            }
            let _ = std::fs::rename(root.join("Backups"), d.path().join("before"));
            block(&root, "Backups");
            held.write(job(&root, 5, Resume::Keep), &card);
            drop(held);
            for _ in 0..2 {
                let (held, _) = started(d.path());
                assert_eq!(resume(&root), Some(vec![4; 64]), "gone with no copy");
                assert!(held.ahead(GBA, Core::Mgba, "Emerald"), "it would be loaded");
            }
            unblock(&root, "Backups");
            let (held, _) = started(d.path());
            assert!(sent_is_kept(&root), "retried {retried}");
            assert_eq!(resume(&root), None, "older than the save");
            assert!(held.is_empty());
            drop(held);
            let left = std::fs::read_dir(d.path().join("own")).unwrap().count();
            assert_eq!(left, 0, "said again at each start");
        }
    }

    /// The word kept of one card says nothing of another's, and waits for its own.
    #[test]
    fn a_state_to_copy_on_one_card_is_no_matter_to_another() {
        let d = tempfile::tempdir().unwrap();
        let (root, away) = (d.path().join("card"), d.path().join("away"));
        let (held, card) = started_then_sent(d.path());
        assert!(held.retry(&card));
        drop(held);
        std::fs::rename(&root, &away).unwrap();
        std::fs::create_dir_all(root.join("Config")).unwrap();
        std::fs::write(root.join("Config/card-id.txt"), [b'a'; 32]).unwrap();
        persist::write_sav(&root, GBA, "Emerald", &[1; 32]).unwrap();
        send(&root, 6);
        let (held, _) = started(d.path());
        assert!(!held.unseen(GBA, Core::Mgba, "Emerald"));
        assert_eq!(held.missing(), None);
        assert_eq!(resume(&root), Some(vec![6; 64]));
        assert!(!root.join("Backups").exists());
        drop(held);
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::rename(&away, &root).unwrap();
        let (held, card) = started(d.path());
        assert!(held.unseen(GBA, Core::Mgba, "Emerald"));
        // The game starts from it: it is no longer to be copied.
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        held.read_resume(&root, GBA, Core::Mgba, "Emerald", Ok(()), &card);
        drop(held);
        let left = std::fs::read_dir(d.path().join("own")).unwrap().count();
        assert_eq!(left, 0);
    }

    /// The game is put in, but starts afresh, or the card is out by the time it is read.
    #[test]
    fn a_launch_that_does_not_read_the_state_sent_has_not_seen_it() {
        for read in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let (held, card) = refused_over(d.path(), &[2; 64]);
            send(d.path(), 4);
            assert!(held.retry(&card));
            assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
            if read {
                held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Ok(()), &card);
            }
            held.write(job(d.path(), 1, Resume::Write(vec![3; 64])), &card);
            assert_eq!(resume(d.path()), Some(vec![3; 64]));
            assert_eq!(sent_is_kept(d.path()), !read);
        }
    }

    /// Pulled out, it leaves a bare folder that takes every write.
    #[test]
    fn nothing_lands_in_the_folder_a_card_was_mounted_on() {
        for (later, left) in [0, 1, 2].into_iter().flat_map(|l| [(l, false), (l, true)]) {
            let d = tempfile::tempdir().unwrap();
            let (root, away) = (d.path().join("card"), d.path().join("away"));
            let (held, card) = started_then_sent(d.path());
            assert!(held.retry(&card));
            std::fs::rename(&root, &away).unwrap();
            // As a start without the card leaves it.
            std::fs::create_dir_all(root.join("Saves")).unwrap();
            if left {
                // By a slot that wrote there, long ago.
                persist::write_sav(&root, GBA, "Emerald", &[9; 32]).unwrap();
                send(&root, 9);
            }
            let later = match later {
                0 => Resume::Keep,
                1 => Resume::Missing,
                _ => Resume::Write(vec![5; 64]),
            };
            assert!(!held.write(job(&root, 5, later), &card).ok);
            assert!(!held.retry(&card));
            assert_eq!(resume(&root), left.then(|| vec![9; 64]));
            std::fs::remove_dir_all(&root).unwrap();
            std::fs::rename(&away, &root).unwrap();
            assert_eq!(resume(&root), Some(vec![4; 64]));
            held.retry(&card);
            let sav = persist::read_sav(&root, GBA, "Emerald").unwrap();
            assert_eq!(sav, Some(vec![5; 32]), "the save went with the folder");
            held.write(job(&root, 6, Resume::Write(vec![3; 64])), &card);
            assert_eq!(resume(&root), Some(vec![3; 64]));
            assert!(sent_is_kept(&root));
        }
    }

    /// The power goes as the copy of the state sent begins, the save just landed.
    #[test]
    fn a_cut_as_the_copy_begins_does_not_bring_an_old_state_back() {
        for retried in [false, true] {
            for later in [Resume::Keep, Resume::Missing, Resume::Write(vec![3; 64])] {
                let d = tempfile::tempdir().unwrap();
                let root = d.path().join("card");
                let (held, card) = started_then_sent(d.path());
                if retried {
                    assert!(held.retry(&card));
                }
                let keep = matches!(later, Resume::Keep);
                held.write(job(&root, 1, Resume::Keep), &card);
                CUT.set(true);
                let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    held.write(job(&root, 5, later), &card)
                }));
                CUT.set(false);
                // With nothing held, a save alone leaves the card's for the next write.
                assert_eq!(cut.is_err(), !retried || !keep);
                drop(held);
                assert_eq!(resume(&root), Some(vec![4; 64]));
                let (held, _) = started(d.path());
                assert_eq!(resume(&root), None, "older than the save");
                assert!(sent_is_kept(&root));
                assert!(resumes_kept(&root).contains(&(64, 1)));
                assert!(held.is_empty());
            }
        }
    }

    /// [`started_then_sent`], the state sent then known to be older than the save, and the card's
    /// identity one that cannot be read.
    fn ahead_with_no_identity(d: &Path) -> PathBuf {
        let root = d.join("card");
        let (held, card) = started_then_sent(d);
        assert!(held.retry(&card));
        held.set_ahead(GBA, Core::Mgba, "Emerald", true);
        held.shelter();
        let id = root.join("Config/card-id.txt");
        std::fs::remove_file(&id).unwrap();
        std::fs::create_dir(&id).unwrap();
        root
    }

    /// What the game starts from at this start, by its first byte.
    fn loaded(held: &HeldSaves, root: &Path, card: &CardWrites) -> Option<u8> {
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", card), None);
        match held.ahead(GBA, Core::Mgba, "Emerald") {
            true => None,
            false => resume(root).map(|s| s[0]),
        }
    }

    /// The card's identity cannot be read: the word is heard whole, and what is loaded is not
    /// the state known to be older than the save.
    #[test]
    fn a_card_that_cannot_say_which_it_is_keeps_its_state_to_copy() {
        let d = tempfile::tempdir().unwrap();
        let root = ahead_with_no_identity(d.path());
        for _ in 0..2 {
            let (held, card) = started(d.path());
            assert_eq!(loaded(&held, &root, &card), None);
            assert!(resumes_kept(&root).contains(&(64, 4)));
        }
    }

    /// That the state is too old is said of that one only, not of those the game writes next.
    #[test]
    fn a_game_goes_on_from_its_own_state_at_each_start() {
        let d = tempfile::tempdir().unwrap();
        let root = ahead_with_no_identity(d.path());
        let mut all = Vec::new();
        for state in [10, 11, 12] {
            let (held, card) = started(d.path());
            all.push(loaded(&held, &root, &card));
            held.write(job(&root, 1, Resume::Write(vec![state; 64])), &card);
        }
        assert_eq!(all, [None, Some(10), Some(11)]);
    }

    /// The old state could not be copied, so it is still there: still known to be too old.
    #[test]
    fn a_state_too_old_left_on_a_card_with_no_identity_is_so_at_the_next_start() {
        let d = tempfile::tempdir().unwrap();
        let root = ahead_with_no_identity(d.path());
        let (copies, away) = (root.join("Backups"), d.path().join("copies"));
        std::fs::rename(&copies, &away).unwrap();
        std::fs::write(&copies, b"").unwrap();
        for _ in 0..2 {
            let (held, card) = started(d.path());
            assert_eq!(resume(&root), Some(vec![4; 64]));
            assert_eq!(loaded(&held, &root, &card), None);
        }
        std::fs::remove_file(&copies).unwrap();
        std::fs::rename(&away, &copies).unwrap();
        let (held, card) = started(d.path());
        assert_eq!(resume(&root), None);
        assert_eq!(loaded(&held, &root, &card), None);
    }

    /// The power goes at the first of two games: neither state is taken for a good one.
    #[test]
    fn a_cut_at_one_game_does_not_forget_that_anothers_state_is_too_old() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("card");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        let (held, _) = started(d.path());
        for stem in ["Emerald", "Ruby"] {
            persist::write_sav(&root, GBA, stem, &[1; 32]).unwrap();
            persist::write_resume(&root, GBA, Core::Mgba, stem, &[4; 64]).unwrap();
            held.saw(GBA, stem, Some(&[1; 32]));
            held.mark_unseen(GBA, Core::Mgba, stem);
            held.set_ahead(GBA, Core::Mgba, stem, true);
        }
        held.shelter();
        drop(held);
        let id = root.join("Config/card-id.txt");
        std::fs::remove_file(&id).unwrap();
        std::fs::create_dir(&id).unwrap();
        CUT.set(true);
        let cut = std::panic::catch_unwind(|| started(d.path()));
        CUT.set(false);
        assert!(cut.is_err());
        started(d.path());
        for stem in ["Emerald", "Ruby"] {
            let there = persist::read_resume(&root, GBA, Core::Mgba, stem).unwrap();
            assert_eq!(there, None, "{stem}");
        }
    }

    /// A name says that the card has all that was its own: it is not there before that.
    #[test]
    fn a_cut_before_the_card_has_its_own_leaves_it_without_a_name() {
        let d = tempfile::tempdir().unwrap();
        let root = ahead_with_no_identity(d.path());
        let id = root.join("Config/card-id.txt");
        std::fs::remove_dir(&id).unwrap();
        CUT.set(true);
        let cut = std::panic::catch_unwind(|| started(d.path()));
        CUT.set(false);
        assert!(cut.is_err(), "setup");
        assert!(!id.exists());
        started(d.path());
        assert!(id.exists());
    }

    /// The same as what waited goes back on it.
    #[test]
    fn a_cut_as_the_card_gets_its_own_leaves_it_without_a_name() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("card");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        persist::write_sav(&root, GBA, "Emerald", &[1; 32]).unwrap();
        persist::write_resume(&root, GBA, Core::Mgba, "Emerald", &[4; 64]).unwrap();
        let place = Place {
            serial: |_| crate::card_here::Serial::of(&"ab".repeat(16)),
            ..Place::sound(d.path().join("own"))
        };
        let start = || {
            let (held, card) = (HeldSaves::default(), CardWrites::default());
            held.open_shelter(&place, &root, &card);
        };
        start();
        let state = Kept {
            kind: Kind::Resume(Core::Mgba),
            platform: GBA,
            stem: "Emerald".into(),
            was: Some(Some(print(&[1; 32]))),
            ahead: Vec::new(),
            over: None,
            bytes: Arc::new(vec![6; 64]),
        };
        assert_eq!(Shelter::open(&place, &root).0.keep(&[state]), [true]);
        let id = root.join("Config/card-id.txt");
        std::fs::remove_file(&id).unwrap();
        CUT.set(true);
        let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(start));
        CUT.set(false);
        assert!(cut.is_err(), "setup");
        assert!(!id.exists());
        start();
        assert!(id.exists());
        assert_eq!(resume(&root), Some(vec![6; 64]));
    }

    /// Pulled out, the folder it was on may hold a file of the same name: the alarm stays.
    #[test]
    fn a_file_in_the_folder_a_card_was_mounted_on_does_not_end_its_alarm() {
        for file in [File::Sav, File::Resume(Core::Mgba)] {
            let d = tempfile::tempdir().unwrap();
            let (root, away) = (d.path().join("card"), d.path().join("away"));
            std::fs::create_dir_all(root.join("Config")).unwrap();
            persist::write_sav(&root, GBA, "Emerald", &[1; 32]).unwrap();
            send(&root, 1);
            let (held, card) = started(d.path());
            let e = std::io::Error::other("no answer");
            held.was_read(&root, GBA, "Emerald", file, Err(&e), &card);
            std::fs::rename(&root, &away).unwrap();
            for left in [false, true] {
                std::fs::create_dir_all(root.join("Saves")).unwrap();
                if left {
                    persist::write_sav(&root, GBA, "Emerald", &[9; 32]).unwrap();
                    send(&root, 9);
                }
                held.read_again(None, &card);
                assert!(held.unread(), "{file:?}, left {left}");
            }
            std::fs::remove_dir_all(&root).unwrap();
            std::fs::rename(&away, &root).unwrap();
            held.read_again(None, &card);
            assert!(!held.unread());
        }
    }

    /// The game was still opening with the state it had read when another was sent.
    #[test]
    fn a_state_sent_while_the_game_opens_is_not_the_one_it_read() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        {
            let mut inner = held.lock();
            inner.held[0].file = File::Sav;
            inner.held[0].bytes = Arc::new(vec![7; 32]);
        }
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        // The save first: its state is on its way.
        persist::write_sav(d.path(), GBA, "Emerald", &[9; 32]).unwrap();
        assert!(held.retry(&card));
        send(d.path(), 4);
        held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Ok(()), &card);
        held.write(job(d.path(), 8, Resume::Write(vec![3; 64])), &card);
        assert!(sent_is_kept(d.path()));
    }

    /// Read, but not taken by the core: the player never saw it, and saves in the new game.
    #[test]
    fn a_state_the_core_refused_and_left_there_is_copied_before_it_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = refused_over(d.path(), &[2; 64]);
        send(d.path(), 4);
        assert!(held.retry(&card));
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Ok(()), &card);
        held.refused_resume(d.path(), GBA, Core::Mgba, "Emerald");
        held.write(job(d.path(), 5, Resume::Keep), &card);
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        held.write(job(d.path(), 5, Resume::Write(vec![3; 64])), &card);
        assert_eq!(resume(d.path()), Some(vec![3; 64]));
        assert!(sent_is_kept(d.path()));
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
            let reads = std::fs::read(state_path(d.path())).is_ok();
            if cfg!(unix) && reads {
                // Nothing is unreadable to root.
                return;
            }
            assert!(!reads);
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
