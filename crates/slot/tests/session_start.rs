//! « Session Start »: where a resumed game began, kept beside its states while the resume state
//! is written over as it goes on.
//!
//! Nothing here waits on a clock: a core's thread is awaited with game time stopped, for a
//! number of turns.

mod common;

use std::path::Path;

use common::{app_playing_in, app_playing_with, tmp_root_with_carts, CoreSnapshot};
use slot::app::{App, Phase, UNDO_GRACE_MS};
use slot::persist::Snapshot;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{
    core_for_platform, write_slot_state, Core, Moment, Platform, SlotState, StateEntry, StateRing,
    RING_MAX,
};

const TURNS: u32 = 120_000;
const LONG_AGO: &str = "2020-01-01_00-00-00";

fn ring(root: &Path) -> StateRing {
    StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald")
}

fn start_in(ring: &StateRing) -> Option<Vec<u8>> {
    ring.moment(Moment::SessionStart).map(|e| std::fs::read(e.state).unwrap())
}

fn start_of(root: &Path) -> Option<Vec<u8>> {
    start_in(&ring(root))
}

fn resumed(a: &mut App, state: &[u8]) {
    a.begin_session(Some(state.to_vec()));
    a.set_game_ready(true);
    a.finish_writes();
}

fn is_start(e: &StateEntry) -> bool {
    e.moment() == Some(Moment::SessionStart)
}

/// Opens the album at `now` on the start of the session.
fn at_the_start(a: &mut App, now: u64) {
    a.apply_at(Action::Polaroids, now);
    let at = a.polaroid_entries().iter().position(is_start).expect("not in the album");
    for _ in 0..at {
        a.apply_at(Action::GbaDown(Btn::Right), now + 10);
    }
}

// ----- from the card to the core ---------------------------------------------------------------

struct Console {
    session: Session,
    now: u64,
}

impl Console {
    /// Turned on with `stem` in the slot, played to its first picture.
    fn on(root: &Path, platform: Platform, stem: &str, resume: bool) -> Console {
        let state = SlotState {
            cart: Some(stem.into()),
            cart_platform: Some(platform),
            clock_set: true,
            resume_power_on: resume,
            ..SlotState::default()
        };
        write_slot_state(root, &state).unwrap();
        let mut c = Console { session: Session::boot(root.to_path_buf()), now: 0 };
        for _ in 0..TURNS {
            if c.session.app().game_ready() {
                c.session.app_mut().finish_writes();
                return c;
            }
            let playing = matches!(c.session.app().phase(), Phase::Playing { .. });
            if playing || c.session.core_settling() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            c.turn(if playing { 0 } else { 16 });
        }
        panic!("{platform:?}: no picture, {:?}", c.session.app().phase());
    }

    fn turn(&mut self, ms: u64) {
        self.now += ms;
        self.session.feed(std::iter::empty(), self.now);
        self.session.update(ms as f32 / 1000.0);
    }

    /// The core goes on, then the resume state is written over.
    fn played_on(&mut self, r: &StateRing, given: &[u8]) {
        for _ in 0..TURNS {
            self.session.app_mut().flush_resume();
            if r.read_resume().unwrap().is_some_and(|now| now != given) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.turn(16);
        }
        panic!("the resume state never moved");
    }
}

fn add_game(root: &Path, platform: Platform) {
    let ext = match platform {
        Platform::Ps1 => "iso",
        Platform::Dc => "cdi",
        p => p.extensions()[0],
    };
    let dir = root.join("Games").join(platform.dir_name());
    std::fs::create_dir_all(&dir).unwrap();
    let rom = match platform.hardware() {
        Platform::Gba => common::gba_rom(),
        _ => vec![0; 0x8000],
    };
    std::fs::write(dir.join(format!("Aaa.{ext}")), rom).unwrap();
    std::fs::create_dir_all(root.join("BIOS")).unwrap();
    std::fs::write(root.join("BIOS/aes.zip"), b"x").unwrap();
    std::fs::create_dir_all(root.join("BIOS/dc")).unwrap();
    std::fs::write(root.join("BIOS/dc/boot.bin"), b"x").unwrap();
}

