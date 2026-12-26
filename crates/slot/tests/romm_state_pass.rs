//! The state a game was left at, shared by consoles through the server.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, UNIX_EPOCH};

use slot::romm::links::{note, Link};
use slot::romm::save_book;
use slot::romm::save_pack::{print_of, Part};
use slot::romm::save_place::Kind;
use slot::romm::save_send::Pass;
use slot::romm::state_api::{StateApi, There};
use slot::romm::state_book::{Book, STATES};
use slot::romm::state_pack::{head, pack, unpack, Of};
use slot::romm::state_pass::{name_of, States};
use slot::romm::ApiError;
use slot::save_shelter::{print, Print};
use slot::sync::files::MAX_FILE;
use slot_store::{Core, Moment, Platform, StateRing, PROTECTED_MAX, RING_MAX};
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";
/// 2026-01-01.
const JAN: u64 = 1_767_225_600;
const RUN: &dyn Fn() -> bool = &|| false;

type Event = Box<dyn FnOnce() + Send>;

/// Keeps one state a name, as RomM does.
#[derive(Default)]
struct Server {
    all: RefCell<Vec<(String, There, Vec<u8>)>>,
    clock: Cell<u64>,
    lists: Cell<usize>,
    fetched: Cell<usize>,
    sends: Cell<usize>,
    fails: RefCell<Option<ApiError>>,
    no_send: RefCell<Option<ApiError>>,
    /// Run while the content is on its way.
    meanwhile: RefCell<Option<Event>>,
}

impl StateApi for Server {
    fn list(&self, _: u64, label: &str) -> Result<Vec<There>, ApiError> {
        self.lists.set(self.lists.get() + 1);
        if let Some(e) = &*self.fails.borrow() {
            return Err(e.clone());
        }
        let all = self.all.borrow();
        let of_it = all.iter().filter(|(l, ..)| l == label);
        Ok(of_it.map(|(_, t, _)| t.clone()).collect())
    }

    fn content(&self, there: &There) -> Result<Vec<u8>, ApiError> {
        self.fetched.set(self.fetched.get() + 1);
        if let Some(event) = self.meanwhile.take() {
            event();
        }
        let all = self.all.borrow();
        Ok(all
            .iter()
            .find(|(_, t, _)| t.id == there.id)
            .unwrap()
            .2
            .clone())
    }

    fn send(&self, _: u64, label: &str, name: &str, state: &[u8]) -> Result<(), ApiError> {
        self.sends.set(self.sends.get() + 1);
        if let Some(e) = &*self.no_send.borrow() {
            return Err(e.clone());
        }
        self.add(label, name, state);
        Ok(())
    }
}

impl Server {
    fn add(&self, label: &str, name: &str, state: &[u8]) {
        self.clock.set(self.clock.get() + 100);
        let mut all = self.all.borrow_mut();
        all.retain(|(_, t, _)| t.name != name);
        let there = There {
            id: self.clock.get(),
            name: name.into(),
            size: state.len() as u64,
            at: JAN + self.clock.get(),
        };
        all.push((label.into(), there, state.to_vec()));
    }

    /// What `of` was left at on another console.
    fn left_at(&self, of: &Of, state: &[u8]) {
        self.add(
            &of.label(),
            &name_of("another"),
            &pack(of, JAN, state).unwrap(),
        );
    }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

struct Console {
    d: TempDir,
    states: States,
    me: String,
    platform: Platform,
    core: Core,
    stem: String,
    kind: Kind,
}

impl Console {
    fn with(me: &str, platform: Platform, file: &str, core: Core, kind: Kind) -> Console {
        let d = tempdir().unwrap();
        put(
            d.path(),
            &format!("Games/{}/{file}", platform.dir_name()),
            b"rom",
        );
        put(
            d.path(),
            &format!("System/{}", slot::core::dylib_name(core)),
            b"build 1",
        );
        let stem = file.rsplit_once('.').unwrap().0.to_string();
        let link = Link {
            rom_id: 7,
            size: 3,
            server: HERE.into(),
            platform,
            stem: stem.clone(),
        };
        note(d.path(), link).unwrap();
        let states = States::with_core(|| false);
        Console {
            d,
            states,
            me: name_of(me),
            platform,
            core,
            stem,
            kind,
        }
    }

