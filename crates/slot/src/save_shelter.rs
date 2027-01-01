//! Where the saves the card would not take wait off the card, so a power off or a pulled card
//! does not lose them: one file each, written only when what it holds changes, taken away once
//! the card has the save. Bounded: resume states make room for saves, and a save only goes for
//! want of room once some card has a copy of it.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use slot_store::{atomic_write, Core, Platform};

use crate::card_here::{known_id, same, serial, Here, Marks, Same, Serial, When, CARD_ID};
use crate::core_file::CoreFile;
use crate::save_backup;
use crate::server::space::{space, Measure};
use crate::sync::proto;

mod lost;

pub type Print = [u8; 32];

pub fn print(bytes: &[u8]) -> Print {
    Sha256::digest(bytes).into()
}

/// [`print`] of a file, never all in memory.
pub fn print_of(mut file: impl Read) -> Result<Print> {
    let mut of = Sha256::new();
    std::io::copy(&mut file, &mut of)?;
    Ok(of.finalize().into())
}

/// All it may hold, and how much of that for resume states: they never crowd a save out.
const MAX: u64 = 16 << 20;
const MAX_STATES: u64 = 12 << 20;
/// Left free beside it for the rest of the system, and by a save, that would be lost.
const RESERVE: u64 = 4 << 20;
const RESERVE_SAVE: u64 = 1 << 20;

fn reserve(state: bool) -> u64 {
    match state {
        true => RESERVE,
        false => RESERVE_SAVE,
    }
}

const MAGIC: &str = "slot-save 1 ";
const ASIDE_STATE: &str = "aside-state";
const UNSEEN: &str = "unseen";
const OVER: &str = "over:";
const DISK: &str = "disk:";
/// Where the name of a card goes, for one known by its serial number alone.
const NO_NAME: &str = "-";
const EXT: &str = "save";
/// For [`Kind::Unseen`]: a slot from before it leaves that file alone.
const EXT_UNSEEN: &str = "unseen";

/// What the files of [`Kind::Own`] and [`Kind::AsideOwn`] say they are. The first ends their name
/// too: a slot from before one leaves it alone, that would go in another file.
fn own_words(file: CoreFile) -> (&'static str, &'static str) {
    match file {
        CoreFile::Romset => ("romset", "aside-romset"),
        CoreFile::Cabinet => ("neo-nv", "aside-neo-nv"),
        CoreFile::Cartridge => ("neo-srm", "aside-neo-srm"),
        CoreFile::MemoryCard => ("neo-mcr", "aside-neo-mcr"),
    }
}

/// What a file that does not read back becomes, for whoever comes looking, and how many stay.
const DAMAGED: &str = "damaged";
const DAMAGED_MAX: usize = 4;
const UNREADABLE: &str = "copy unreadable";
pub const IN_BACKUPS: &str = "in Backups/saves";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sav,
    /// The resume state of one core.
    Resume(Core),
    /// The save a core keeps in a file of its own.
    Own(CoreFile),
    /// A save that gave way to the card's, to be copied to `Backups/saves`.
    Aside,
    AsideOwn(CoreFile),
    /// A resume state of one core that did, for the same place.
    AsideState(Core),
    /// Nothing but a word: the card's resume state of one core is to be copied before anything
    /// takes its place. `ahead` when it is older than the save `was`.
    Unseen(Core),
}

impl Kind {
    fn is_state(self) -> bool {
        !matches!(self, Kind::Sav | Kind::Own(_) | Kind::Aside | Kind::AsideOwn(_))
    }

