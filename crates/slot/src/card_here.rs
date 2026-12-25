//! Which card is in: the one slot started with, none, or another one put in its place.

use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};

use slot_store::atomic_write;

use crate::save_shelter::Place;

pub(crate) const CARD_ID: &str = "Config/card-id.txt";

/// Why nothing goes on what is there now, nor is read from it.
#[derive(Debug)]
pub enum Away {
    /// No card: the folder it was on may still take writes.
    Out,
    /// Another card, or one that no longer says which it is.
    Another,
    /// Which card it is cannot be read: it may be for a moment.
    Unknown(Error),
}

impl Away {
    /// For the alarm.
    pub fn cause(&self) -> &'static str {
        match self {
            Away::Out => "card removed",
            Away::Another => "not its card",
            Away::Unknown(_) => "card error",
        }
    }
}

impl std::fmt::Display for Away {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Away::Out => f.write_str("the card is out"),
            Away::Another => f.write_str("another card is in"),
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

/// The card that was in as slot started, and where it is mounted.
#[derive(Clone)]
pub struct Here {
    root: PathBuf,
    /// `None` when it never got an identity: any card there passes for it.
    id: Option<String>,
    mounted: fn(&Path) -> bool,
}

impl Here {
    /// `None` without a card there: nothing could be told of it later.
    pub fn now(place: &Place, root: &Path, id: Option<String>) -> Option<Here> {
        (place.mounted)(root).then(|| Here {
            root: root.to_owned(),
            id,
            mounted: place.mounted,
        })
    }

    /// Looked up each time: a card changes hands without a word.
    pub fn check(&self) -> std::result::Result<(), Away> {
        if !(self.mounted)(&self.root) {
            return Err(Away::Out);
        }
        let Some(id) = &self.id else {
            return Ok(());
        };
        match read_id(&self.root) {
            Ok(Some(there)) if there == *id => Ok(()),
            Ok(_) => Err(Away::Another),
            Err(e) => Err(Away::Unknown(e)),
        }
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

pub(crate) fn write_id(root: &Path, id: &str) -> Result<()> {
    let path = root.join(CARD_ID);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_write(&path, id.as_bytes())
}

pub(crate) fn read_id(root: &Path) -> Result<Option<String>> {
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

    const GBA: Platform = Platform::Gba;

    thread_local! {
        static ASKED: Cell<u32> = const { Cell::new(0) };
    }

    /// A card has a file at its root that the bare folder it is mounted on has not.
    fn has_a_card(root: &Path) -> bool {
        ASKED.set(ASKED.get() + 1);
        root.join("a-card").exists()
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
            c.held.saw(GBA, "Emerald", Some(&[1; 32]));
            assert_eq!(c.held.resume(GBA, core, "Emerald", &c.card), None);
            c.held.read_resume(&c.root(), GBA, core, "Emerald", Ok(()), &c.card);
            c
        }

        fn place(&self, lasting: bool) -> Place {
            let dir = self.d.path().join("slot-saves");
            Place { mounted: has_a_card, lasting, ..Place::sound(dir) }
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
                Id::Unreadable => "card error",
                _ => "not its card",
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
        assert_eq!(c.cause(), "not its card");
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

    /// Asked as something is written or tried again, never by what is asked at each frame.
    #[test]
    fn the_card_is_asked_which_it_is_only_to_write() {
        let c = Console::new();
        let asked = |what: &dyn Fn()| {
            ASKED.set(0);
            what();
            ASKED.get()
        };
        let idle = asked(&|| {
            c.held.failing();
            c.held.exposed();
            c.held.unread();
            c.held.missing();
            c.held.retry(&c.card);
        });
        assert_eq!(idle, 0);
        let write = asked(&|| assert!(c.play(3, 4)));
        c.swap(Id::Own);
        let refused = asked(&|| assert!(!c.play(5, 6)));
        let again = asked(&|| assert!(!c.held.retry(&c.card)));
        println!("asked: a write {write}, one refused {refused}, tried again {again}");
        assert!(write <= 4 && refused <= 16 && again <= 16);
    }
}