    /// A game never left yet, already looked at once.
    fn gba(me: &str) -> Console {
        let mut c = Console::with(me, Platform::Gba, "Emerald.gba", Core::Mgba, Kind::Plain);
        assert_eq!(c.pass(&Server::default()), (Pass::Done, 0));
        c
    }

    fn root(&self) -> &Path {
        self.d.path()
    }

    fn sav(&self) -> String {
        let path = self.kind.path(self.platform, &self.stem);
        match self.kind {
            Kind::NeoGeo => path + ".nv",
            _ => path,
        }
    }

    /// The print of its save, holding `sav`.
    fn print(&self, sav: &[u8]) -> Print {
        match self.kind {
            Kind::NeoGeo => print_of(&[Part {
                name: "save.nv".into(),
                bytes: sav.to_vec(),
            }]),
            _ => print(sav),
        }
    }

    fn ring(&self) -> StateRing {
        StateRing::new(self.root(), self.platform, self.core, &self.stem)
    }

    /// Has the save `sav`, that the server has too.
    fn saved(&self, sav: &[u8]) {
        put(self.root(), &self.sav(), sav);
        let agreed = save_book::Agreed {
            print: self.print(sav),
            save_id: 1,
        };
        let mut book = save_book::Book::load(self.root());
        book.note(self.root(), HERE, 7, self.kind, agreed).unwrap();
    }

    fn left_at(&self, state: &[u8]) {
        self.ring().write_resume(state).unwrap();
    }

    /// What its states go with now.
    fn of(&self) -> Of {
        let build = std::fs::read(
            self.root()
                .join("System")
                .join(slot::core::dylib_name(self.core)),
        );
        Of {
            platform: self.platform,
            core: self.core,
            core_print: print(&build.unwrap()),
            rom_size: 3,
            save: std::fs::read(self.root().join(self.sav()))
                .ok()
                .map(|s| self.print(&s)),
        }
    }

    /// How the pass ended, and how many states came. The resume state is never touched.
    fn pass(&mut self, server: &Server) -> (Pass, usize) {
        self.pass_with(server, RUN)
    }

    fn pass_with(&mut self, server: &Server, halted: &dyn Fn() -> bool) -> (Pass, usize) {
        let before = self.ring().read_resume().unwrap();
        let pass = self
            .states
            .pass(self.d.path(), HERE, &self.me, server, halted);
        assert_eq!(self.ring().read_resume().unwrap(), before);
        (pass, self.states.took())
    }

    /// The states of the game, the newest first.
    fn states(&self) -> Vec<Vec<u8>> {
        let all = self.ring().list().unwrap();
        all.iter()
            .map(|e| std::fs::read(&e.state).unwrap())
            .collect()
    }
}

#[test]
fn a_state_goes_round_two_consoles_and_is_added_to_the_others() {
    let (server, mut a, mut b) = (Server::default(), Console::gba("a"), Console::gba("b"));
    for c in [&a, &b] {
        c.saved(b"save");
    }
    a.left_at(b"left by a");
    b.left_at(b"left by b before");
    b.ring()
        .push(b"kept by hand", b"", "2020-01-01_00-00-00")
        .unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.sends.get(), 1);
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    assert_eq!(
        b.states(),
        [b"left by a".to_vec(), b"kept by hand".to_vec()]
    );
    // Settled on both sides, theirs once it crossed.
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.states(), [b"left by b before"]);
    for c in [&mut a, &mut b] {
        assert_eq!(c.pass(&server), (Pass::Done, 0));
    }
    assert_eq!((server.sends.get(), server.fetched.get()), (2, 2));
}