#[test]
fn it_is_the_state_the_game_resumed_from_on_every_console_with_a_core() {
    let _alone = common::core_lock();
    for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Port) {
        let d = tmp_root_with_carts(&[]);
        add_game(d.path(), platform);
        let core = core_for_platform(d.path(), "Aaa", platform, SlotState::default().gb_core);
        let r = StateRing::new(d.path(), platform, core, "Aaa");
        let given = 7u64.to_le_bytes();
        r.write_resume(&given).unwrap();
        let mut c = Console::on(d.path(), platform, "Aaa", true);
        assert_eq!(c.session.app().core(), core, "{platform:?}");
        assert_eq!(start_in(&r).as_deref(), Some(&given[..]), "{platform:?}");
        let kept = r.moment(Moment::SessionStart).unwrap();
        let picture = std::fs::read(&kept.thumb).unwrap();
        assert!(picture.starts_with(b"\x89PNG"), "{platform:?}: no picture");
        c.played_on(&r, &given);
        assert_eq!(start_in(&r).as_deref(), Some(&given[..]), "{platform:?}: it followed the game");
        assert_eq!(r.moment(Moment::SessionStart), Some(kept), "{platform:?}: written again");
    }
}

#[test]
fn a_game_started_afresh_leaves_the_start_of_the_session_before() {
    let _alone = common::core_lock();
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.write_resume(&7u64.to_le_bytes()).unwrap();
    r.keep_moment(Moment::SessionStart, b"before", b"", LONG_AGO).unwrap();
    let mut c = Console::on(d.path(), Platform::Gba, "Emerald", false);
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"before"[..]));
    c.played_on(&r, &7u64.to_le_bytes());
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"before"[..]));
}

#[test]
fn a_state_the_core_refuses_is_no_start_of_a_session() {
    let _alone = common::core_lock();
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.write_resume(b"not a state").unwrap();
    r.keep_moment(Moment::SessionStart, b"before", b"", LONG_AGO).unwrap();
    let mut c = Console::on(d.path(), Platform::Gba, "Emerald", true);
    for _ in 0..10 {
        c.turn(16);
    }
    c.session.app_mut().finish_writes();
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"before"[..]));
}

// ----- in the album ----------------------------------------------------------------------------

#[test]
fn it_loads_back_and_what_is_left_becomes_the_moment_before_the_load() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let began = core.bytes();
    let mut a = app_playing_with(d.path(), "Emerald", core.boxed());
    resumed(&mut a, &began);
    core.run_frame();
    let left = core.bytes();
    a.flush_resume();
    at_the_start(&mut a, 5_000);
    a.apply_at(Action::GbaDown(Btn::A), 5_100);
    assert_eq!(core.bytes(), began);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    let before = ring(d.path()).before_load().expect("the moment left is lost");
    assert_eq!(std::fs::read(before.state).unwrap(), left);
    assert_eq!(start_of(d.path()), Some(began), "loading it back took it away");
}

#[test]
fn a_game_has_one_the_last() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    for session in [&b"one"[..], b"two", b"three"] {
        resumed(&mut a, session);
    }
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"three"[..]));
    let dir = ring(d.path()).moment(Moment::SessionStart).unwrap().state;
    let files = std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten();
    let named = files.filter(|f| f.file_name().to_string_lossy().starts_with("session-start_"));
    assert_eq!(named.count(), 2, "a state and its picture");
    a.apply_at(Action::Polaroids, 1_000);
    assert_eq!(a.polaroid_entries().iter().filter(|e| is_start(e)).count(), 1);
}

#[test]
fn it_does_not_count_among_the_ten() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    for day in 1..=RING_MAX {
        r.push(b"mine", b"", &format!("2026-01-{day:02}_10-00-00")).unwrap();
    }
    let saves = r.list().unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    resumed(&mut a, b"began");
    assert_eq!(r.list().unwrap(), saves, "it pushed a save out");
    a.apply_at(Action::SaveState, 1_000);
    assert_eq!(r.list().unwrap().len(), RING_MAX);
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"began"[..]), "a save pushed it out");
    a.apply_at(Action::Polaroids, 2_000);
    assert_eq!(a.polaroid_entries().len(), RING_MAX + 1);
}

#[test]
fn loading_the_newest_save_never_takes_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    ring(d.path()).push(&5u64.to_le_bytes(), b"", LONG_AGO).unwrap();
    let core = CoreSnapshot::new();
    let mut a = app_playing_with(d.path(), "Emerald", core.boxed());
    resumed(&mut a, &9u64.to_le_bytes());
    a.apply_at(Action::LoadState, 1_000);
    assert_eq!(core.bytes(), 5u64.to_le_bytes());
}