    fn ext(self) -> &'static str {
        match self {
            Kind::Unseen(_) => EXT_UNSEEN,
            Kind::Own(file) | Kind::AsideOwn(file) => own_words(file).0,
            _ => EXT,
        }
    }

    /// The save it is, or goes with, as the alarm names it.
    fn file(self, stem: &str) -> String {
        match self {
            Kind::Own(file) | Kind::AsideOwn(file) => format!("{stem}.{}", file.end()),
            _ => format!("{stem}.sav"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub kind: Kind,
    pub platform: Platform,
    pub stem: String,
    /// The save the card had when it refused this one; `None` when that is not known.
    pub was: Option<Option<Print>>,
    /// Cores whose resume state on the card is older than this save.
    pub ahead: Vec<Core>,
    /// For a resume state, the one the card had when it refused this one; `None` when that is
    /// not known.
    pub over: Option<Option<Print>>,
    pub bytes: Arc<Vec<u8>>,
}

/// The folder, and what is known of it and of the card as slot starts.
#[derive(Clone, Debug)]
pub struct Place {
    pub dir: PathBuf,
    /// What it holds outlives a power off.
    pub lasting: bool,
    /// The card is really there, not only the folder it is mounted on.
    pub mounted: fn(&Path) -> bool,
    pub serial: fn(&Path) -> Option<Serial>,
    pub space: Measure,
}

impl Place {
    pub fn at(dir: PathBuf) -> Self {
        Place {
            lasting: lasting(&dir),
            mounted,
            serial,
            ..Place::sound(dir)
        }
    }

    /// A folder nothing is wrong with, and a card in, without a serial number.
    pub fn sound(dir: PathBuf) -> Self {
        Place {
            dir,
            lasting: true,
            mounted: |_| true,
            serial: |_| None,
            space,
        }
    }
}

type Game = (&'static str, String);

fn game(kept: &Kept) -> Game {
    (kept.platform.dir_name(), kept.stem.clone())
}

/// A file of this card's.
struct OnDisk {
    /// The card it says it is for.
    of: Marks,
    /// What it is, whichever card it is for: [`what_of`].
    what: String,
    /// All it says beside the card: [`words`].
    words: String,
    state: bool,
    /// Where the card has what it holds, from its root.
    on_card: Option<String>,
    bytes: Arc<Vec<u8>>,
    /// It was over as the card went away: it may have landed on the folder left there.
    doubt: bool,
}

impl OnDisk {
    fn new(of: Marks, kept: &Kept) -> OnDisk {
        OnDisk {
            of,
            what: what_of(kept),
            words: words(kept),
            state: matches!(kept.kind, Kind::Resume(_) | Kind::AsideState(_)),
            on_card: matches!(kept.kind, Kind::Sav | Kind::Own(_) | Kind::Resume(_)).then(|| place_of(kept)),
            bytes: kept.bytes.clone(),
            doubt: false,
        }
    }

    /// Nothing to write for `kept`, but maybe which card it is for.
    fn says(&self, kept: &Kept) -> bool {
        self.words == words(kept)
            && (Arc::ptr_eq(&self.bytes, &kept.bytes) || self.bytes == kept.bytes)
    }

    fn landed(&self, root: &Path) -> bool {
        let Some(path) = self.on_card.as_ref().map(|name| root.join(name)) else {
            return false;
        };
        std::fs::metadata(&path).is_ok_and(|m| m.len() == self.bytes.len() as u64)
            && std::fs::read(&path).is_ok_and(|there| there == *self.bytes)
    }
}

/// A file of the shelter as it was read.
struct Found {
    name: String,
    /// The card it was kept for.
    of: Marks,
    copied: Vec<String>,
    kept: Kept,
}

/// What waits for another card.
struct Other {
    name: String,
    len: u64,
    state: bool,
    /// Some card has a copy of it.
    copied: bool,
}

impl Other {
    /// For a resume state, only another one does.
    fn gives_way(&self, to_state: bool) -> bool {
        self.state || (self.copied && !to_state)
    }
}

pub struct Shelter {
    dir: PathBuf,
    space: Measure,
    root: PathBuf,
    /// The card in as slot started, wherever it is by now.
    here: Option<Here>,
    /// What this card's files are kept under. `None` when none would be found again: nothing
    /// tells the card, or the folder is itself in memory.
    card: Option<Marks>,
    /// The name to give the card once what is its own is back on it.
    name: Option<String>,
    ours: BTreeMap<String, OnDisk>,
    others: Vec<Other>,
    /// Files that did not read: moved away before another takes their name.
    unread: BTreeSet<String>,
    /// The same for a [`Kind::Unseen`]: written over, or let go.
    unread_words: BTreeSet<String>,
    /// Those that said a state is too old and are not known to be this card's, each with the
    /// card it is for: see [`Self::no_longer_ahead`].
    said_ahead: Vec<(String, Marks, Kept)>,
    /// What is not here though it should be.
    words: lost::Words,
}

/// A save that does not come back, for the alarm: its file when that is known, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    pub file: Option<String>,
    pub cause: &'static str,
}

#[derive(Default)]
pub struct Opened {
    /// What waits for this card, saves before resume states.
    pub kept: Vec<Kept>,
    pub missing: Vec<Missing>,
    /// The card in, `None` without one.
    pub here: Option<Here>,
}

impl Opened {
    fn miss(&mut self, file: Option<String>, cause: &'static str) {
        let missing = Missing { file, cause };
        if !self.missing.contains(&missing) {
            self.missing.push(missing);
        }
    }
}

impl Shelter {
    pub fn open(place: &Place, root: &Path) -> (Shelter, Opened) {
        let dir = place.dir.as_path();
        let mut out = Opened::default();
        let name = known_id(root);
        if let Err(e) = &name {
            eprintln!("slot: shelter: {CARD_ID}: {e}");
        }
        // One that does not read may well be there: none is written over it.
        let bare = matches!(name, Ok(None));
        let here = Here::now(place, root, name.ok().flatten());
        out.here = here.clone();
        let mut shelter = Shelter {
            dir: dir.to_owned(),
            space: place.space,
            root: root.to_owned(),
            here,
            card: None,
            name: None,
            ours: BTreeMap::new(),
            others: Vec::new(),
            unread: BTreeSet::new(),
            unread_words: BTreeSet::new(),
            said_ahead: Vec::new(),
            words: lost::Words::default(),
        };
        let Some(marks) = shelter.here.as_ref().map(|here| here.marks().clone()) else {
            // Nothing is read, moved or let go: the card may be back at the next start.
            let waits = |e: std::fs::DirEntry| {
                e.path().extension().is_some_and(|e| e == EXT || is_own(e))
            };
            if std::fs::read_dir(dir).is_ok_and(|mut d| d.any(|e| e.is_ok_and(waits))) {
                out.miss(None, "card error");
            }
            return (shelter, out);
        };
        slot_store::sweep_temps(dir);
        let paths = std::fs::read_dir(dir).and_then(|entries| {
            entries
                .map(|e| e.map(|e| e.path()))
                .collect::<Result<Vec<_>>>()
        });
        let paths = match paths {
            Ok(paths) => paths,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                // What is there is not known: nothing may be written over it, nor the card be
                // given a name while it may have one there.
                eprintln!("slot: shelter: {}: {e}", dir.display());
                out.miss(None, UNREADABLE);
                return (shelter, out);
            }
        };
        let (mut found, mut whole) = (Vec::new(), true);
        for path in &paths {
            let ours = |e: &std::ffi::OsStr| e == EXT || is_own(e) || e == EXT_UNSEEN;
            if path.extension().is_some_and(ours) {
                match shelter.read(path, &mut out) {
                    Some(file) => found.push(file),
                    None => whole = false,
                }
            }
        }
        let words = shelter.read_words(&paths, &mut out);
        let names = match (&marks.name, &marks.serial) {
            (None, Some(_)) if place.lasting => {
                let of = found.iter().map(|f| &f.of);
                names_of(of.chain(words.iter().map(|(_, w)| w.of())), &marks)
            }
            _ => BTreeSet::new(),
        };
        // Two names for one card: neither is picked.
        let unsure = names.len() > 1;
        let given = names.into_iter().next().filter(|_| !unsure);
        let card = Marks {
            name: marks.name.clone().or_else(|| given.clone()),
            serial: marks.serial,
        };
        shelter.card = Some(card.clone()).filter(|c| place.lasting && !c.is_blank());
        // Without a name this may be the card of anything here.
        let any = card.name.is_none() || !place.lasting;
        let drawn = bare.then(|| proto::hex(&proto::random::<16>()));
        let waiting: BTreeSet<_> = found
            .iter()
            .filter(|f| f.kept.kind == Kind::Sav)
            .map(|f| game(&f.kept))
            .collect();
        let mut copied = true;
        // Of two files for the same thing, the one that has a name.
        found.sort_by_key(|f| f.of.name.is_none());
        for file in found {
            let its = shelter.card.is_some()
                && !(unsure && file.of.name.is_some())
                && same(&file.of, &card, When::Start) == Same::Its;
            let what = what_of(&file.kept);
            if its && !shelter.ours.values().any(|f| f.what == what) {
                let on_disk = OnDisk::new(file.of, &file.kept);
                shelter.ours.insert(file.name, on_disk);
                out.kept.push(file.kept);
            } else if matches!(file.kept.kind, Kind::Unseen(_)) {
                if any && !waiting.contains(&game(&file.kept)) {
                    shelter.hear(file, &mut out);
                }
            } else {
                let to = card.name.as_ref().or(drawn.as_ref());
                copied &= shelter.leave(file, any, to, card.name.is_some(), &mut out);
            }
        }
        shelter.hear_words(words, &card, unsure, &mut out);
        // A new one hides what the card had before: not while that may be here unread, nor before
        // the card has its copies. Without a number the shelter is of no use to it until then.
        let ready = copied || card.serial.is_none();
        let new = drawn.filter(|_| place.lasting && whole && ready);
        shelter.name = given.or(new).filter(|_| bare);
        // The ones with a name first.
        out.missing.sort_by_key(|m| m.file.is_none());
        // A save landing says which card its resume state goes with.
        out.kept.sort_by_key(|k| k.kind.is_state());
        (shelter, out)
    }

    /// Gives the card its name, if it is to have one. Last, once what waited for it is back: cut
    /// before that, it is still known by what it was. [`Here`] from there on.
    pub fn name_the_card(&mut self) -> Option<Here> {
        let name = self.name.take()?;
        match self.here.as_ref()?.named(name) {
            Ok(here) => {
                self.card = Some(here.marks().clone());
                self.here = Some(here.clone());
                Some(here)
            }
            Err(e) => {
                eprintln!("slot: shelter: {CARD_ID}: {e}");
                None
            }
        }
    }

    /// `None` when it does not read: what it holds, and for which card, is not known.
    fn read(&mut self, path: &Path, out: &mut Opened) -> Option<Found> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.into_owned();
        let only_a_word = path.extension().is_some_and(|e| e == EXT_UNSEEN);
        let file = match std::fs::read(path) {
            Ok(file) => file,
            Err(e) => {
                // For a word, which state it was for is not known: one may be loaded that is
                // too old.
                eprintln!("slot: shelter: {}: {e}", path.display());
                match only_a_word {
                    true => self.unread_words.insert(name),
                    false => self.unread.insert(name),
                };
                out.miss(None, UNREADABLE);
                return None;
            }
        };
        if let Some((of, copied, kept)) = parse(&file) {
            return Some(Found {
                name,
                of,
                copied,
                kept,
            });
        }
        if only_a_word {
            // It has nothing to give back, and must not push out a damaged save.
            eprintln!("slot: shelter: {}: damaged, let go", path.display());
            self.remove(&name);
            return None;
        }
        eprintln!("slot: shelter: {}: damaged, set aside", path.display());
        out.miss(said_name(&file), UNREADABLE);
        if let Err(e) = self.set_aside(&name) {
            eprintln!("slot: shelter: {}: {e}", path.display());
            self.unread.insert(name);
        }
        None
    }

    /// A word that may be of this card, heard when the save there is the one it is about: a copy
    /// too many costs less than a state older than its save.
    fn hear(&mut self, file: Found, out: &mut Opened) {
        let kept = file.kept;
        let there = crate::persist::read_sav(&self.root, kept.platform, &kept.stem);
        let Ok(Some(there)) = there else {
            return;
        };
        if kept.was != Some(Some(print(&there))) {
            return;
        }
        if !kept.ahead.is_empty() {
            self.said_ahead.push((file.name, file.of, kept.clone()));
        }
        out.kept.push(kept);
    }

    /// What is not known to be this card's stays for its own. A save is copied to `Backups/saves`
    /// all the same, and that is said: its card may never come back. So is a resume state when
    /// `any` of what is here may be this card's. `to` is the name the card has, or is to have.
    /// False without that copy.
    fn leave(
        &mut self,
        file: Found,
        any: bool,
        to: Option<&String>,
        named: bool,
        out: &mut Opened,
    ) -> bool {
        let Found {
            name,
            of,
            mut copied,
            kept,
        } = file;
        let state = kept.kind.is_state();
        let what = place_of(&kept);
        eprintln!("slot: shelter: {what}: waits for another card");
        let has_it = to.is_some_and(|to| copied.contains(to));
        let mut done = true;
        if (any || !state) && !has_it {
            let said = Some(kept.kind.file(&kept.stem));
            match save_backup::store(&self.root, &what, &kept.bytes) {
                Ok(new) => {
                    // One found there was said when it was made.
                    if new {
                        out.miss(said, IN_BACKUPS);
                    }
                    // A card that can be given no name is another one at each start.
                    if let Some(to) = to.filter(|_| new || named || copied.is_empty()) {
                        copied.push(to.clone());
                        let noted = whole(&head(&of, &copied, &kept), &kept.bytes);
                        if let Err(e) = atomic_write(&self.dir.join(&name), &noted) {
                            eprintln!("slot: shelter: {what}: {e}");
                        }
                    }
                }
                Err(e) => {
                    eprintln!("slot: shelter: {what}: not copied to this card: {e}");
                    out.miss(said, "card error");
                    done = false;
                }
            }
        }
        self.others.push(Other {
            name,
            len: kept.bytes.len() as u64,
            state,
            copied: !copied.is_empty(),
        });
        done
    }

    /// Renames what does not read back, the first of too many given up.
    fn set_aside(&self, name: &str) -> Result<()> {
        let damaged = |p: &PathBuf| p.extension().is_some_and(|e| e == DAMAGED);
        let mut there: Vec<_> = std::fs::read_dir(&self.dir)?
            .flatten()
            .map(|e| e.path())
            .filter(damaged)
            .collect();
        there.sort();
        for old in there.iter().skip(DAMAGED_MAX - 1) {
            if let Err(e) = std::fs::remove_file(old) {
                eprintln!("slot: shelter: {}: {e}", old.display());
            }
        }
        let from = self.dir.join(name);
        std::fs::rename(&from, from.with_extension(DAMAGED))
    }

    /// `ahead` is what is still too old on the card. A file that says it of another state, and
    /// stays, must not say it again of the ones the game writes next.
    pub fn no_longer_ahead(&mut self, ahead: &[(Platform, String, Core)]) {
        let dir = &self.dir;
        self.said_ahead.retain_mut(|(name, card, kept)| {
            let is = |core| (kept.platform, kept.stem.clone(), core);
            if kept.ahead.iter().any(|core| ahead.contains(&is(*core))) {
                return true;
            }
            let word = Kept {
                ahead: Vec::new(),
                ..kept.clone()
            };
            let file = whole(&head(card, &[], &word), &word.bytes);
            let written = atomic_write(&dir.join(&*name), &file);
            if let Err(e) = &written {
                eprintln!("slot: shelter: {name}: {e}");
            }
            written.is_err()
        });
    }

    /// Makes what is kept for this card be `all`. Whether each is safe there.
    pub fn keep(&mut self, all: &[Kept]) -> Vec<bool> {
        let Some(card) = self.card.clone() else {
            return vec![false; all.len()];
        };
        let nothing = self.ours.is_empty() && self.unread_words.is_empty() && self.words.is_empty();
        if all.is_empty() && nothing {
            return Vec::new();
        }
        let names: Vec<_> = all.iter().map(|k| self.name_for(&card, k)).collect();
        let mut safe = vec![false; all.len()];
        let (mut saves, mut states) = (0, 0);
        let is_state = |k: &Kept| k.kind.is_state();
        let order = (0..all.len()).filter(|i| !is_state(&all[*i]));
        for i in order.chain((0..all.len()).filter(|i| is_state(&all[*i]))) {
            let (kept, len) = (&all[i], all[i].bytes.len() as u64);
            if self.ours.get(&names[i]).is_some_and(|f| f.says(kept)) {
                self.sign(&names[i], &card, kept);
                safe[i] = true;
                match kept.kind {
                    Kind::Unseen(_) => {}
                    _ if is_state(kept) => states += len,
                    _ => saves += len,
                }
                continue;
            }
            if let Kind::Unseen(core) = kept.kind {
                let written = self.write(&names[i], &card, kept);
                if let Err(e) = &written {
                    let (stem, core) = (&kept.stem, core.as_str());
                    eprintln!("slot: shelter: {stem}: {core} state to copy, not noted: {e}");
                }
                safe[i] = written.is_ok();
                continue;
            }
            let state = is_state(kept);
            let fits = |others: &[Other]| {
                let of = |state| -> u64 {
                    let its = others.iter().filter(|o| o.state == state);
                    its.map(|o| o.len).sum()
                };
                let states = of(true) + states;
                of(false) + saves + states + len <= MAX && (!state || states + len <= MAX_STATES)
            };
            // Nothing goes for what would not fit even then.
            let stay = self.others.iter().filter(|o| !o.gives_way(state));
            let stay: u64 = stay.map(|o| o.len).sum();
            let room = self.reachable(state, len) != Some(false);
            if room && stay + saves + states + len <= MAX && (!state || states + len <= MAX_STATES)
            {
                while !fits(&self.others) && self.drop_other(state) {}
            }
            let written = match fits(&self.others) {
                true => self.write(&names[i], &card, kept),
                false => Err(Error::new(ErrorKind::StorageFull, "no room left for it")),
            };
            match written {
                Ok(()) => {
                    safe[i] = true;
                    match state {
                        true => states += len,
                        false => saves += len,
                    }
                }
                Err(e) => eprintln!("slot: shelter: {}: {e}", place_of(kept)),
            }
        }
        self.note_lost(&card, all, &safe);
        // Said once: it is gone, or written over, unless it still waits for that.
        for name in std::mem::take(&mut self.unread_words) {
            let at = names.iter().position(|n| *n == name);
            if !at.map_or_else(|| self.remove(&name), |i| safe[i]) {
                self.unread_words.insert(name);
            }
        }
        // One that gave way and found no room under its new name keeps the file it had.
        let still_wanted = |file: &OnDisk| {
            (0..all.len()).any(|i| !safe[i] && Arc::ptr_eq(&all[i].bytes, &file.bytes))
        };
        let gone: Vec<_> = self
            .ours
            .iter()
            .filter(|(name, file)| !names.contains(*name) && !still_wanted(file))
            .map(|(name, _)| name.clone())
            .collect();
        if gone.is_empty() {
            return safe;
        }
        // Gone from here only if the card really has it: a card pulled out leaves a folder that
        // may take writes too.
        let there = self.here.as_ref().is_some_and(|here| !here.gone());
        if !there {
            eprintln!("slot: shelter: the card is not the one it was, nothing let go");
        }
        for name in gone {
            let Some(file) = self.ours.get_mut(&name) else {
                continue;
            };
            // One that gave way is kept under another name by now: back as it was, it would
            // undo the save made without it.
            let moved = (0..all.len()).any(|i| safe[i] && Arc::ptr_eq(&all[i].bytes, &file.bytes));
            if moved || (there && (!file.doubt || file.landed(&self.root))) {
                self.remove(&name);
            } else {
                file.doubt = true;
            }
        }
        safe
    }

    /// The file `kept` goes in: the one there for the same thing, whatever its card was known by
    /// then, or a new one that is no other card's.
    fn name_for(&self, card: &Marks, kept: &Kept) -> String {
        let what = what_of(kept);
        if let Some((name, _)) = self.ours.iter().find(|(_, f)| f.what == what) {
            return name.clone();
        }
        let mut name = name_of(card, kept);
        while self.others.iter().any(|o| o.name == name) {
            let ext = name.split_once('.').map_or(EXT, |(_, ext)| ext);
            name = format!("{}.{ext}", &proto::hex(&print(name.as_bytes()))[..32]);
        }
        name
    }

    /// Has a file say all that is known of its card. It is found without that: nothing makes room
    /// for it, and it is tried once.
    fn sign(&mut self, name: &str, card: &Marks, kept: &Kept) {
        let Some(file) = self.ours.get(name) else {
            return;
        };
        let of = card.or(&file.of);
        if of == file.of {
            return;
        }
        let whole = whole(&head(&of, &[], kept), &kept.bytes);
        if let Err(e) = self.write_file(name, &whole, reserve(kept.kind.is_state())) {
            eprintln!("slot: shelter: {name}: left as it was: {e}");
        }
        if let Some(file) = self.ours.get_mut(name) {
            file.of = of;
        }
    }

    fn write(&mut self, name: &str, card: &Marks, kept: &Kept) -> Result<()> {
        let before = self.ours.get(name).map(|f| card.or(&f.of));
        let of = before.unwrap_or_else(|| card.clone());
        std::fs::create_dir_all(&self.dir)?;
        if self.unread.contains(name) {
            self.set_aside(name)?;
            self.unread.remove(name);
        }
        let file = whole(&head(&of, &[], kept), &kept.bytes);
        let state = kept.kind.is_state();
        loop {
            match self.write_file(name, &file, reserve(state)) {
                // A word is not worth what another left there.
                Err(e) if is_full(&e) && !matches!(kept.kind, Kind::Unseen(_)) => {
                    let gives = self.would_fit(state, file.len() as u64);
                    if !gives || !(self.drop_other(state) || (!state && self.drop_states())) {
                        return Err(e);
                    }
                }
                written => break written?,
            }
        }
        self.ours.insert(name.to_owned(), OnDisk::new(of, kept));
        Ok(())
    }

    /// Whether `len` has its room once all that may be given up is. `None` when the room is not
    /// known.
    fn reachable(&self, state: bool, len: u64) -> Option<bool> {
        let space = (self.space)(&self.dir);
        let others = self.others.iter().filter(|o| o.gives_way(state));
        let states = self.ours.values().filter(|f| !state && f.state);
        let gives: u64 =
            others.map(|o| o.len).sum::<u64>() + states.map(|f| f.bytes.len() as u64).sum::<u64>();
        (space.total > 0).then(|| space.free + gives >= reserve(state) + len)
    }

    /// Whether giving something up makes the room `len` is short of. Not known is no: what goes
    /// is another card's.
    fn would_fit(&self, state: bool, len: u64) -> bool {
        let short = (self.space)(&self.dir).free < reserve(state) + len;
        short && self.reachable(state, len) == Some(true)
    }

    fn write_file(&self, name: &str, file: &[u8], reserve: u64) -> Result<()> {
        let room = (self.space)(&self.dir).without(reserve);
        if room.is_some_and(|room| room < file.len() as u64) {
            return Err(ErrorKind::StorageFull.into());
        }
        atomic_write(&self.dir.join(name), file)
    }

    /// Something kept for another card leaves its room: a resume state, or for a save, a save
    /// some card has a copy of. Whether there was one.
    fn drop_other(&mut self, for_state: bool) -> bool {
        let state = self.others.iter().position(|o| o.state);
        let copied = || self.others.iter().position(|o| o.gives_way(for_state));
        let Some(at) = state.or_else(copied) else {
            return false;
        };
        // One that cannot be removed is not asked twice.
        let other = self.others.remove(at);
        eprintln!("slot: shelter: {}: gave its room up", other.name);
        self.give_up(&other.name);
        true
    }

    /// This card's resume states leave their room to a save. Whether there were any.
    fn drop_states(&mut self) -> bool {
        let states: Vec<_> = self
            .ours
            .iter()
            .filter(|(_, f)| f.state)
            .map(|(name, _)| name.clone())
            .collect();
        states.iter().filter(|name| self.remove(name)).count() > 0
    }

    fn remove(&mut self, name: &str) -> bool {
        match std::fs::remove_file(self.dir.join(name)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                eprintln!("slot: shelter: {name}: {e}");
                return false;
            }
            _ => {}
        }
        self.ours.remove(name);
        true
    }
}