/// Nothing clears them there: one a console, each in the place of its last.
#[test]
fn a_console_has_one_state_of_a_game_there() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    for state in [b"one", b"two"] {
        a.left_at(state);
        a.pass(&server);
    }
    assert_eq!(server.sends.get(), 2);
    let all = server.all.borrow();
    assert_eq!(all.len(), 1);
    let (label, there, packed) = &all[0];
    assert_eq!((label, &there.name), (&a.of().label(), &name_of("a")));
    assert_ne!(name_of("a"), name_of("b"));
    let (h, body) = head(packed).unwrap();
    assert_eq!(
        (&h.of, unpack(&h, body).unwrap()),
        (&a.of(), b"two".to_vec())
    );
    drop(all);
    // Its own is not fetched back.
    assert_eq!((a.states().len(), server.fetched.get()), (0, 0));
}

/// Nothing on the card says which build made a state: only one written since is known.
#[test]
fn a_state_of_a_build_nobody_knows_does_not_go() {
    let server = Server::default();
    let mut a = Console::with("a", Platform::Gba, "Emerald.gba", Core::Mgba, Kind::Plain);
    a.left_at(b"from before");
    a.pass(&server);
    a.pass(&server);
    assert_eq!(server.sends.get(), 0);
    a.left_at(b"since");
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
    // Left on the first build, then the core is updated.
    a.left_at(b"on build 1");
    put(
        a.root(),
        &format!("System/{}", slot::core::dylib_name(a.core)),
        b"build two",
    );
    a.pass(&server);
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
    a.left_at(b"on build 2");
    a.pass(&server);
    assert_eq!(server.sends.get(), 2);
    assert_eq!(server.all.borrow()[0].0, a.of().label());
}

/// The label tells a build by its first digits only: what is in the state decides.
#[test]
fn only_a_state_made_with_the_same_of_everything_comes() {
    let wrong: [fn(&mut Of); 7] = [
        |of| of.platform = Platform::Gbc,
        |of| of.core = Core::Gpsp,
        |of| of.core_print[31] ^= 1,
        |of| of.rom_size += 1,
        |of| of.save = Some(print(b"played since")),
        |of| of.save = None,
        |of| of.save = Some([0; 32]),
    ];
    for (n, change) in wrong.into_iter().enumerate() {
        let (server, mut a) = (Server::default(), Console::gba("a"));
        a.saved(b"save");
        let (label, mut of) = (a.of().label(), a.of());
        change(&mut of);
        server.add(
            &label,
            &name_of("another"),
            &pack(&of, JAN, b"theirs").unwrap(),
        );
        assert_eq!(a.pass(&server), (Pass::Done, 0), "{n}");
        assert_eq!(a.states(), [] as [Vec<u8>; 0], "{n}");
        // Fetched once, for as long as the save here is the same.
        a.pass(&server);
        assert_eq!(server.fetched.get(), 1, "{n}");
        if n == 4 {
            a.saved(b"played since");
            assert_eq!(a.pass(&server), (Pass::Done, 1));
        }
    }
    // Another build is not even fetched.
    let (server, mut a) = (Server::default(), Console::gba("a"));
    let mut of = a.of();
    of.core_print[0] ^= 1;
    server.left_at(&of, b"theirs");
    a.pass(&server);
    assert_eq!(server.fetched.get(), 0);
}

#[test]
fn a_game_with_no_save_shares_its_state_too() {
    let (server, mut a, mut b) = (Server::default(), Console::gba("a"), Console::gba("b"));
    a.left_at(b"left");
    a.pass(&server);
    // One that was never saved in is as good as none.
    put(b.root(), &b.sav(), &[0xff; 512]);
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    assert_eq!(b.states(), [b"left"]);
}

#[test]
fn a_state_waits_for_its_save_to_be_on_the_server() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.saved(b"old");
    put(a.root(), &a.sav(), b"new");
    a.left_at(b"left");
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.sends.get(), 0);
    a.saved(b"new");
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
}

