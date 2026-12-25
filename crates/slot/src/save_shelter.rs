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

use crate::card_here::{known_id, read_id, write_id, CARD_ID};
use crate::save_backup;
use crate::server::space::{space, Measure};
use crate::sync::proto;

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
/// Left free beside it for the rest of the system.
const RESERVE: u64 = 4 << 20;

const MAGIC: &str = "slot-save 1 ";
const ASIDE_STATE: &str = "aside-state";
const UNSEEN: &str = "unseen";
const OVER: &str = "over:";
const LOST_ID: &str = "lost-id";
/// Before a card that is still to get its copy, among those that have one.
const OWED: &str = "?";
const EXT: &str = "save";
/// For [`Kind::Unseen`]: a slot from before it leaves that file alone.
const EXT_UNSEEN: &str = "unseen";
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
    /// A save that gave way to the card's, to be copied to `Backups/saves`.
    Aside,
    /// A resume state of one core that did, for the same place.
    AsideState(Core),
    /// Nothing but a word: the card's resume state of one core is to be copied before anything
    /// takes its place. `ahead` when it is older than the save `was`.
    Unseen(Core),
}

impl Kind {
    fn is_state(self) -> bool {
        !matches!(self, Kind::Sav | Kind::Aside)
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
    /// The card in as it was last refused had no identity that reads: its own, lost since.
    pub lost_id: bool,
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
    pub space: Measure,
}

impl Place {
    pub fn at(dir: PathBuf) -> Self {
        Place {
            lasting: lasting(&dir),
            mounted,
            ..Place::sound(dir)
        }
    }

    /// A folder nothing is wrong with, and a card in.
    pub fn sound(dir: PathBuf) -> Self {
        Place {
            dir,
            lasting: true,
            mounted: |_| true,
            space,
        }
    }
}

type Game = (&'static str, String);

fn game(kept: &Kept) -> Game {
    (kept.platform.dir_name(), kept.stem.clone())
}

struct OnDisk {
    head: String,
    bytes: Arc<Vec<u8>>,
}

impl OnDisk {
    /// Nothing to write for `kept`.
    fn holds(&self, head: &str, kept: &Kept) -> bool {
        self.head == head && (Arc::ptr_eq(&self.bytes, &kept.bytes) || self.bytes == kept.bytes)
    }

    /// The card it was kept for.
    fn card(&self) -> &str {
        let line = self.head.lines().next().unwrap_or_default();
        line.strip_prefix("card ").unwrap_or_default()
    }

    fn is_state(&self) -> bool {
        ["resume", ASIDE_STATE]
            .iter()
            .any(|kind| self.head.contains(&format!("\nkind {kind}\n")))
    }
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
    /// `None` when nothing kept here would be found again: no identity for the card, or a
    /// folder that is itself in memory.
    card: Option<String>,
    /// The card's identity does not read, so it may well have one.
    unreadable: bool,
    ours: BTreeMap<String, OnDisk>,
    others: Vec<Other>,
    /// Files that did not read: moved away before another takes their name.
    unread: BTreeSet<String>,
    /// The same for a [`Kind::Unseen`]: written over, or let go.
    unread_words: BTreeSet<String>,
    /// Those that said a state is too old and stay under the name they had, each with the card
    /// it is for: see [`Self::no_longer_ahead`].
    said_ahead: Vec<(String, String, Kept)>,
    /// This card's, given or not an identity the card itself never got.
    nameless: Vec<(String, Kept)>,
    /// Games more than one card kept a different version of, that would each pass for this
    /// card's now that it has no identity: which one is its own cannot be told.
    contested: BTreeSet<Game>,
    mounted: fn(&Path) -> bool,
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
    /// The identity the card has by now, whatever becomes of the shelter.
    pub card: Option<String>,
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
        let (card, drawn, unreadable) = match known_id(root) {
            Ok(Some(id)) => (Some(id), false, false),
            Ok(None) => (Some(proto::hex(&proto::random::<16>())), true, false),
            Err(e) => {
                eprintln!("slot: shelter: {CARD_ID}: {e}");
                (None, false, true)
            }
        };
        out.card = card.clone().filter(|_| !drawn);
        let card = card.filter(|_| place.lasting);
        let mut shelter = Shelter {
            dir: dir.to_owned(),
            space: place.space,
            root: root.to_owned(),
            card,
            unreadable,
            ours: BTreeMap::new(),
            others: Vec::new(),
            unread: BTreeSet::new(),
            unread_words: BTreeSet::new(),
            said_ahead: Vec::new(),
            nameless: Vec::new(),
            contested: BTreeSet::new(),
            mounted: place.mounted,
        };
        if !(place.mounted)(root) {
            // Nothing is read, moved or let go: the card may be back at the next start.
            shelter.card = None;
            let waits = |e: std::fs::DirEntry| e.path().extension().is_some_and(|e| e == EXT);
            if std::fs::read_dir(dir).is_ok_and(|mut d| d.any(|e| e.is_ok_and(waits))) {
                out.miss(None, "card error");
            }
            return (shelter, out);
        }
        slot_store::sweep_temps(dir);
        let mut renamed = true;
        let paths = std::fs::read_dir(dir).and_then(|entries| {
            entries
                .map(|e| e.map(|e| e.path()))
                .collect::<Result<Vec<_>>>()
        });
        let paths = match paths {
            Ok(paths) => paths,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                eprintln!("slot: shelter: {}: {e}", dir.display());
                // What is there is not known: nothing may be written over it.
                shelter.card = None;
                out.miss(None, UNREADABLE);
                return (shelter, out);
            }
        };
        if drawn || shelter.card.is_none() {
            shelter.contested = shelter.find_contested(&paths);
        }
        for path in paths {
            let ours = |e: &std::ffi::OsStr| e == EXT || e == EXT_UNSEEN;
            if path.extension().is_some_and(ours) {
                renamed &= shelter.take_in(&path, drawn, &mut out);
            }
        }
        if !renamed {
            // With the new identity on the card, the next start would take them for another's.
            shelter.card = None;
        }
        // Last: cut before that, the card is still known by its saves at the next start.
        if let Some(id) = shelter.card.as_ref().filter(|_| drawn) {
            if let Err(e) = write_id(root, id) {
                eprintln!("slot: shelter: {CARD_ID}: {e}");
                shelter.card = None;
            } else {
                out.card = Some(id.clone());
                shelter.nameless.clear();
            }
        }
        // The ones with a name first.
        out.missing.sort_by_key(|m| m.file.is_none());
        // A save landing says which card its resume state goes with.
        out.kept.sort_by_key(|k| k.kind.is_state());
        (shelter, out)
    }