fn is_full(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

/// Where it goes on a card, from its root.
fn place_of(kept: &Kept) -> String {
    match kept.kind {
        Kind::Resume(core) | Kind::AsideState(core) | Kind::Unseen(core) => format!(
            "States/{}/{}/{}/resume.state",
            kept.platform.dir_name(),
            core.as_str(),
            kept.stem
        ),
        Kind::Sav | Kind::Aside => crate::persist::sav_name(kept.platform, &kept.stem),
        Kind::Own(file) | Kind::AsideOwn(file) => file.name(&kept.stem),
    }
}

/// The names of the card `marks` has the serial number of.
fn names_of<'a>(kept_for: impl Iterator<Item = &'a Marks>, marks: &Marks) -> BTreeSet<String> {
    let its = kept_for.filter(|of| of.serial == marks.serial);
    its.filter_map(|of| of.name.clone()).collect()
}

fn what_of(kept: &Kept) -> String {
    hashed("", kept)
}

/// The same file for the same thing, so the newest takes the place of the one before.
fn name_of(card: &Marks, kept: &Kept) -> String {
    hashed(&key_of(card), kept)
}

/// What a card's files are named after.
fn key_of(card: &Marks) -> String {
    let serial = || card.serial.as_ref().map(Serial::hex).unwrap_or_default();
    let name = card.name.clone();
    name.unwrap_or_else(|| format!("{NO_NAME}{}", serial()))
}