/// It was put there by hand since: the state is of another one.
#[test]
fn a_state_older_than_its_save_does_not_go() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.left_at(b"left");
    a.saved(b"save");
    let dated = |path: PathBuf, at: u64| {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(at))
            .unwrap();
    };
    let resume = a.root().join("States/GBA/mgba/Emerald/resume.state");
    dated(resume.clone(), JAN);
    dated(a.root().join(a.sav()), JAN + 61);
    a.pass(&server);
    assert_eq!(server.sends.get(), 0);
    // Some cores write it as they unload, just after the state.
    dated(a.root().join(a.sav()), JAN + 5);
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
}

#[test]
fn a_full_list_loses_none_and_asks_for_nothing() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    server.left_at(&a.of(), b"theirs");
    let day = |n: usize| format!("2020-01-{n:02}_00-00-00");
    for n in 1..=RING_MAX {
        a.ring().push(&[n as u8], b"", &day(n)).unwrap();
    }
    let before = a.states();
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((a.states(), server.lists.get()), (before, 0));
    a.ring().remove(&day(1)).unwrap();
    // It fills up while the state comes.
    let (root, last) = (a.root().to_path_buf(), day(20));
    *server.meanwhile.borrow_mut() = Some(Box::new(move || {
        let ring = StateRing::new(&root, Platform::Gba, Core::Mgba, "Emerald");
        ring.push(b"just now", b"", &last).unwrap();
    }));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(
        (a.states().len(), &a.states()[0][..]),
        (RING_MAX, &b"just now"[..])
    );
    assert!(a.states().contains(&vec![2]));
    a.ring().remove(&day(2)).unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.states().len(), RING_MAX);
}

#[test]
fn a_state_has_its_date_or_the_next_free_one() {
    let stamps = |c: &Console| -> Vec<String> {
        c.ring()
            .list()
            .unwrap()
            .into_iter()
            .map(|e| e.stamp)
            .collect()
    };
    let (server, mut a) = (Server::default(), Console::gba("a"));
    server.left_at(&a.of(), b"theirs");
    let zone = slot_store::read_slot_state(a.root()).zone;
    let date = |at: u64| slot_store::format_stamp(zone.local(at as i64));
    a.ring().push(b"mine", b"", &date(JAN)).unwrap();
    a.ring()
        .keep_before_load(b"before", b"", &date(JAN + 1))
        .unwrap();
    a.ring()
        .keep_moment(Moment::SessionStart, b"began", b"", &date(JAN + 2))
        .unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(stamps(&a), [date(JAN + 3), date(JAN)]);
    assert_eq!(a.states(), [b"theirs".to_vec(), b"mine".to_vec()]);
    // A console set far ahead: no later than now.
    let (server, mut a) = (Server::default(), Console::gba("a"));
    let packed = pack(&a.of(), u64::MAX, b"theirs").unwrap();
    server.add(&a.of().label(), &name_of("another"), &packed);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap();
    assert!(stamps(&a)[0] <= date(now.as_secs()));
}

/// The moments slot keeps by itself stay on their console, and take no room from the states.
#[test]
fn the_start_of_a_session_never_leaves_and_costs_no_room() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    for moment in Moment::ALL {
        a.ring().keep_moment(moment, b"kept here", b"", "2020-02-01_00-00-00").unwrap();
    }
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.sends.get(), 0);
    for day in 1..RING_MAX {
        a.ring().push(b"mine", b"", &format!("2020-01-{day:02}_00-00-00")).unwrap();
    }
    server.left_at(&a.of(), b"theirs");
    a.left_at(b"left by a");
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.states().len(), RING_MAX);
    // What went is the resume state, and it alone.
    assert_eq!(server.sends.get(), 1);
    let sent = server.all.borrow();
    let mine = sent.iter().find(|(_, t, _)| t.name == a.me).unwrap();
    let (h, body) = head(&mine.2).unwrap();
    assert_eq!(unpack(&h, body).unwrap(), b"left by a");
}

