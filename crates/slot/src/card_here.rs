//! Which card is in: the one slot started with, none, or another one put in its place.

use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};

use slot_store::atomic_write;

use crate::save_shelter::{print, Place, Print};
use crate::sync::proto;

pub(crate) const CARD_ID: &str = "Config/card-id.txt";

/// Why nothing goes on what is there now, nor is read from it.
#[derive(Debug)]
pub enum Away {
    /// No card: the folder it was on may still take writes.
    Out,
    /// It says that it is another one.
    Another,
    /// Nothing tells it any more: another one, or the first with its identity lost.
    Nameless,
    /// Which card it is cannot be read: it may be for a moment.
    Unknown(Error),
}

impl Away {
    /// For the alarm.
    pub fn cause(&self) -> &'static str {
        match self {
            Away::Out => "card removed",
            Away::Another => "wrong card",
            // The only card of a console may well be the one that lost it.
            Away::Nameless | Away::Unknown(_) => "card error",
        }
    }
}

impl std::fmt::Display for Away {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Away::Out => f.write_str("the card is out"),
            Away::Another => f.write_str("another card is in"),
            Away::Nameless => f.write_str("nothing tells which card is in"),
            Away::Unknown(e) => write!(f, "{CARD_ID}: {e}"),
        }
    }
}

impl std::error::Error for Away {}

impl From<Away> for Error {
    fn from(away: Away) -> Error {
        Error::other(away)
    }
}

/// The number its maker gave a card, known by its print alone. It names one thing somebody owns:
/// no `Debug`, so that it never ends up in a log.
#[derive(Clone, PartialEq)]
pub struct Serial(Print);

impl Serial {
    /// From what the system reads on the card. All zeros is a card without one.
    pub fn of(read: &str) -> Option<Serial> {
        let read = read.trim();
        let good = read.len() == 32 && read.bytes().all(|b| b.is_ascii_hexdigit());
        let good = good && read.bytes().any(|b| b != b'0');
        good.then(|| Serial(print(read.to_ascii_lowercase().as_bytes())))
    }

    pub(crate) fn hex(&self) -> String {
        proto::hex(&self.0)
    }

    pub(crate) fn from_hex(hex: &str) -> Option<Serial> {
        Some(Serial(proto::unhex(hex)?.try_into().ok()?))
    }
}