fn hashed(card: &str, kept: &Kept) -> String {
    let mut of = name_hash(card, kept.kind, kept.platform, &kept.stem);
    if matches!(kept.kind, Kind::Aside | Kind::AsideOwn(_) | Kind::AsideState(_)) {
        of.update(print(&kept.bytes));
    }
    format!("{}.{}", &proto::hex(&of.finalize())[..32], kept.kind.ext())
}

fn name_hash(card: &str, kind: Kind, platform: Platform, stem: &str) -> Sha256 {
    let (kind, core) = kind_words(kind);
    let mut of = Sha256::new();
    for part in [card, kind, core, platform.dir_name(), stem] {
        of.update(part.as_bytes());
        of.update([0]);
    }
    of
}

fn kind_words(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Sav => ("sav", "-"),
        Kind::Own(file) => (own_words(file).0, "-"),
        Kind::AsideOwn(file) => (own_words(file).1, "-"),
        Kind::Resume(core) => ("resume", core.as_str()),
        Kind::Aside => ("aside", "-"),
        Kind::AsideState(core) => (ASIDE_STATE, core.as_str()),
        Kind::Unseen(core) => (UNSEEN, core.as_str()),
    }
}

fn print_word(print: Option<Option<Print>>) -> String {
    match print {
        None => "unknown".to_owned(),
        Some(None) => "none".to_owned(),
        Some(Some(print)) => proto::hex(&print),
    }
}