/// The states the player protects take no room from those that come, however many: only ten
/// that are not protected keep one out. The marks stay on their console.
#[test]
fn protected_states_cost_no_room_and_ten_others_still_take_none() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    let day = |n: usize| format!("2020-01-{n:02}_00-00-00");
    for n in 1..=PROTECTED_MAX {
        a.ring().push(b"kept", b"", &day(n)).unwrap();
        assert!(a.ring().protect(&day(n)).unwrap());
    }
    for n in 1..=RING_MAX {
        a.ring().push(b"mine", b"", &day(n + PROTECTED_MAX)).unwrap();
    }
    server.left_at(&a.of(), b"theirs");
    let before = a.ring().list().unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((a.ring().list().unwrap(), server.lists.get()), (before, 0));
    // One goes: there is room for one.
    a.ring().remove(&day(1 + PROTECTED_MAX)).unwrap();
    // It fills up while the state comes.
    let (root, last) = (a.root().to_path_buf(), day(25));
    *server.meanwhile.borrow_mut() = Some(Box::new(move || {
        let ring = StateRing::new(&root, Platform::Gba, Core::Mgba, "Emerald");
        ring.push(b"just now", b"", &last).unwrap();
    }));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    a.ring().remove(&day(25)).unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    let all = a.ring().list().unwrap();
    assert_eq!(all.len(), PROTECTED_MAX + RING_MAX);
    assert_eq!(all.iter().filter(|e| e.protected).count(), PROTECTED_MAX);
    let came = all.iter().find(|e| std::fs::read(&e.state).unwrap() == b"theirs").unwrap();
    assert!(!came.protected);
    assert_eq!(server.sends.get(), 0);
}

/// Three given back beside ten others make thirteen that are not protected. A save costs one at
/// most, so there may be more than ten: none comes as long as ten are left.
#[test]
fn past_ten_not_protected_none_comes_until_there_is_room() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    let day = |n: usize| format!("2020-01-{n:02}_00-00-00");
    for n in 1..=RING_MAX + 3 {
        a.ring().push(b"mine", b"", &day(n)).unwrap();
        if n <= 3 {
            a.ring().protect(&day(n)).unwrap();
        }
    }
    for n in 1..=3 {
        a.ring().unprotect(&day(n)).unwrap();
    }
    server.left_at(&a.of(), b"theirs");
    for left in (RING_MAX..=RING_MAX + 3).rev() {
        assert_eq!(a.states().len(), left);
        assert_eq!(a.pass(&server), (Pass::Done, 0), "{left} not protected");
        assert_eq!((a.states().len(), server.lists.get()), (left, 0));
        a.ring().remove(&day(left)).unwrap();
    }
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn a_state_deleted_here_does_not_come_back() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    server.left_at(&a.of(), b"theirs");
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    let stamp = a.ring().list().unwrap()[0].stamp.clone();
    a.ring().remove(&stamp).unwrap();
    // Nor once slot was started again.
    a.states = States::with_core(|| false);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(a.states().len(), 0);
    server.left_at(&a.of(), b"theirs, later");
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

/// The newest one that fits, and it alone.
#[test]
fn one_state_comes_at_a_time() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    let mut other = a.of();
    other.save = Some([1; 32]);
    for (who, of, state) in [
        ("b", a.of(), b"old"),
        ("c", a.of(), b"new"),
        ("d", other, b"bad"),
    ] {
        server.add(&of.label(), &name_of(who), &pack(&of, JAN, state).unwrap());
    }
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(a.states(), [b"new"]);
}

/// These choose their core by the states a game has.
#[test]
fn a_state_that_comes_does_not_change_the_core_of_a_game() {
    let nes = |file, kind| Console::with("a", Platform::Nes, file, Core::Nestopia, kind);
    let cores = |c: &Console| {
        let carts = slot_store::scan_platform(c.root(), c.platform).unwrap();
        slot::core::installed(c.root(), carts[0].core(c.root(), Core::Mgba))
    };
    #[allow(unused_mut)]
    let mut all = vec![
        (nes("Zelda.nes", Kind::Plain), Core::Fceumm),
        (nes("Zelda.fds", Kind::Disk), Core::Fceumm),
    ];
    #[cfg(feature = "nds")]
    all.push((
        Console::with("a", Platform::Nds, "Zelda.nds", Core::Dsperate, Kind::Plain),
        Core::MelonDs,
    ));
    for (mut a, other) in all {
        let server = Server::default();
        put(
            a.root(),
            &format!("System/{}", slot::core::dylib_name(other)),
            b"build 1",
        );
        let mut of = a.of();
        assert_eq!(cores(&a), a.core);
        of.core = other;
        server.left_at(&of, b"theirs");
        // Even under the label of this core.
        server.add(
            &a.of().label(),
            "floppy-1.state",
            &pack(&of, JAN, b"theirs").unwrap(),
        );
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert!(!a.root().join("States").exists());
        server.left_at(&a.of(), b"theirs");
        assert_eq!(a.pass(&server), (Pass::Done, 1));
        assert_eq!(cores(&a), a.core);
    }
}