/// The serial number of the card `root` is on.
#[cfg(target_os = "linux")]
pub(crate) fn serial(root: &Path) -> Option<Serial> {
    use std::os::unix::fs::MetadataExt;
    let dev = std::fs::metadata(root).ok()?.dev();
    let (major, minor) = (libc::major(dev), libc::minor(dev));
    serial_at(&Path::new("/sys/dev/block").join(format!("{major}:{minor}")))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn serial(_root: &Path) -> Option<Serial> {
    None
}

/// `node` is a partition of the card, or the whole of it. A link: the system is to follow its
/// `..`, not the path.
pub fn serial_at(node: &Path) -> Option<Serial> {
    let read = |cid: &str| std::fs::read_to_string(node.join(cid)).ok();
    ["../device/cid", "device/cid"]
        .into_iter()
        .find_map(|cid| Serial::of(&read(cid)?))
}

/// What tells a card from another.
#[derive(Clone, Default, PartialEq)]
pub struct Marks {
    /// Its [`CARD_ID`].
    pub(crate) name: Option<String>,
    pub(crate) serial: Option<Serial>,
}

impl Marks {
    pub(crate) fn is_blank(&self) -> bool {
        self.name.is_none() && self.serial.is_none()
    }

    /// `self`, and from `other` what it lacks.
    pub(crate) fn or(&self, other: &Marks) -> Marks {
        Marks {
            name: self.name.clone().or_else(|| other.name.clone()),
            serial: self.serial.clone().or_else(|| other.serial.clone()),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum When {
    /// The console was off in between: a card copied to a bigger one is still that card.
    Start,
    /// Slot has been running since.
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Same {
    Its,
    Another,
    /// It was known, and nothing tells it any more.
    Lost,
    /// Nothing ever told it.
    Never,
}

/// Whether the card that had the marks `then` is the one that has `now`. The one place where
/// that is decided.
pub(crate) fn same(then: &Marks, now: &Marks, when: When) -> Same {
    fn agree<T: PartialEq>(then: &Option<T>, now: &Option<T>) -> Option<bool> {
        Some(then.as_ref()? == now.as_ref()?)
    }
    let name = agree(&then.name, &now.name);
    let serial = agree(&then.serial, &now.serial);
    if when == When::Running && [name, serial].contains(&Some(false)) {
        return Same::Another;
    }
    match name.or(serial) {
        Some(true) => Same::Its,
        Some(false) => Same::Another,
        None if then.is_blank() => Same::Never,
        None => Same::Lost,
    }
}

/// The card that was in as slot started, and where it is mounted.
#[derive(Clone)]
pub struct Here {
    root: PathBuf,
    /// Blank when nothing told it: any card there passes for it.
    marks: Marks,
    mounted: fn(&Path) -> bool,
    serial: fn(&Path) -> Option<Serial>,
}

impl Here {
    /// `None` without a card there: nothing could be told of it later.
    pub(crate) fn now(place: &Place, root: &Path, name: Option<String>) -> Option<Here> {
        if !(place.mounted)(root) {
            eprintln!("slot: shelter: {}: no card mounted there", root.display());
            return None;
        }
        Some(Here {
            root: root.to_owned(),
            marks: Marks {
                name,
                serial: (place.serial)(root),
            },
            mounted: place.mounted,
            serial: place.serial,
        })
    }

    pub(crate) fn marks(&self) -> &Marks {
        &self.marks
    }

    pub(crate) fn out(&self) -> bool {
        !(self.mounted)(&self.root)
    }

    /// Looked up each time: a card changes hands without a word.
    pub fn check(&self) -> std::result::Result<(), Away> {
        if self.out() {
            return Err(Away::Out);
        }
        let (name, failed) = match read_id(&self.root) {
            Ok(name) => (name, None),
            Err(e) => (None, Some(e)),
        };
        let now = Marks {
            name,
            serial: (self.serial)(&self.root),
        };
        match same(&self.marks, &now, When::Running) {
            Same::Its | Same::Never => Ok(()),
            Same::Another => Err(Away::Another),
            Same::Lost => Err(failed.map_or(Away::Nameless, Away::Unknown)),
        }
    }

    /// Gives a card without a name `name`, unless it got one meanwhile. [`Self`] from there on.
    pub(crate) fn named(&self, name: String) -> Result<Here> {
        self.check()?;
        if read_id(&self.root)?.is_some() {
            return Err(Error::other("it has a name by now"));
        }
        write_id(&self.root, &name)?;
        let mut here = self.clone();
        here.marks.name = Some(name);
        Ok(here)
    }

    pub fn gone(&self) -> bool {
        self.check().is_err()
    }
}

/// Which card this is, `None` the first time it is seen or when that is lost.
pub(crate) fn known_id(root: &Path) -> Result<Option<String>> {
    let mut read = read_id(root);
    for _ in 0..2 {
        if read.is_err() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            read = read_id(root);
        }
    }
    read
}

fn write_id(root: &Path, id: &str) -> Result<()> {
    let path = root.join(CARD_ID);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_write(&path, id.as_bytes())
}

fn read_id(root: &Path) -> Result<Option<String>> {
    const LEN: usize = 32;
    let mut id = Vec::new();
    match std::fs::File::open(root.join(CARD_ID)) {
        // Whatever the card holds under that name, no more than an identity and a line end.
        Ok(f) => f.take(LEN as u64 + 2).read_to_end(&mut id)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let id = id.trim_ascii();
    let good = id.len() == LEN && id.iter().all(u8::is_ascii_hexdigit);
    Ok(good.then(|| String::from_utf8_lossy(id).into_owned()))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use slot_store::{Core, Platform, SlotState};

    use super::*;
    use crate::card_log::CardWrites;
    use crate::held_saves::{HeldSaves, Job, Resume};
    use crate::persist;
    use crate::save_shelter::{Kept, Kind, Shelter};

    mod serial;

    const GBA: Platform = Platform::Gba;

    thread_local! {
        static ASKED: Cell<u32> = const { Cell::new(0) };
    }

    /// A card has a file at its root that the bare folder it is mounted on has not.
    fn has_a_card(root: &Path) -> bool {
        ASKED.set(ASKED.get() + 1);
        root.join("a-card").exists()
    }

    /// Made up, and none without that file.
    fn numbered(root: &Path) -> Option<Serial> {
        Serial::of(&std::fs::read_to_string(root.join("number")).ok()?)
    }

    /// A console, the card it started with in it.
    struct Console {
        d: tempfile::TempDir,
        held: HeldSaves,
        card: CardWrites,
    }

    impl Console {
        fn new() -> Self {
            Self::starting(|_| {}, true)
        }

        fn starting(first: impl FnOnce(&Path), lasting: bool) -> Self {
            let d = tempfile::tempdir().unwrap();
            let c = Console { d, held: HeldSaves::default(), card: CardWrites::default() };
            c.insert_new();
            persist::write_sav(&c.root(), GBA, "Emerald", &[1; 32]).unwrap();
            persist::write_resume(&c.root(), GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
            first(&c.root());
            c.held.open_shelter(&c.place(lasting), &c.root(), &c.card);
            // The game is put in: it starts from what the card has.
            let core = Core::Mgba;
            assert_eq!(c.held.sav(GBA, "Emerald", &c.card), None);
            let there = persist::read_sav(&c.root(), GBA, "Emerald").unwrap();
            c.held.saw(GBA, "Emerald", there.as_deref());
            assert_eq!(c.held.resume(GBA, core, "Emerald", &c.card), None);
            if persist::read_resume(&c.root(), GBA, core, "Emerald").unwrap().is_some() {
                c.held.read_resume(&c.root(), GBA, core, "Emerald", Ok(()), &c.card);
            }
            c
        }

        fn place(&self, lasting: bool) -> Place {
            let dir = self.d.path().join("slot-saves");
            Place { mounted: has_a_card, serial: numbered, lasting, ..Place::sound(dir) }
        }

        fn root(&self) -> PathBuf {
            self.d.path().join("card")
        }

        /// The card goes out, the folder it was mounted on stays.
        fn pull_out(&self, to: &str) {
            std::fs::rename(self.root(), self.d.path().join(to)).unwrap();
            std::fs::create_dir(self.root()).unwrap();
        }

        fn insert_new(&self) {
            crate::root::ensure(&self.root());
            std::fs::write(self.root().join("a-card"), b"").unwrap();
        }

        fn put_back(&self, from: &str) {
            std::fs::remove_dir_all(self.root()).unwrap();
            std::fs::rename(self.d.path().join(from), self.root()).unwrap();
        }

        /// The first card out, another one in: its own games go by the same name.
        fn swap(&self, id: Id) {
            self.pull_out("first");
            self.insert_new();
            let root = self.root();
            persist::write_sav(&root, GBA, "Emerald", &[9; 32]).unwrap();
            persist::write_resume(&root, GBA, Core::Mgba, "Emerald", &[8; 64]).unwrap();
            std::fs::write(root.join("Config/slot.state"), b"its own").unwrap();
            id.give(&root);
        }

        fn play(&self, sav: u8, state: u8) -> bool {
            let resume = Resume::Write(vec![state; 64]);
            self.held.write(self.job(Some(vec![sav; 32]), resume), &self.card).ok
        }

        fn job(&self, sav: Option<Vec<u8>>, resume: Resume) -> Job {
            Job {
                root: self.root(),
                platform: GBA,
                core: Core::Mgba,
                stem: "Emerald".into(),
                sav,
                resume,
                verb: "test",
            }
        }

        fn on_card(&self) -> (Option<u8>, Option<u8>) {
            let root = self.root();
            let sav = persist::read_sav(&root, GBA, "Emerald").unwrap();
            let resume = persist::read_resume(&root, GBA, Core::Mgba, "Emerald").unwrap();
            (sav.map(|b| b[0]), resume.map(|b| b[0]))
        }

        fn cause(&self) -> &'static str {
            self.held.failing().expect("nothing is said").1
        }

        fn sheltered(&self) -> usize {
            std::fs::read_dir(self.d.path().join("slot-saves")).map_or(0, |d| d.count())
        }

        /// All is on the card in now, and nothing is said any more.
        fn all_landed(&self, sav: u8, state: u8) {
            assert!(self.held.retry(&self.card), "still held");
            assert_eq!(self.on_card(), (Some(sav), Some(state)));
            assert!(!self.card.failing(), "{:?}", self.card.last_error());
            assert_eq!(self.held.failing(), None);
            assert_eq!(self.sheltered(), 0);
        }
    }

    /// What the other card has for an identity.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Id {
        Own,
        Missing,
        Damaged,
        Unreadable,
    }

    impl Id {
        const ALL: [Id; 4] = [Id::Own, Id::Missing, Id::Damaged, Id::Unreadable];

        fn give(self, root: &Path) {
            let id = root.join(CARD_ID);
            match self {
                Id::Own => std::fs::write(id, [b'b'; 32]).unwrap(),
                Id::Missing => {}
                Id::Damaged => std::fs::write(id, b"b").unwrap(),
                Id::Unreadable => std::fs::create_dir(id).unwrap(),
            }
        }

        fn cause(self) -> &'static str {
            match self {
                Id::Own => "wrong card",
                _ => "card error",
            }
        }
    }

    /// Every file of the card.
    fn all(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut dirs = vec![root.to_owned()];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                match path.is_dir() {
                    true => dirs.push(path),
                    false => {
                        let bytes = std::fs::read(&path).unwrap();
                        out.insert(path, bytes);
                    }
                }
            }
        }
        out
    }

    /// The game goes on with another card in, whatever that one says of itself: nothing of it
    /// changes, and the first card gets it all once it is back.
    #[test]
    fn a_game_played_on_waits_for_its_own_card() {
        for id in Id::ALL {
            let c = Console::new();
            c.swap(id);
            let before = all(&c.root());
            for turn in 3..6 {
                assert!(!c.play(turn, turn + 1), "{id:?}: said to be on the card");
                assert!(!c.held.retry(&c.card), "{id:?}");
            }
            assert!(all(&c.root()) == before, "{id:?}: the other card was written");
            assert!(!c.held.exposed(), "{id:?}: nowhere but in memory");
            assert_eq!(c.cause(), id.cause(), "{id:?}");
            assert!(c.card.failing(), "{id:?}: no alarm");
            c.put_back("first");
            c.all_landed(5, 6);
        }
    }

    /// Refused by the first card, then tried again with the other in.
    #[test]
    fn a_held_save_waits_for_its_own_card() {
        for id in Id::ALL {
            let c = Console::new();
            // A file where the copies go: the blank save wants one of the card's.
            std::fs::write(c.root().join("Backups"), b"").unwrap();
            c.play(0, 6);
            assert!(c.held.failing().is_some(), "setup: the card took it");
            c.swap(id);
            let before = all(&c.root());
            assert!(!c.held.retry(&c.card), "{id:?}");
            assert!(all(&c.root()) == before, "{id:?}: the other card was written");
            assert_eq!(c.cause(), id.cause(), "{id:?}");
            c.put_back("first");
            std::fs::remove_file(c.root().join("Backups")).unwrap();
            assert!(c.held.retry(&c.card));
            assert_eq!(c.on_card().0, Some(0));
            assert!(!c.card.failing());
        }
    }

    /// Nothing was known of the save there as it was refused: that is no leave to go over the
    /// one of another card, were it copied first.
    #[test]
    fn a_save_refused_by_a_card_that_did_not_read_waits_for_it() {
        for id in Id::ALL {
            let c = Console::new();
            let held = HeldSaves::default();
            held.open_shelter(&c.place(true), &c.root(), &c.card);
            let sav = c.root().join(persist::sav_name(GBA, "Emerald"));
            std::fs::remove_file(&sav).unwrap();
            std::fs::create_dir_all(sav.join("sector")).unwrap();
            // Nor can it be copied or moved out of the way.
            std::fs::write(c.root().join("Backups"), b"").unwrap();
            held.write(c.job(Some(vec![7; 32]), Resume::Keep), &c.card);
            assert!(!held.is_empty(), "setup: the card took it");
            c.swap(id);
            let before = all(&c.root());
            assert!(!held.retry(&c.card), "{id:?}");
            assert!(all(&c.root()) == before, "{id:?}: the other card was written");
            c.put_back("first");
            std::fs::remove_dir_all(&sav).unwrap();
            std::fs::remove_file(c.root().join("Backups")).unwrap();
            assert!(held.retry(&c.card));
            assert_eq!(c.on_card().0, Some(7));
        }
    }

    /// The slot is not said empty on a card that never had the game in, even with nothing of the
    /// game to write.
    #[test]
    fn an_eject_leaves_another_card_as_it_is() {
        for id in Id::ALL {
            for sav in [None, Some(vec![5; 32])] {
                let c = Console::new();
                c.swap(id);
                let before = all(&c.root());
                let job = c.job(sav, Resume::Keep);
                assert!(!c.held.eject(job, &SlotState::default(), &c.card), "{id:?}");
                assert!(all(&c.root()) == before, "{id:?}: the other card was written");
                assert!(c.card.failing());
            }
        }
    }

    #[test]
    fn a_card_put_back_gets_what_it_missed() {
        let c = Console::new();
        c.pull_out("first");
        assert!(!c.play(3, 4));
        assert!(!c.held.retry(&c.card));
        assert_eq!(c.cause(), "card removed");
        assert!(all(&c.root()).is_empty(), "written where the card was");
        c.put_back("first");
        c.all_landed(3, 4);
        // Another in between changes nothing to that.
        c.swap(Id::Own);
        assert!(!c.play(5, 6));
        assert_eq!(c.cause(), "wrong card");
        c.put_back("first");
        c.all_landed(5, 6);
    }

    /// Slot stopped with the other card in: the first one still gets its own at a next start.
    #[test]
    fn the_first_card_gets_its_save_at_a_later_start() {
        let c = Console::new();
        c.swap(Id::Own);
        c.play(3, 4);
        assert_eq!(c.sheltered(), 2);
        c.put_back("first");
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(&c.place(true), &c.root(), &card);
        assert!(held.is_empty() && held.missing().is_none());
        assert_eq!(c.on_card(), (Some(3), Some(4)));
    }

    /// Its identity does not read for a moment: nothing is written until it does.
    #[test]
    fn an_identity_that_does_not_read_for_a_moment_is_waited_for() {
        let c = Console::new();
        let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
        std::fs::rename(&id, &away).unwrap();
        std::fs::create_dir(&id).unwrap();
        assert!(!c.play(3, 4));
        assert_eq!(c.on_card(), (Some(1), Some(2)));
        assert_eq!(c.cause(), "card error");
        std::fs::remove_dir(&id).unwrap();
        std::fs::rename(&away, &id).unwrap();
        c.all_landed(3, 4);
    }

    /// A game opened without its save stays on the alarm: another card's says nothing of it.
    #[test]
    fn a_save_that_did_not_read_is_not_found_on_another_card() {
        let c = Console::new();
        let e = std::io::Error::other("no answer");
        c.held.read_sav(&c.root(), GBA, "Emerald", Err(&e), &c.card);
        c.swap(Id::Own);
        c.held.read_again(None, &c.card);
        assert!(c.held.unread(), "read on the other card");
        c.put_back("first");
        c.held.read_again(None, &c.card);
        assert!(!c.held.unread() && !c.card.failing());
    }

    /// The first card never got an identity: it is written as it always was.
    #[test]
    fn a_card_that_never_had_an_identity_is_still_written() {
        let no_place_for_one = |root: &Path| {
            std::fs::create_dir(root.join(CARD_ID)).unwrap();
        };
        let c = Console::starting(no_place_for_one, true);
        assert!(c.play(3, 4));
        assert_eq!(c.on_card(), (Some(3), Some(4)));
        // Nowhere to keep saves: none is drawn for the card.
        let c = Console::starting(|_| {}, false);
        assert!(!c.root().join(CARD_ID).exists(), "setup");
        assert!(c.play(3, 4));
        assert_eq!(c.on_card(), (Some(3), Some(4)));
    }

    /// Nowhere to keep saves, but a card that says which it is.
    #[test]
    fn a_known_card_is_told_from_another_without_a_shelter() {
        let known = |root: &Path| std::fs::write(root.join(CARD_ID), [b'a'; 32]).unwrap();
        let c = Console::starting(known, false);
        assert!(c.play(3, 4));
        c.swap(Id::Own);
        let before = all(&c.root());
        assert!(!c.play(5, 6));
        assert!(all(&c.root()) == before, "the other card was written");
        assert_eq!(c.cause(), "don't turn off");
        c.put_back("first");
        assert!(c.held.retry(&c.card));
        assert_eq!(c.on_card(), (Some(5), Some(6)));
    }

    /// How the card loses its identity while a game is played.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Loss {
        Erased,
        Damaged,
        Unreadable,
    }

    impl Loss {
        const ALL: [Loss; 3] = [Loss::Erased, Loss::Damaged, Loss::Unreadable];

        fn hits(self, root: &Path) {
            let id = root.join(CARD_ID);
            std::fs::remove_file(&id).unwrap();
            match self {
                Loss::Erased => {}
                Loss::Damaged => std::fs::write(id, b"\0\xffz").unwrap(),
                Loss::Unreadable => std::fs::create_dir(id).unwrap(),
            }
        }
    }

    /// What the card has of the game as it is put in: a save and a resume state, that state
    /// alone, or nothing.
    const HAD: [(bool, bool); 3] = [(true, true), (false, true), (false, false)];
    /// What the game then gives: a save, a resume state, or both.
    const GIVES: [(bool, bool); 3] = [(true, false), (false, true), (true, true)];

    fn grid(mut each: impl FnMut(&str, Loss, (bool, bool), (bool, bool))) {
        for loss in Loss::ALL {
            for had in HAD {
                for gives in GIVES {
                    each(&format!("{loss:?}, had {had:?}, gives {gives:?}"), loss, had, gives);
                }
            }
        }
    }

    /// A game played on after its own card lost its identity: all of it is held.
    fn lost(what: &str, loss: Loss, had: (bool, bool), gives: (bool, bool)) -> Console {
        let c = Console::starting(
            |root| {
                let state = crate::root::saves_dir(root).join("GBA/Emerald.sav");
                if !had.0 {
                    std::fs::remove_file(state).unwrap();
                }
                if !had.1 {
                    std::fs::remove_dir_all(root.join("States")).unwrap();
                }
            },
            true,
        );
        loss.hits(&c.root());
        let before = c.on_card();
        for turn in [3, 5] {
            let resume = match gives.1 {
                true => Resume::Write(vec![turn + 1; 64]),
                false => Resume::Keep,
            };
            let job = c.job(gives.0.then(|| vec![turn; 32]), resume);
            assert!(!c.held.write(job, &c.card).ok, "{what}: setup");
        }
        assert!(!c.held.exposed(), "{what}: nowhere but in memory");
        assert_eq!(c.on_card(), before, "{what}: setup");
        c
    }

    impl Console {
        fn restart(&mut self) {
            (self.held, self.card) = Default::default();
            self.held.open_shelter(&self.place(true), &self.root(), &self.card);
        }

        /// All that is said, in turn.
        fn said(&self) -> Vec<(Option<String>, &'static str)> {
            let next = || {
                let missing = self.held.missing()?;
                self.held.let_go_missing();
                Some((missing.file, missing.cause))
            };
            std::iter::from_fn(next).collect()
        }

        /// The first byte of each copy in `Backups/saves`, saves then resume states.
        fn copies(&self) -> (Vec<u8>, Vec<u8>) {
            let mut out = (Vec::new(), Vec::new());
            for (path, bytes) in all(&self.root()) {
                let path = path.to_string_lossy().replace('\\', "/");
                match path.contains("/Backups/saves/") {
                    true if path.contains("/States/") => out.1.push(bytes[0]),
                    true => out.0.push(bytes[0]),
                    false => {}
                }
            }
            out
        }
    }

    fn in_backups() -> Vec<(Option<String>, &'static str)> {
        vec![(Some("Emerald.sav".into()), "in Backups/saves")]
    }

    /// The card has no number either: nothing tells it is the one. Whatever it has stays, and
    /// what was held is in `Backups`, said once.
    #[test]
    fn what_a_card_no_longer_known_missed_goes_to_backups_and_is_said() {
        for contested in [false, true] {
            grid(|what, loss, had, gives| {
                let mut c = lost(what, loss, had, gives);
                if contested {
                    persist::write_sav(&c.root(), GBA, "Emerald", &[9; 32]).unwrap();
                }
                let there = c.on_card();
                c.restart();
                assert_eq!(c.on_card(), there, "{what}");
                let of = |given: bool, byte: u8| Vec::from_iter(given.then_some(byte));
                assert_eq!(c.copies(), (of(gives.0, 5), of(gives.1, 6)), "{what}");
                assert_eq!(c.said(), in_backups(), "{what}");
                c.restart();
                assert_eq!(c.on_card(), there, "{what}");
                assert_eq!(c.said(), [], "{what}: said again");
            });
        }
    }

    /// No room for that copy: it is said as it is, and made once there is some.
    #[test]
    fn a_copy_the_card_refuses_is_made_at_a_later_start() {
        grid(|what, loss, had, gives| {
            let mut c = lost(what, loss, had, gives);
            persist::write_sav(&c.root(), GBA, "Emerald", &[9; 32]).unwrap();
            let backups = c.root().join("Backups");
            std::fs::write(&backups, b"").unwrap();
            // With a number, or that copy is made of a save alone.
            let numbered = !gives.0;
            if numbered {
                std::fs::write(c.root().join("number"), "b".repeat(32)).unwrap();
            }
            for start in 1..=2 {
                c.restart();
                let said = vec![(Some("Emerald.sav".into()), "card error")];
                assert_eq!(c.said(), said, "{what}, start {start}");
            }
            std::fs::remove_file(&backups).unwrap();
            c.restart();
            let of = |given: bool, byte: u8| Vec::from_iter(given.then_some(byte));
            // Nor is it given a name over one that does not read.
            let states = gives.1 && (numbered || loss == Loss::Unreadable);
            assert_eq!(c.copies(), (of(gives.0, 5), of(states, 6)), "{what}");
            assert_eq!(c.said(), in_backups(), "{what}");
        });
    }

    /// Refused by a full card that said which it was, then a card never seen is put in: that
    /// one has no save of the game, and is not given the first one's.
    #[test]
    fn a_new_card_does_not_pass_for_one_that_lost_its_identity() {
        let c = Console::starting(
            |root| std::fs::remove_dir_all(root.join("Saves/GBA")).unwrap(),
            true,
        );
        // No folder can be made there.
        std::fs::write(c.root().join("Saves/GBA"), b"").unwrap();
        assert!(!c.held.write(c.job(Some(vec![5; 32]), Resume::Keep), &c.card).ok);
        let mut c = c;
        c.pull_out("first");
        c.insert_new();
        c.restart();
        assert_eq!(c.on_card().0, None);
        assert_eq!(c.copies().0, [5]);
        assert_eq!(c.said(), in_backups());
        c.put_back("first");
        std::fs::remove_file(c.root().join("Saves/GBA")).unwrap();
        c.restart();
        assert_eq!(c.on_card().0, Some(5), "its own card");
    }

    /// Two cards lost theirs in the same game's first hours: neither is given the other's.
    #[test]
    fn two_cards_first_saves_are_both_copied_and_none_is_picked() {
        // The other's save, or the resume state of another save: the two do not go together.
        let others = [(Kind::Sav, (true, true)), (Kind::Resume(Core::Mgba), (true, false))];
        for (loss, (kind, gives)) in Loss::ALL.into_iter().flat_map(|l| others.map(|o| (l, o))) {
            let mut c = lost("two", loss, (false, false), gives);
            // The same, kept for a third card.
            let third = tempfile::tempdir().unwrap();
            crate::root::ensure(third.path());
            std::fs::write(third.path().join(CARD_ID), [b'c'; 32]).unwrap();
            let place = Place::sound(c.d.path().join("slot-saves"));
            let (mut shelter, _) = Shelter::open(&place, third.path());
            let first = Kept { was: Some(None), ..kept(kind, 7) };
            assert_eq!(shelter.keep(&[first]), [true]);
            c.restart();
            assert_eq!(c.on_card(), (None, None), "{loss:?}, {kind:?}");
            let (mut saves, states) = c.copies();
            saves.sort();
            let both = match kind {
                Kind::Sav => (vec![5, 7], vec![6]),
                _ => (vec![5], vec![7]),
            };
            assert_eq!((saves, states), both, "{loss:?}, {kind:?}");
            assert_eq!(c.said(), in_backups(), "{loss:?}");
        }
    }

    fn kept(kind: Kind, byte: u8) -> Kept {
        Kept {
            kind,
            platform: GBA,
            stem: "Emerald".into(),
            was: None,
            ahead: Vec::new(),
            over: None,
            bytes: std::sync::Arc::new(vec![byte; 32]),
        }
    }

    /// What had given way to the card's own still gets its copy, once.
    #[test]
    fn a_copy_that_was_owed_is_made_once_whatever_becomes_of_the_identity() {
        for loss in Loss::ALL {
            let mut c = Console::new();
            let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
            let was = Some(Some(crate::save_shelter::print(&[1; 32])));
            let aside = Kept { was, ..kept(Kind::Aside, 7) };
            assert_eq!(shelter.keep(&[aside]), [true]);
            loss.hits(&c.root());
            c.restart();
            assert_eq!(c.on_card(), (Some(1), Some(2)), "{loss:?}");
            assert_eq!(c.copies().0, [7], "{loss:?}");
            assert_eq!(c.said(), in_backups(), "{loss:?}");
            c.restart();
            assert_eq!(c.copies().0, [7], "{loss:?}");
            assert_eq!(c.said(), [], "{loss:?}: said again");
        }
    }

    /// The copy in the console goes once the card has the save, and only from the word of that
    /// very card.
    #[test]
    fn a_kept_copy_stays_when_the_card_is_no_longer_the_same() {
        for id in Id::ALL {
            let c = Console::new();
            let place = c.place(true);
            let (mut shelter, _) = Shelter::open(&place, &c.root());
            assert_eq!(shelter.keep(&[kept(Kind::Sav, 7)]), [true]);
            c.swap(id);
            assert!(shelter.keep(&[]).is_empty());
            assert_eq!(c.sheltered(), 1, "{id:?}: let go on the word of another card");
            c.put_back("first");
            let (mut shelter, _) = Shelter::open(&place, &c.root());
            shelter.keep(&[]);
            assert_eq!(c.sheltered(), 0, "{id:?}");
        }
    }

    /// Neither the copy made as a link begins, nor the old ones that go for it.
    #[test]
    fn a_link_leaves_another_card_as_it_is() {
        for id in Id::ALL {
            for sav in [None, Some(vec![5; 32])] {
                let c = Console::new();
                c.swap(id);
                for day in 1..=20 {
                    let dir = format!("Backups/link/2020-01-{day:02}/Saves/GBA");
                    let dir = c.root().join(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(dir.join("Emerald.sav"), [day; 32]).unwrap();
                }
                let before = all(&c.root());
                let job = c.job(sav, Resume::Keep);
                assert_eq!(crate::link_save::begin(job, &c.held, &c.card), None, "{id:?}");
                assert!(all(&c.root()) == before, "{id:?}: the other card was written");
            }
        }
        let c = Console::new();
        let job = c.job(Some(vec![5; 32]), Resume::Keep);
        assert_eq!(crate::link_save::begin(job, &c.held, &c.card), Some(vec![5; 32]));
        assert!(c.root().join("Backups/link").is_dir(), "no copy on its own card");
    }

    #[test]
    fn a_refused_resume_state_is_moved_on_its_own_card_only() {
        let retire = |c: &Console| {
            let stamp = "2026-12-25 12.00.00";
            c.held.retire_resume(&c.root(), GBA, Core::Mgba, "Emerald", stamp)
        };
        for id in Id::ALL {
            let c = Console::new();
            c.swap(id);
            let before = all(&c.root());
            assert!(retire(&c).is_err(), "{id:?}");
            assert!(all(&c.root()) == before, "{id:?}: the other card was written");
        }
        let c = Console::new();
        let to = retire(&c).unwrap().expect("nothing was moved");
        assert_eq!(std::fs::read(to).unwrap(), [2; 64]);
        assert_eq!(c.on_card(), (Some(1), None));
    }

    /// Asked as something is written or tried again, never by what is asked at each frame,
    /// whatever is held or did not read by then.
    #[test]
    fn the_card_is_asked_which_it_is_only_to_write() {
        let c = Console::new();
        let asked = |what: &dyn Fn()| {
            ASKED.set(0);
            what();
            ASKED.get()
        };
        let each_frame = || {
            c.held.failing();
            c.held.exposed();
            c.held.unread();
            c.held.missing();
            c.held.is_empty();
        };
        assert_eq!(asked(&each_frame), 0);
        assert_eq!(asked(&|| assert!(c.held.retry(&c.card))), 0, "nothing to write");
        let write = asked(&|| assert!(c.play(3, 4)));
        c.swap(Id::Own);
        let refused = asked(&|| assert!(!c.play(5, 6)));
        let again = asked(&|| assert!(!c.held.retry(&c.card)));
        assert_eq!((write, refused, again), (3, 7, 7));
        let e = std::io::Error::other("no answer");
        c.held.read_sav(&c.root(), GBA, "Ruby", Err(&e), &c.card);
        assert!(!c.held.is_empty() && c.held.unread(), "setup");
        assert_eq!(asked(&each_frame), 0, "with something held, and something unread");
    }
}