/// [`print_word`] read back, `None` when it is no such word.
fn parse_print(word: &str) -> Option<Option<Option<Print>>> {
    Some(match word {
        "unknown" => None,
        "none" => Some(None),
        hex => Some(Some(proto::unhex(hex)?.try_into().ok()?)),
    })
}

fn head(card: &Marks, copied: &[String], kept: &Kept) -> String {
    let name = card.name.as_deref().unwrap_or(NO_NAME);
    let mut words = words(kept);
    if let Some(serial) = &card.serial {
        // Among the cores, where a slot from before this word passes over it.
        words = words.replacen("\nahead ", &format!("\nahead {DISK}{},", serial.hex()), 1);
    }
    format!("card {name}\ncopied {}\n{words}", copied.join(","))
}

/// What a file says of `kept`, whichever card it is for.
fn words(kept: &Kept) -> String {
    let (kind, core) = kind_words(kept.kind);
    let was = print_word(kept.was);
    let mut ahead: Vec<_> = kept.ahead.iter().map(|c| c.as_str().to_owned()).collect();
    // Among the cores too.
    ahead.extend(kept.over.map(|over| match over {
        None => format!("{OVER}none"),
        Some(print) => format!("{OVER}{}", proto::hex(&print)),
    }));
    format!(
        "kind {kind}\ncore {core}\nsystem {}\nwas {was}\nahead {}\nsize {}\nstem {}\n",
        kept.platform.dir_name(),
        ahead.join(","),
        kept.bytes.len(),
        kept.stem,
    )
}