/// Every console whose save goes there, each with the save its core writes.
#[test]
fn it_is_so_for_every_console_whose_save_goes() {
    use Platform::*;
    for (platform, file, core, kind) in [
        (Gb, "G.gb", Core::Mgba, Kind::Plain),
        (Gbc, "G.gbc", Core::Mgba, Kind::Plain),
        (Gba, "G.gba", Core::Mgba, Kind::Plain),
        (Snes, "G.sfc", slot_store::default_snes_core(), Kind::Plain),
        (Nes, "G.nes", Core::Nestopia, Kind::Plain),
        (Nes, "G.fds", Core::Nestopia, Kind::Disk),
        (Nes, "G.fds", Core::Fceumm, Kind::Plain),
        (NeoGeo, "G.zip", Core::Fbneo, Kind::Romset),
        (NeoGeo, "G.neo", Core::Geolith, Kind::NeoGeo),
        (Md, "G.md", Core::GenesisPlusGx, Kind::Plain),
        (Sms, "G.sms", Core::GenesisPlusGx, Kind::Plain),
        (Gg, "G.gg", Core::GenesisPlusGx, Kind::Plain),
        (Ps1, "G.chd", Core::Pcsx, Kind::Plain),
    ] {
        let server = Server::default();
        let mut a = Console::with("a", platform, file, core, kind);
        // The core for the Game Boy is the player's to choose.
        let mut state = slot_store::read_slot_state(a.root());
        state.gb_core = Core::Mgba;
        slot_store::write_slot_state(a.root(), &state).unwrap();
        // A disk patch that changes something.
        let mut sav = b"UPS1\x88\x88\x82\x01\x00\x01\x02\x03\x04\x05\x06\x07\x08".to_vec();
        sav.extend(crc32fast::hash(&sav).to_le_bytes());
        a.saved(&sav);
        a.pass(&server);
        a.left_at(b"left");
        server.left_at(&a.of(), b"theirs");
        assert_eq!(a.pass(&server), (Pass::Done, 1), "{file} {core:?}");
        assert_eq!(
            (server.sends.get(), a.states()),
            (1, vec![b"theirs".to_vec()]),
            "{file}"
        );
    }
    // PPSSPP keeps its own.
    let server = Server::default();
    let mut a = Console::with("a", Psp, "G.iso", Core::Ppsspp, Kind::Psp);
    a.pass(&server);
    a.left_at(b"left");
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((server.lists.get(), server.sends.get()), (0, 0));
}

#[test]
fn a_state_too_big_is_neither_sent_nor_fetched() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.left_at(b"left");
    let resume = a.root().join("States/GBA/mgba/Emerald/resume.state");
    let file = std::fs::File::options().write(true).open(resume).unwrap();
    file.set_len(MAX_FILE + 1).unwrap();
    // Not read either: nothing of it is compared above.
    let pass = a.states.pass(a.d.path(), HERE, &a.me, &server, RUN);
    assert_eq!((pass, server.sends.get()), (Pass::Done, 0));
    server.left_at(&a.of(), b"theirs");
    server.all.borrow_mut()[0].1.size = MAX_FILE + 1;
    a.states.pass(a.d.path(), HERE, &a.me, &server, RUN);
    assert_eq!((server.fetched.get(), a.states().len()), (0, 0));
}