    /// `drawn`: the card had no identity until now. False when the file is this
    /// card's and could not be given that new one.
    fn take_in(&mut self, path: &Path, drawn: bool, out: &mut Opened) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = name.into_owned();
        let only_a_word = path.extension().is_some_and(|e| e == EXT_UNSEEN);
        let file = match std::fs::read(path) {
            Ok(file) => file,
            Err(e) if only_a_word => {
                // Which state it was for is not known: one may be loaded that is too old.
                eprintln!("slot: shelter: {}: {e}", path.display());
                self.unread_words.insert(name);
                out.miss(None, UNREADABLE);
                return true;
            }
            Err(e) => {
                eprintln!("slot: shelter: {}: {e}", path.display());
                self.unread.insert(name);
                out.miss(None, UNREADABLE);
                return true;
            }
        };
        let Some((card, copied, kept)) = parse(&file) else {
            if only_a_word {
                // It has nothing to give back, and must not push out a damaged save.
                eprintln!("slot: shelter: {}: damaged, let go", path.display());
                self.remove(&name);
                return true;
            }
            eprintln!("slot: shelter: {}: damaged, set aside", path.display());
            out.miss(said_name(&file), UNREADABLE);
            if let Err(e) = self.set_aside(&name) {
                eprintln!("slot: shelter: {}: {e}", path.display());
                self.unread.insert(name);
            }
            return true;
        };
        let here = self.card.clone();
        // What is this card's cannot be told by its identity.
        let nameless = drawn || here.is_none();
        let goes = nameless && self.goes_with_the_card(&kept);
        let contested = goes && self.contested.contains(&game(&kept));
        let mine = |h: &String| *h == card || (goes && !contested);
        if let Some(here) = here.filter(mine) {
            let on_disk = OnDisk {
                head: head(&card, &[], &kept),
                bytes: kept.bytes.clone(),
            };
            self.ours.insert(name.clone(), on_disk);
            let word = matches!(kept.kind, Kind::Unseen(_));
            // One that keeps its old name is heard all the same, and closes nothing.
            let named = here == card || self.rename(&name, &here, &kept) || word;
            if here != card && !word {
                let name = if named { name_of(&here, &kept) } else { name };
                self.nameless.push((name, kept.clone()));
            }
            out.kept.push(kept);
            return named;
        }
        let state = kept.kind.is_state();
        // What gave way is for `Backups` whichever card this is.
        let aside = matches!(kept.kind, Kind::Aside | Kind::AsideState(_));
        if goes && !contested && !aside {
            // Its identity does not read, nor can another be written: the file keeps its name,
            // and goes once the card has what it holds.
            let on_disk = OnDisk {
                head: head(&card, &copied, &kept),
                bytes: kept.bytes.clone(),
            };
            self.ours.insert(name.clone(), on_disk);
            self.nameless.push((name.clone(), kept.clone()));
            if matches!(kept.kind, Kind::Unseen(_)) && !kept.ahead.is_empty() {
                self.said_ahead.push((name, card, kept.clone()));
            }
            out.kept.push(kept);
            return true;
        }
        let what = match kept.kind {
            Kind::Unseen(_) => {
                // This very card's, as far as can be told: a copy too many costs less.
                if goes {
                    if !kept.ahead.is_empty() {
                        self.said_ahead.push((name, card, kept.clone()));
                    }
                    out.kept.push(kept);
                }
                return true;
            }
            Kind::Resume(core) | Kind::AsideState(core) => format!(
                "States/{}/{}/{}/resume.state",
                kept.platform.dir_name(),
                core.as_str(),
                kept.stem
            ),
            Kind::Sav | Kind::Aside => sav_name(&kept),
        };
        eprintln!("slot: shelter: {what}: waits for another card");
        let mut other = Other {
            name,
            len: kept.bytes.len() as u64,
            state,
            copied: copied.iter().any(|c| !c.starts_with(OWED)),
        };
        // A card with an identity gets a copy of what may never find its own again: a save, and
        // a resume state when this may be its card, now or as it was given that identity.
        let owed = |here: &String| copied.contains(&format!("{OWED}{here}"));
        let to_copy = match &self.card {
            None => true,
            Some(here) => (!state || drawn || owed(here)) && !copied.contains(here),
        };
        if to_copy {
            self.copy_to_the_card(path, &what, (&card, &copied, &kept), &mut other, out);
        }
        self.others.push(other);
        true
    }

    /// Copies to `Backups/saves` what is not known to be this card's, and says it: that card may
    /// never come back, or this is it, its identity lost.
    fn copy_to_the_card(
        &self,
        path: &Path,
        what: &str,
        (card, copied, kept): (&str, &[String], &Kept),
        other: &mut Other,
        out: &mut Opened,
    ) {
        let file = Some(format!("{}.sav", kept.stem));
        let word = match save_backup::store(&self.root, what, &kept.bytes) {
            Ok(new) => {
                // One found there was said when it was made.
                if new {
                    out.miss(file, IN_BACKUPS);
                }
                ""
            }
            Err(e) => {
                eprintln!("slot: shelter: {what}: not copied to this card: {e}");
                out.miss(file, "card error");
                OWED
            }
        };
        let Some(here) = &self.card else {
            return;
        };
        // A save is asked about at each start: only a state needs to be told it is owed.
        if !word.is_empty() && !other.state {
            return;
        }
        other.copied |= word.is_empty();
        let its = |c: &&String| c.trim_start_matches(OWED) != here;
        let mut copied: Vec<_> = copied.iter().filter(its).cloned().collect();
        copied.push(format!("{word}{here}"));
        let noted = whole(&head(card, &copied, kept), &kept.bytes);
        if let Err(e) = atomic_write(path, &noted) {
            eprintln!("slot: shelter: {what}: {e}");
        }
    }

    /// The games of which two files, not the same, would take one name under this card's new
    /// identity: the second would be written over the first. And those two cards had no save of,
    /// with something kept for each: nothing tells whose this one is.
    fn find_contested(&self, paths: &[PathBuf]) -> BTreeSet<Game> {
        let mut seen: BTreeMap<String, Print> = BTreeMap::new();
        let mut firsts: BTreeMap<Game, String> = BTreeMap::new();
        let mut out = BTreeSet::new();
        for path in paths {
            // One that does not read is said when its turn comes.
            let Some((card, _, kept)) = std::fs::read(path).ok().and_then(|f| parse(&f)) else {
                continue;
            };
            if !self.goes_with_the_card(&kept) {
                continue;
            }
            let bytes = print(&kept.bytes);
            let other = seen.insert(name_of("", &kept), bytes);
            let first = (kept.was == Some(None)).then(|| firsts.insert(game(&kept), card.clone()));
            if other.is_some_and(|other| other != bytes)
                || first.flatten().is_some_and(|other| other != card)
            {
                eprintln!(
                    "slot: shelter: {}: two cards' own, none picked",
                    sav_name(&kept)
                );
                out.insert(game(&kept));
            }
        }
        out
    }

    /// Gives what was kept under another identity of this card its new one. Nothing makes room
    /// for that: the file is there already.
    fn rename(&mut self, name: &str, card: &str, kept: &Kept) -> bool {
        let (new, head) = (name_of(card, kept), head(card, &[], kept));
        if let Err(e) = self.write_file(&new, &whole(&head, &kept.bytes)) {
            eprintln!("slot: shelter: {}: {e}", sav_name(kept));
            return false;
        }
        let bytes = kept.bytes.clone();
        self.ours.insert(new, OnDisk { head, bytes });
        self.remove(name);
        true
    }

    /// The card still has the very save it had when it refused this one, or has this one. Having
    /// none is no sign, unless its identity was already gone as it was asked to take this one.
    /// One whose identity does not read may be another that has the same save: what was refused
    /// by a card that said which it was waits until it says so again.
    fn goes_with_the_card(&self, kept: &Kept) -> bool {
        let only_a_word = matches!(kept.kind, Kind::Unseen(_));
        if self.unreadable && !kept.lost_id && !only_a_word {
            return false;
        }
        let there = crate::persist::read_sav(&self.root, kept.platform, &kept.stem);
        let there = match there {
            Ok(Some(there)) => there,
            Ok(None) => {
                let whole = crate::root::saves_dir(&self.root).is_dir();
                let sign = whole && kept.lost_id && kept.was == Some(None);
                return sign && !self.has_another_state(kept);
            }
            Err(_) => return false,
        };
        let landed = kept.kind == Kind::Sav && there == *kept.bytes;
        landed || kept.was == Some(Some(print(&there)))
    }

    /// The card has a resume state in place of `kept`, not the one there as it was refused.
    fn has_another_state(&self, kept: &Kept) -> bool {
        let (Kind::Resume(core), Some(over)) = (kept.kind, kept.over) else {
            return false;
        };
        let there = crate::persist::read_resume(&self.root, kept.platform, core, &kept.stem);
        matches!(there, Ok(Some(there)) if there != *kept.bytes && over != Some(print(&there)))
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
            self.let_go_landed(all);
            return vec![false; all.len()];
        };
        if all.is_empty() && self.ours.is_empty() && self.unread_words.is_empty() {
            return Vec::new();
        }
        let names: Vec<_> = all.iter().map(|k| name_of(&card, k)).collect();
        let mut safe = vec![false; all.len()];
        let (mut saves, mut states) = (0, 0);
        let is_state = |k: &Kept| k.kind.is_state();
        let order = (0..all.len()).filter(|i| !is_state(&all[*i]));
        for i in order.chain((0..all.len()).filter(|i| is_state(&all[*i]))) {
            let (kept, len) = (&all[i], all[i].bytes.len() as u64);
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
            let there = self.ours.get(&names[i]);
            let room = there.is_some_and(|f| f.holds(&head(&card, &[], kept), kept))
                || self.reachable(state, len) != Some(false);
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
                Err(e) => eprintln!("slot: shelter: {}: {e}", sav_name(kept)),
            }
        }
        // Said once: it is gone, or written over, unless it still waits for that.
        for name in std::mem::take(&mut self.unread_words) {
            let at = names.iter().position(|n| *n == name);
            if !at.map_or_else(|| self.remove(&name), |i| safe[i]) {
                self.unread_words.insert(name);
            }
        }
        // One that changed its name here and found no room keeps the file it had. A word has no
        // bytes to be known by: it is by the name it had.
        let keeps = |kept: &Kept, name: &str, file: &OnDisk| match kept.kind {
            Kind::Unseen(_) => name == name_of(file.card(), kept),
            _ => Arc::ptr_eq(&kept.bytes, &file.bytes),
        };
        let still_wanted = |name: &str, file: &OnDisk| {
            (0..all.len()).any(|i| !safe[i] && keeps(&all[i], name, file))
        };
        let gone: Vec<_> = self
            .ours
            .iter()
            .filter(|(name, file)| !names.contains(*name) && !still_wanted(name, file))
            .map(|(name, _)| name.clone())
            .collect();
        if gone.is_empty() {
            return safe;
        }
        // Gone from here only if the card really has it: a card pulled out leaves a folder that
        // may take writes too. The next start will tell.
        if !matches!(read_id(&self.root), Ok(Some(id)) if id == card) {
            eprintln!("slot: shelter: the card is not the one it was, nothing let go");
            // One that gave way is kept under another name by now: back as it was, it would
            // undo the save made without it.
            let kept = |file: &OnDisk| {
                (0..all.len()).any(|i| safe[i] && Arc::ptr_eq(&all[i].bytes, &file.bytes))
            };
            for name in gone {
                if self.ours.get(&name).is_some_and(kept) {
                    self.remove(&name);
                } else {
                    self.ours.remove(&name);
                }
            }
            return safe;
        }
        for name in gone {
            self.remove(&name);
        }
        safe
    }

    /// Takes away what the card was given back though it has no identity: the next start would
    /// find it older than the card's, and say it is missing or put it back.
    /// `all` is what is still held: what is not in there, nor anything in its place, is over. The
    /// card has it, a newer one, or its copy.
    fn let_go_landed(&mut self, all: &[Kept]) {
        if self.nameless.is_empty() || !(self.mounted)(&self.root) {
            return;
        }
        for (name, kept) in std::mem::take(&mut self.nameless) {
            let same = |k: &Kept| k.kind == kept.kind && game(k) == game(&kept);
            let over = !all.iter().any(same);
            let there = match kept.kind {
                _ if over => Ok(None),
                Kind::Unseen(_) => Ok(None),
                Kind::Resume(core) | Kind::AsideState(core) => {
                    crate::persist::read_resume(&self.root, kept.platform, core, &kept.stem)
                }
                Kind::Sav | Kind::Aside => {
                    crate::persist::read_sav(&self.root, kept.platform, &kept.stem)
                }
            };
            let landed = matches!(there, Ok(Some(there)) if there == *kept.bytes);
            // Another save of the same game may have taken that name since.
            let its_own = self.ours.get(&name).is_some_and(|f| f.bytes == kept.bytes);
            if its_own && !((over || landed) && self.remove(&name)) {
                self.nameless.push((name, kept));
            }
        }
    }

    fn write(&mut self, name: &str, card: &str, kept: &Kept) -> Result<()> {
        let head = head(card, &[], kept);
        if self.ours.get(name).is_some_and(|f| f.holds(&head, kept)) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        if self.unread.contains(name) {
            self.set_aside(name)?;
            self.unread.remove(name);
        }
        let file = whole(&head, &kept.bytes);
        let state = kept.kind.is_state();
        loop {
            match self.write_file(name, &file) {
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
        let bytes = kept.bytes.clone();
        self.ours.insert(name.to_owned(), OnDisk { head, bytes });
        Ok(())
    }

    /// Whether `len` has its room once all that may be given up is. `None` when the room is not
    /// known.
    fn reachable(&self, state: bool, len: u64) -> Option<bool> {
        let space = (self.space)(&self.dir);
        let others = self.others.iter().filter(|o| o.gives_way(state));
        let states = self.ours.values().filter(|f| !state && f.is_state());
        let gives: u64 =
            others.map(|o| o.len).sum::<u64>() + states.map(|f| f.bytes.len() as u64).sum::<u64>();
        (space.total > 0).then(|| space.free + gives >= RESERVE + len)
    }

    /// Whether giving something up makes the room `len` is short of. Not known is no: what goes
    /// is another card's.
    fn would_fit(&self, state: bool, len: u64) -> bool {
        let short = (self.space)(&self.dir).free < RESERVE + len;
        short && self.reachable(state, len) == Some(true)
    }

    fn write_file(&self, name: &str, file: &[u8]) -> Result<()> {
        let room = (self.space)(&self.dir).without(RESERVE);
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
        self.remove(&other.name);
        true
    }

    /// This card's resume states leave their room to a save. Whether there were any.
    fn drop_states(&mut self) -> bool {
        let states: Vec<_> = self
            .ours
            .iter()
            .filter(|(_, f)| f.is_state())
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

fn sav_name(kept: &Kept) -> String {
    crate::persist::sav_name(kept.platform, &kept.stem)
}

fn is_full(e: &Error) -> bool {
    matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

/// The same file for the same thing, so the newest takes the place of the one before.
fn name_of(card: &str, kept: &Kept) -> String {
    let (kind, core) = kind_words(kept.kind);
    let mut of = Sha256::new();
    for part in [card, kind, core, kept.platform.dir_name(), &kept.stem] {
        of.update(part.as_bytes());
        of.update([0]);
    }
    if matches!(kept.kind, Kind::Aside | Kind::AsideState(_)) {
        of.update(print(&kept.bytes));
    }
    let ext = match kept.kind {
        Kind::Unseen(_) => EXT_UNSEEN,
        _ => EXT,
    };
    format!("{}.{ext}", &proto::hex(&of.finalize())[..32])
}

fn kind_words(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Sav => ("sav", "-"),
        Kind::Resume(core) => ("resume", core.as_str()),
        Kind::Aside => ("aside", "-"),
        Kind::AsideState(core) => (ASIDE_STATE, core.as_str()),
        Kind::Unseen(core) => (UNSEEN, core.as_str()),
    }
}

fn head(card: &str, copied: &[String], kept: &Kept) -> String {
    let (kind, core) = kind_words(kept.kind);
    let was = match &kept.was {
        None => "unknown".to_owned(),
        Some(None) => "none".to_owned(),
        Some(Some(print)) => proto::hex(print),
    };
    let mut ahead: Vec<_> = kept.ahead.iter().map(|c| c.as_str().to_owned()).collect();
    // Among the cores, where a slot from before this word passes over it.
    ahead.extend(kept.over.map(|over| match over {
        None => format!("{OVER}none"),
        Some(print) => format!("{OVER}{}", proto::hex(&print)),
    }));
    ahead.extend(kept.lost_id.then(|| LOST_ID.to_owned()));
    format!(
        "card {card}\ncopied {}\nkind {kind}\ncore {core}\nsystem {}\nwas {was}\nahead {}\nsize {}\nstem {}\n",
        copied.join(","),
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
fn parse(file: &[u8]) -> Option<(String, Vec<String>, Kept)> {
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
    let card = field("card")?.to_owned();
    let copied = words(field("copied")?);
    let (kind, core) = (field("kind")?, field("core")?);
    let kind = match kind {
        "sav" => Kind::Sav,
        "resume" => Kind::Resume(Core::parse(core)?),
        "aside" => Kind::Aside,
        ASIDE_STATE => Kind::AsideState(Core::parse(core)?),
        UNSEEN => Kind::Unseen(Core::parse(core)?),
        _ => return None,
    };
    let system = field("system")?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
    let was = match field("was")? {
        "unknown" => None,
        "none" => Some(None),
        hex => Some(Some(proto::unhex(hex)?.try_into().ok()?)),
    };
    let ahead = words(field("ahead")?);
    let over = ahead.iter().find_map(|w| match w.strip_prefix(OVER)? {
        "none" => Some(None),
        hex => Some(Some(proto::unhex(hex)?.try_into().ok()?)),
    });
    let lost_id = ahead.iter().any(|w| w == LOST_ID);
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
        lost_id,
        bytes: Arc::new(bytes.to_vec()),
    };
    Some((card, copied, kept))
}

/// The game a damaged file still names.
fn said_name(file: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&file[..file.len().min(2048)]).into_owned();
    let stem = head.lines().find_map(|l| l.strip_prefix("stem "))?;
    (!stem.is_empty() && !stem.contains(char::REPLACEMENT_CHARACTER)).then(|| format!("{stem}.sav"))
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
    let there = std::fs::read_to_string(mounts).is_ok_and(|m| mounted_in(&m, &real));
    if !there {
        eprintln!("slot: shelter: {}: no card mounted there", root.display());
    }
    there
}

#[cfg(not(target_os = "linux"))]
fn mounted(_root: &Path) -> bool {
    true
}