fn whole(head: &str, bytes: &[u8]) -> Vec<u8> {
    let mut of = Sha256::new();
    of.update(head.as_bytes());
    of.update(bytes);
    let mut out = format!("{MAGIC}{}\n{head}", proto::hex(&of.finalize())).into_bytes();
    out.extend_from_slice(bytes);
    out
}

/// The card it is for, the cards that got a copy, and what it is. `None` when damaged.
fn parse(file: &[u8]) -> Option<(Marks, Vec<String>, Kept)> {
    let rest = file.strip_prefix(MAGIC.as_bytes())?;
    let (sum, rest) = (rest.get(..64)?, rest.get(65..)?);
    if proto::hex(&print(rest)).as_bytes() != sum {
        return None;
    }
    let mut at = rest;
    let mut field = |key: &str| {
        let end = at.iter().position(|b| *b == b'\n')?;
        let line = std::str::from_utf8(&at[..end]).ok()?;
        at = &at[end + 1..];
        line.strip_prefix(key)?.strip_prefix(' ')
    };
    let words = |s: &str| -> Vec<String> {
        s.split(',')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let name = Some(field("card")?.to_owned()).filter(|name| name != NO_NAME);
    let copied = words(field("copied")?);
    let (kind, core) = (field("kind")?, field("core")?);
    let kind = match kind {
        "sav" => Kind::Sav,
        "resume" => Kind::Resume(Core::parse(core)?),
        "aside" => Kind::Aside,
        ASIDE_STATE => Kind::AsideState(Core::parse(core)?),
        UNSEEN => Kind::Unseen(Core::parse(core)?),
        word => own_kind(word)?,
    };
    let system = field("system")?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
    let was = parse_print(field("was")?)?;
    let ahead = words(field("ahead")?);
    let over = ahead.iter().find_map(|w| match w.strip_prefix(OVER)? {
        "none" => Some(None),
        hex => Some(Some(proto::unhex(hex)?.try_into().ok()?)),
    });
    let serial = ahead.iter().find_map(|w| w.strip_prefix(DISK));
    let serial = serial.and_then(Serial::from_hex);
    let ahead = ahead.iter().filter_map(|c| Core::parse(c)).collect();
    let size: usize = field("size")?.parse().ok()?;
    let (stem, bytes) = at.split_at_checked(at.len().checked_sub(size)?)?;
    let stem = stem.strip_prefix(b"stem ")?.strip_suffix(b"\n")?;
    let stem = String::from_utf8(stem.to_vec()).ok()?;
    if stem.contains(['/', '\\', '\0']) {
        return None;
    }
    let kept = Kept {
        kind,
        platform,
        stem,
        was,
        ahead,
        over,
        bytes: Arc::new(bytes.to_vec()),
    };
    Some((Marks { name, serial }, copied, kept))
}

fn own_kind(word: &str) -> Option<Kind> {
    CoreFile::ALL.into_iter().find_map(|file| match own_words(file) {
        (own, _) if own == word => Some(Kind::Own(file)),
        (_, aside) if aside == word => Some(Kind::AsideOwn(file)),
        _ => None,
    })
}

fn is_own(ext: &std::ffi::OsStr) -> bool {
    CoreFile::ALL.into_iter().any(|file| ext == own_words(file).0)
}

/// The game a damaged file still names.
fn said_name(file: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&file[..file.len().min(2048)]).into_owned();
    let stem = head.lines().find_map(|l| l.strip_prefix("stem "))?;
    let kind = head.lines().find_map(|l| own_kind(l.strip_prefix("kind ")?));
    let kind = kind.unwrap_or(Kind::Sav);
    (!stem.is_empty() && !stem.contains(char::REPLACEMENT_CHARACTER)).then(|| kind.file(stem))
}