#[test]
fn a_state_that_is_not_whole_is_not_added() {
    let a = Console::gba("a");
    let good = pack(&a.of(), JAN, b"theirs").unwrap();
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let lies = |from: &str, to: &str| {
        let end = good.iter().position(|b| *b == b'\n').unwrap();
        let line = std::str::from_utf8(&good[..end]).unwrap().replace(from, to);
        [line.as_bytes(), &good[end..]].concat()
    };
    for (n, bad) in [
        flipped,
        good[..good.len() - 8].to_vec(),
        good[..20].to_vec(),
        Vec::new(),
        b"\x89PNG\n".to_vec(),
        lies("STATE 1", "STATE 2"),
        lies("\t6\t", "\t5\t"),
        lies("\t6\t", "\t7\t"),
        lies("\t6\t", &format!("\t{}\t", MAX_FILE + 1)),
        lies("\t6\t", &format!("\t{}\t", u64::MAX)),
        lies("\t6\t", "\t-6\t"),
        lies(&slot::sync::proto::hex(&print(b"theirs")), &"0".repeat(64)),
    ]
    .into_iter()
    .enumerate()
    {
        assert_ne!(bad, good, "{n}");
        let (server, mut a) = (Server::default(), Console::gba("a"));
        server.add(&a.of().label(), &name_of("another"), &bad);
        assert_eq!(a.pass(&server), (Pass::Done, 0), "{n}");
        assert_eq!(a.states().len(), 0, "{n}");
    }
}

/// Counts what is read of it.
struct Counted<'a>(&'a [u8], usize);

impl std::io::Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1 += n;
        Ok(n)
    }
}

/// What it says of itself bounds what is unpacked, and is bounded.
#[test]
fn no_more_is_unpacked_than_told() {
    let of = Console::gba("a").of();
    // Nothing in it packs any smaller.
    let noise: Vec<u8> = (0..32_768u32)
        .flat_map(|n| print(&n.to_le_bytes()))
        .collect();
    let big = pack(&of, JAN, &noise).unwrap();
    let (_, body) = head(&big).unwrap();
    let small = pack(&of, JAN, &[0; 9]).unwrap();
    let (told, _) = head(&small).unwrap();
    let mut body = Counted(body, 0);
    assert_eq!(unpack(&told, &mut body), None);
    assert!(body.1 < 100 << 10 && noise.len() == 1 << 20, "{}", body.1);
    // The line itself ends early or is not looked for.
    let line = |size: usize| [&vec![b'a'; size][..], b"\n"].concat();
    assert!(head(&line(100 << 10)).is_none());
    let end = small.iter().position(|b| *b == b'\n').unwrap();
    let zeros = String::from_utf8(small[..end].to_vec()).unwrap();
    let zeros = zeros.replace("\t9\t", &format!("\t{}9\t", "0".repeat(600)));
    assert!(head(&[zeros.as_bytes(), &small[end..]].concat()).is_none());
}

#[test]
fn a_save_that_changed_while_the_state_came_keeps_it_out() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.saved(b"save");
    server.left_at(&a.of(), b"theirs");
    let sav = a.root().join(a.sav());
    *server.meanwhile.borrow_mut() = Some(Box::new(move || std::fs::write(sav, b"since").unwrap()));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(a.states().len(), 0);
    a.saved(b"save");
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn a_game_put_in_while_the_state_comes_keeps_it_out() {
    static IN: AtomicBool = AtomicBool::new(false);
    static LOADED: AtomicBool = AtomicBool::new(false);
    for flag in [&IN, &LOADED] {
        let (server, mut a) = (Server::default(), Console::gba("a"));
        a.states = States::with_core(|| LOADED.load(SeqCst));
        server.left_at(&a.of(), b"theirs");
        *server.meanwhile.borrow_mut() = Some(Box::new(|| flag.store(true, SeqCst)));
        let (pass, took) = a.pass_with(&server, &|| IN.load(SeqCst));
        assert_eq!((pass == Pass::Cut, took), (std::ptr::eq(flag, &IN), 0));
        assert_eq!(a.states().len(), 0);
        flag.store(false, SeqCst);
        assert_eq!(a.pass(&server), (Pass::Done, 1));
    }
}