#[test]
fn alone_it_opens_the_album_and_gives_nothing_to_load_in_one_press() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let core = CoreSnapshot::new();
    let mut a = app_playing_with(d.path(), "Emerald", core.boxed());
    resumed(&mut a, &9u64.to_le_bytes());
    let now = core.bytes();
    a.apply_at(Action::LoadState, 1_000);
    assert_eq!(core.bytes(), now);
    a.apply_at(Action::QuickMenu, 1_100);
    let off = a.in_game_off();
    assert!(off.contains(&slot_ui::QuickRow::Load), "{off:?}");
    assert!(!off.contains(&slot_ui::QuickRow::States), "{off:?}");
}

#[test]
fn deleted_it_is_back_only_with_the_next_session() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let r = ring(d.path());
    r.push(b"mine", b"", LONG_AGO).unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    resumed(&mut a, b"began");
    at_the_start(&mut a, 1_000);
    a.apply_at(Action::GbaDown(Btn::Y), 1_100);
    a.apply_at(Action::GbaDown(Btn::X), 1_200);
    assert_eq!(start_of(d.path()), None);
    assert_eq!(r.list().unwrap().len(), 1, "a save went with it");
    a.set_game_ready(true);
    a.flush_resume();
    assert_eq!(start_of(d.path()), None);
    resumed(&mut a, b"again");
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"again"[..]));
}

#[test]
fn no_two_polaroids_share_its_date() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply_at(Action::SaveState, 100);
    resumed(&mut a, b"began");
    a.apply_at(Action::SaveState, 200);
    a.apply_at(Action::LoadState, 200 + UNDO_GRACE_MS);
    a.apply_at(Action::Polaroids, 60_000);
    let mut dates: Vec<_> = a.polaroid_entries().iter().map(|e| e.stamp.clone()).collect();
    assert_eq!(dates.len(), 4);
    assert!(dates.windows(2).all(|d| d[0] > d[1]), "{dates:?}");
    dates.dedup();
    assert_eq!(dates.len(), 4);
}

#[test]
fn nothing_is_kept_before_the_first_picture() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.begin_session(Some(b"began".to_vec()));
    a.set_game_ready(false);
    a.finish_writes();
    assert_eq!(start_of(d.path()), None);
    // The next game starts afresh: the state of this one is not its start.
    a.begin_session(None);
    a.set_game_ready(true);
    a.finish_writes();
    assert_eq!(start_of(d.path()), None);
}

/// The card refuses every write to the states of the game, as a full one does.
#[test]
fn a_card_that_refuses_it_says_so_and_the_game_goes_on() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    let folder = d.path().join("States/GBA/mgba/Emerald");
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, b"in the way").unwrap();
    resumed(&mut a, b"began");
    a.tick_ms(1_000);
    assert!(a.card_alarm(), "nothing is said");
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
    a.apply_at(Action::Polaroids, 1_100);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "an empty album opened");
    // The next session starts afresh, and writes nothing: the trouble is of the one before.
    a.begin_session(None);
    a.tick_ms(1_500);
    assert!(!a.card_alarm(), "the alarm of the last session stayed");
    // One that is resumed is written.
    std::fs::remove_file(&folder).unwrap();
    resumed(&mut a, b"again");
    a.tick_ms(2_000);
    assert!(!a.card_alarm(), "the alarm stayed");
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"again"[..]));
}

#[test]
fn consoles_that_share_their_saves_leave_it_where_it_is() {
    let d = tmp_root_with_carts(&["Emerald"]);
    std::fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
    std::fs::write(d.path().join("Saves/GBA/Emerald.sav"), b"save").unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    resumed(&mut a, b"began");
    assert!(start_of(d.path()).is_some());
    let listed = slot::sync::files::manifest_text(&slot::sync::files::scan(d.path()));
    assert!(listed.contains("Emerald.sav"), "{listed}");
    assert!(!listed.contains("session-start"), "{listed}");
    assert!(!slot::sync::files::allowed(&format!(
        "States/GBA/mgba/Emerald/session-start_{LONG_AGO}.state"
    )));
}

/// The picture is the core's: one that gives none still has its state kept.
#[test]
fn without_a_picture_the_state_is_kept() {
    struct Blind;
    impl Snapshot for Blind {
        fn state(&self) -> Option<Vec<u8>> {
            Some(vec![1; 8])
        }
        fn save_ram(&self) -> Option<Vec<u8>> {
            None
        }
        fn thumb(&self) -> Option<Vec<u8>> {
            None
        }
        fn load(&self, _: Vec<u8>) {}
    }
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_with(d.path(), "Emerald", Box::new(Blind));
    resumed(&mut a, b"began");
    assert_eq!(start_of(d.path()).as_deref(), Some(&b"began"[..]));
}