/// False when `dir` is in memory: BaseOS puts a tmpfs there when its partition does not mount.
#[cfg(target_os = "linux")]
fn lasting(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let there = dir.ancestors().find(|d| d.exists()).unwrap_or(dir);
    let Ok(path) = std::ffi::CString::new(there.as_os_str().as_bytes()) else {
        return false;
    };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut st) } != 0 {
        return true;
    }
    // TMPFS_MAGIC, as a literal: the type of `f_type` changes with the target.
    let in_memory = st.f_type == 0x0102_1994;
    if in_memory {
        eprintln!("slot: shelter: {}: in memory, not used", there.display());
    }
    !in_memory
}

#[cfg(not(target_os = "linux"))]
fn lasting(_dir: &Path) -> bool {
    true
}

/// Whether `root` is on a card, from the text of `/proc/mounts`: the closest mount above it is a
/// block device, and not the one the system itself runs from. A card that is out leaves its
/// mount point, a bare folder of the system.
pub fn mounted_in(mounts: &str, root: &Path) -> bool {
    slot_power::card_mount_in(mounts, root).is_some_and(|m| m.point != Path::new("/"))
}

#[cfg(target_os = "linux")]
fn mounted(root: &Path) -> bool {
    mounted_from(Path::new("/proc/mounts"), root)
}

/// [`mounted_in`], from the file the system lists its mounts in.
pub fn mounted_from(mounts: &Path, root: &Path) -> bool {
    let real = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    std::fs::read_to_string(mounts).is_ok_and(|m| mounted_in(&m, &real))
}

#[cfg(not(target_os = "linux"))]
fn mounted(_root: &Path) -> bool {
    true
}