/// The state is written by the core still there.
#[test]
fn nothing_is_read_before_the_core_is_gone() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.states = States::with_core(|| true);
    a.left_at(b"left");
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((server.sends.get(), server.lists.get()), (0, 0));
    assert_eq!(a.pass_with(&server, &|| true), (Pass::Cut, 0));
}

/// It waits for the hold a write has, then looks again.
#[test]
fn it_waits_for_who_writes_a_save() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.saved(b"save");
    server.left_at(&a.of(), b"theirs");
    let sav = a.root().join(a.sav());
    *server.meanwhile.borrow_mut() = Some(Box::new(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let held = slot::save_backup::exclusive();
            tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(200));
            std::fs::write(sav, b"since").unwrap();
            drop(held);
        });
        rx.recv().unwrap();
    }));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(a.states().len(), 0);
}

#[test]
fn a_card_that_refuses_the_state_is_asked_again() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    server.left_at(&a.of(), b"theirs");
    let dir = a.root().join("States/GBA/mgba");
    std::fs::create_dir_all(&dir).unwrap();
    let game = dir.join("Emerald");
    let in_the_way = game.clone();
    *server.meanwhile.borrow_mut() = Some(Box::new(move || {
        std::fs::write(in_the_way, b"a file").unwrap()
    }));
    let pass = a.states.pass(a.d.path(), HERE, &a.me, &server, RUN);
    assert_eq!((pass, a.states.took()), (Pass::Done, 0));
    std::fs::remove_file(game).unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn what_the_server_refuses_is_not_sent_again_until_it_changes() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.left_at(b"left");
    for (e, want, sends) in [
        (ApiError::Offline, Pass::Cut, 1),
        (ApiError::Client(403), Pass::NotAllowed, 2),
        (ApiError::Client(413), Pass::Done, 3),
        (ApiError::Client(413), Pass::Done, 3),
    ] {
        *server.no_send.borrow_mut() = Some(e);
        assert_eq!(a.pass(&server), (want, 0));
        assert_eq!(server.sends.get(), sends);
    }
    *server.no_send.borrow_mut() = None;
    a.left_at(b"left again");
    a.pass(&server);
    assert_eq!(server.sends.get(), 4);
    for (e, want) in [
        (ApiError::Offline, Pass::Cut),
        (ApiError::Client(403), Pass::NotAllowed),
        (ApiError::NotFound, Pass::Done),
    ] {
        *server.fails.borrow_mut() = Some(e);
        assert_eq!(a.pass(&server), (want, 0));
    }
}

#[test]
fn a_line_of_the_book_that_is_damaged_costs_only_itself() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.left_at(b"left");
    a.pass(&server);
    let text = std::fs::read_to_string(a.root().join(STATES)).unwrap();
    assert_eq!(text.lines().count(), 1);
    put(
        a.root(),
        STATES,
        format!("nope\n{}\n{text}", text.trim().replace('\t', "?")).as_bytes(),
    );
    let book = Book::load(a.root());
    let entry = book.of(HERE, 7).unwrap();
    assert_eq!(
        (entry.core_print, entry.state),
        (a.of().core_print, Some(print(b"left")))
    );
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
    // Lost, what is there is not sent again.
    std::fs::remove_file(a.root().join(STATES)).unwrap();
    a.pass(&server);
    assert_eq!(server.sends.get(), 1);
}

#[test]
fn a_game_of_another_size_starts_over() {
    let (server, mut a) = (Server::default(), Console::gba("a"));
    a.left_at(b"left");
    put(a.root(), "Games/GBA/Emerald.gba", b"another");
    let link = Link {
        rom_id: 7,
        size: 7,
        server: HERE.into(),
        platform: Platform::Gba,
        stem: "Emerald".into(),
    };
    note(a.root(), link).unwrap();
    a.pass(&server);
    assert_eq!(server.sends.get(), 0);
}
