//! A Neo Geo romset's save: FinalBurn Neo has its file in the console's memory, and slot writes it
//! on the card as any other, whatever the card does during the game.
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::card_log::CardWrites;
use slot::core_file::CoreFile::{MemoryCard, Romset};
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist::{self, Snapshot};
use slot::save_shelter::Place;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Platform, SlotState, StateRing};

const NAME: &str = "Saves/fbneo/kof98.fs";

fn save(n: u8) -> Vec<u8> {
    let mut out = vec![9; 64];
    out[0] = n;
    out
}

/// Built once: every test has its own copy.
fn core() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("romset_core-{}.{}", std::process::id(), std::env::consts::DLL_EXTENSION));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/romset_core.rs");
        let built = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "cdylib", "--crate-name", "romset", "-o"])
            .args([&out, &source])
            .status();
        assert!(built.expect("rustc").success());
        out
    })
}

struct Console {
    card: tempfile::TempDir,
    own: tempfile::TempDir,
    _alone: MutexGuard<'static, ()>,
}

impl Console {
    fn new() -> Console {
        let alone = common::core_lock();
        let own = tempfile::tempdir().unwrap();
        std::fs::create_dir(own.path().join("run")).unwrap();
        std::env::set_var("SLOT_RUN", own.path().join("run"));
        let card = tmp_root_with_carts(&[]);
        let c = Console { card, own, _alone: alone };
        for file in ["Games/NEOGEO/kof98.zip", "BIOS/neogeo.zip", "BIOS/fbneo/neogeo.zip"] {
            c.put(file, &[1; 0x200]);
        }
        let to = format!("System/fbneo_libretro.{}", std::env::consts::DLL_EXTENSION);
        std::fs::create_dir_all(c.root().join("System")).unwrap();
        std::fs::copy(core(), c.root().join(to)).unwrap();
        let state = SlotState { clock_set: true, language_picked: true, ..SlotState::default() };
        write_slot_state(c.root(), &state).unwrap();
        c
    }

    fn root(&self) -> &Path {
        self.card.path()
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.root().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn on_card(&self) -> Option<Vec<u8>> {
        std::fs::read(self.root().join(NAME)).ok()
    }

    fn work(&self) -> PathBuf {
        self.own.path().join("run/slot-saves")
    }

    fn place(&self) -> Place {
        Place::sound(self.own.path().join("shelter"))
    }

    fn sheltered(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.place().dir).into_iter().flatten().flatten();
        let mut ends: Vec<_> = files
            .map(|f| f.path().extension().unwrap().to_string_lossy().into_owned())
            .collect();
        ends.sort();
        ends
    }

    fn boot(&self) -> Session {
        Session::boot_sheltered(self.root().to_owned(), Box::new(StubSink::new()), Some(self.place()))
    }

    fn play(&self, s: &mut Session) {
        s.app_mut().apply(Action::Insert);
        until(s, "played", |s| matches!(s.app().phase(), Phase::Playing { .. }) && s.has_core());
    }

    fn playing(&self) -> Session {
        let mut s = self.boot();
        self.play(&mut s);
        s
    }

    fn state(&self) -> Option<Vec<u8>> {
        StateRing::new(self.root(), Platform::NeoGeo, Core::Fbneo, "kof98").read_resume().unwrap()
    }

    fn block(&self, dir: &str) {
        std::fs::rename(self.root().join(dir), self.root().join("away")).unwrap();
        std::fs::write(self.root().join(dir), b"").unwrap();
    }

    fn unblock(&self, dir: &str) {
        std::fs::remove_file(self.root().join(dir)).unwrap();
        std::fs::rename(self.root().join("away"), self.root().join(dir)).unwrap();
    }

    fn held(&self) -> (HeldSaves, CardWrites) {
        let (held, card) = <(HeldSaves, CardWrites)>::default();
        held.open_shelter(&self.place(), self.root(), &card);
        (held, card)
    }

    fn job(&self, sav: Option<Vec<u8>>, resume: Resume) -> Job {
        Job {
            root: self.root().to_owned(),
            platform: Platform::NeoGeo,
            core: Core::Fbneo,
            stem: "kof98".to_owned(),
            sav,
            resume,
            verb: "test",
        }
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        fn all(dir: &Path, out: &mut Vec<Vec<u8>>) {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match f.path().is_dir() {
                    true => all(&f.path(), out),
                    false => out.push(std::fs::read(f.path()).unwrap()),
                }
            }
        }
        let mut out = Vec::new();
        all(&self.root().join("Backups/saves"), &mut out);
        out
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "never {what}: {:?}", s.app().phase());
        std::thread::sleep(Duration::from_millis(1));
        s.update(1.0 / 60.0);
    }
}

/// Back on the shelf, and nothing left to write.
fn out(s: &mut Session) {
    s.app_mut().apply(Action::Eject);
    until(s, "back", |s| matches!(s.app().phase(), Phase::Shelf) && !s.has_core());
    s.app_mut().finish_writes();
    // Taken out too soon for it to be: the next start would think the game took slot down.
    s.app_mut().clear_loading_mark();
}

fn reset(s: &Session) {
    s.emu().unwrap().snapshot().reset();
}

#[test]
fn the_core_has_the_cards_save_as_it_is_and_the_card_gets_what_it_makes_of_it() {
    let c = Console::new();
    // As the older core left it: nothing of it is slot's to change.
    let older = [b"FB1 FS1 ".as_slice(), &4u32.to_le_bytes(), b"save"].concat();
    for given in [save(5), older] {
        c.put(NAME, &given);
        let mut s = c.playing();
        assert_eq!(std::fs::read(c.work().join("fbneo/kof98.fs")).unwrap(), given);
        s.app_mut().flush_resume();
        assert_eq!(c.on_card().unwrap(), given, "written before the core wrote any");
        let mut want = given.clone();
        want.resize(64, 0);
        want[0] += 1;
        out(&mut s);
        assert_eq!(c.on_card().unwrap(), want);
        assert!(!c.work().exists(), "left in memory");
        drop(s);
        let _ = std::fs::remove_dir_all(c.root().join("States"));
    }
    let left: Vec<_> = std::fs::read_dir(c.root().join("Saves/fbneo")).unwrap().flatten().map(|f| f.file_name()).collect();
    assert_eq!(left, ["kof98.fs"], "another file on the card");
    assert!(!c.root().join("Saves/NEOGEO/kof98.sav").exists());
}

#[test]
fn a_first_save_makes_its_folder() {
    let c = Console::new();
    let _ = std::fs::remove_dir_all(c.root().join("Saves/fbneo"));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.on_card().unwrap()[0], 1);
}

/// Opening a game for two loads it again: the core closes, and what it saves then is the newest.
#[test]
fn a_game_loaded_again_to_host_goes_on_from_what_the_core_wrote_as_it_closed() {
    let c = Console::new();
    let _link = common::link_port_lock();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    let launches = s.launches();
    s.app_mut().apply(Action::GameMenu);
    s.app_mut().apply(Action::GbaDown(Btn::A));
    until(&mut s, "loaded again", |s| s.launches() > launches && s.has_core());
    assert_eq!(c.on_card().unwrap(), save(6), "lost as the game was loaded again");
    until(&mut s, "given back", |_| c.work().join("fbneo/kof98.fs").exists());
    assert_eq!(std::fs::read(c.work().join("fbneo/kof98.fs")).unwrap(), save(6));
}

/// The console goes off without a word. The core alone had its save on the card from a reset on,
/// and once closed: so has slot. Before that neither has anything new.
#[test]
fn a_power_cut_costs_no_more_than_when_the_core_wrote_on_the_card() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    assert_eq!(c.on_card(), Some(save(5)), "in the game");
    reset(&s);
    until(&mut s, "reset", |_| std::fs::read(c.work().join("fbneo/kof98.fs")).unwrap() == save(6));
    // Half a second of the game, well before the save of every minute.
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(1));
        s.update(1.0 / 60.0);
    }
    s.app_mut().finish_writes();
    assert_eq!(c.on_card(), Some(save(6)), "not after a reset");
    // Taken out: the state has it from the first write on, before the core is closed.
    s.app_mut().apply(Action::Eject);
    until(&mut s, "back", |s| matches!(s.app().phase(), Phase::Shelf));
    s.app_mut().finish_writes();
    assert_eq!(c.state().unwrap()[0], 6);
    assert_eq!(c.on_card(), Some(save(7)), "once closed");
}

/// Cut after the eject and before the last write: the game goes on from its state, that has all.
#[test]
fn the_state_makes_up_for_a_last_write_that_never_was() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    reset(&s);
    until(&mut s, "saved", |_| c.on_card() == Some(save(6)));
    out(&mut s);
    drop(s);
    c.put(NAME, &save(5));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(7)), "started again from the older one");
}

#[test]
fn a_card_that_refuses_costs_nothing() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    c.block("Saves");
    out(&mut s);
    assert_eq!(s.app().failing_save().unwrap().0, "kof98.fs");
    // A slot from before this looks at none of these files.
    assert!(c.sheltered().contains(&"romset".to_owned()), "{:?}", c.sheltered());
    assert!(!c.sheltered().contains(&"save".to_owned()));
    // Put in again before the card takes it.
    c.play(&mut s);
    assert_eq!(std::fs::read(c.work().join("fbneo/kof98.fs")).unwrap(), save(6));
    out(&mut s);
    drop(s);
    c.unblock("Saves");
    let s = c.boot();
    assert_eq!(c.on_card().unwrap()[1..], save(0)[1..]);
    assert!(c.on_card().unwrap()[0] >= 6, "an older one");
    assert!(s.app().held_saves().is_empty());
    assert!(c.sheltered().is_empty(), "{:?}", c.sheltered());
}

/// The last write comes after the eject's: the state it wrote goes with it.
#[test]
fn the_last_write_leaves_the_state_of_the_eject() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.state(), Some(save(5)), "set aside");
    assert!(!s.app().resume_outdated(Platform::NeoGeo, Core::Fbneo, "kof98"));
    // The same with a state the card refuses.
    c.play(&mut s);
    c.block("States");
    out(&mut s);
    let held = s.app().held_resume(Platform::NeoGeo, Core::Fbneo, "kof98");
    assert!(held.is_some(), "let go");
    c.unblock("States");
    s.app_mut().settle_saves();
    assert_eq!(c.state(), held);
}

#[test]
fn a_save_the_core_could_not_write_whole_never_reaches_the_card() {
    let c = Console::new();
    for how in [2, 3] {
        c.put("Games/NEOGEO/kof98.zip", &[how; 0x200]);
        c.put(NAME, &save(5));
        let mut s = c.playing();
        reset(&s);
        out(&mut s);
        assert_eq!(c.on_card(), Some(save(5)), "{how}");
        assert_eq!(s.app().failing_save(), None);
        assert!(!c.work().exists());
    }
}

/// Its file still holds what the card gave: that is no save of this game.
#[test]
fn a_core_that_wrote_nothing_has_nothing_written() {
    let c = Console::new();
    c.put("Games/NEOGEO/kof98.zip", &[4; 0x200]);
    c.put(NAME, &save(5));
    let mut s = c.playing();
    c.put(NAME, &save(8));
    reset(&s);
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(8)));
    assert!(c.copies().is_empty());
}

/// The game started without it: what it makes instead is not the player's save.
#[test]
fn a_save_that_does_not_read_is_not_written_over() {
    let c = Console::new();
    let name = c.root().join(NAME);
    std::fs::create_dir_all(&name).unwrap();
    let mut s = c.playing();
    assert_eq!(s.app().failing_save().unwrap().0, "kof98.fs");
    reset(&s);
    out(&mut s);
    assert!(name.is_dir());
    assert!(c.copies().is_empty() && s.app().held_saves().is_empty());
}

/// Its save is lost if it goes over nothing, and the game would start a new one.
#[test]
fn a_game_whose_save_has_no_room_in_memory_does_not_start() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.boot();
    // In place of the folder.
    std::fs::write(c.work(), b"").unwrap();
    s.app_mut().apply(Action::Insert);
    until(&mut s, "refused", |s| matches!(s.app().phase(), Phase::Shelf));
    s.app_mut().finish_writes();
    assert_eq!(c.on_card(), Some(save(5)));
}

struct NoInput;

impl slot_input::InputSource for NoInput {
    fn poll(&mut self, _: slot_input::Millis) -> Vec<slot_input::RawEvent> {
        Vec::new()
    }
}

struct Off(slot_power::SimPlatform);

impl slot_power::Platform for Off {
    fn set_backlight(&mut self, _: u8) {}
    fn battery(&self) -> Option<slot_power::Battery> {
        self.0.battery()
    }
    fn charge(&self) -> slot_power::Charge {
        self.0.charge()
    }
    fn set_led(&mut self, _: slot_power::LedState) {}
    fn poweroff(&mut self) -> ! {
        // All that is on the card now is all there will ever be.
        panic!("off with {:?}", std::fs::read(self.0.root().join(NAME)).unwrap()[0]);
    }
    fn restart(&mut self) -> ! {
        panic!("restarted")
    }
    fn root(&self) -> &Path {
        self.0.root()
    }
    fn now(&self) -> i64 {
        self.0.now()
    }
    fn set_clock(&mut self, _: i64) {}
    fn set_rumble(&mut self, _: u16) {}
}

#[test]
fn a_console_turned_off_in_the_game_has_the_last_save() {
    use slot::frontend::Frontend;
    let c = Console::new();
    let start = || {
        c.put(NAME, &save(5));
        let platform = Box::new(Off(slot_power::SimPlatform::at(c.root().to_path_buf())));
        let mut f = Frontend::boot_with(platform, Box::new(StubSink::new()));
        f.app_mut().apply(Action::Insert);
        let end = Instant::now() + Duration::from_secs(20);
        while !matches!(f.app().phase(), Phase::Playing { .. }) {
            assert!(Instant::now() < end, "never played: {:?}", f.app().phase());
            std::thread::sleep(Duration::from_millis(1));
            f.advance(&mut NoInput);
        }
        f
    };
    let mut f = start();
    f.stop();
    assert_eq!(c.on_card(), Some(save(6)), "stopped");
    assert_eq!(c.state(), Some(save(5)), "the state, taken before the core is closed");
    drop(f);
    let mut f = start();
    let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.poweroff())).unwrap_err();
    assert_eq!(said.downcast_ref::<String>().unwrap(), "off with 6");
}

#[test]
fn a_save_that_came_meanwhile_wins_and_the_held_one_is_kept_aside() {
    let c = Console::new();
    slot::root::ensure(c.root());
    c.put(NAME, &save(1));
    let (held, card) = c.held();
    held.saw_core_file(Romset, "kof98", Some(&save(1)));
    // It can be read, and not written: the copy a blank one wants has no room.
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    assert!(!held.write_closed(Romset, c.job(Some(vec![0; 64]), Resume::Keep), &card).ok);
    std::fs::remove_file(c.root().join("Backups")).unwrap();
    c.put(NAME, &save(8));
    assert_eq!(held.core_file(Romset, "kof98", &card), None);
    assert_eq!(c.on_card(), Some(save(8)));
    assert_eq!(c.copies(), [vec![0; 64]]);
}

/// The same at the next start: the player is told which game was left with another save.
#[test]
fn a_kept_save_that_gives_way_at_the_next_start_is_said_by_its_name() {
    let c = Console::new();
    slot::root::ensure(c.root());
    c.put(NAME, &save(1));
    let (held, card) = c.held();
    held.saw_core_file(Romset, "kof98", Some(&save(1)));
    c.block("Saves");
    held.write_closed(Romset, c.job(Some(save(7)), Resume::Keep), &card);
    drop(held);
    c.unblock("Saves");
    c.put(NAME, &save(8));
    let (held, card) = c.held();
    held.retry(&card);
    assert_eq!(c.on_card(), Some(save(8)));
    assert_eq!(c.copies(), [save(7)]);
    assert_eq!(held.missing().unwrap().file.as_deref(), Some("kof98.fs"));
}

/// Another console put one there during the game: the game's goes on, that one is kept.
#[test]
fn a_save_the_game_never_saw_is_copied_before_it_is_written_over() {
    let c = Console::new();
    c.put(NAME, &save(1));
    let mut s = c.playing();
    c.put(NAME, &save(8));
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(2)));
    assert_eq!(c.copies(), [save(8)]);
}

/// An older slot kept a romset's state, that knew nothing of its save: it is still given back.
#[test]
fn a_state_goes_by_no_romset_save() {
    let c = Console::new();
    slot::root::ensure(c.root());
    c.put(NAME, &save(1));
    let (held, card) = c.held();
    c.block("States");
    held.write(c.job(None, Resume::Write(save(3))), &card);
    assert_eq!(c.sheltered(), ["save"]);
    drop(held);
    c.unblock("States");
    c.put(NAME, &save(4));
    let (held, _) = c.held();
    assert!(held.is_empty() && held.missing().is_none());
    assert_eq!(c.state(), Some(save(3)));
}

/// More than the shelter takes: said at the next start by its own name, in a file of its own.
#[test]
fn a_save_lost_with_the_power_is_said() {
    let c = Console::new();
    slot::root::ensure(c.root());
    c.put(NAME, &save(1));
    let (held, card) = c.held();
    held.saw_core_file(Romset, "kof98", Some(&save(1)));
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    held.write_closed(Romset, c.job(Some(vec![0; 17 << 20]), Resume::Keep), &card);
    assert_eq!(held.failing().unwrap(), ("kof98.fs".to_owned(), "don't turn off"));
    assert_eq!(c.sheltered(), ["lost-romset"]);
    drop(held);
    let (held, _) = c.held();
    assert_eq!(held.missing().unwrap().file.as_deref(), Some("kof98.fs"));
    drop(held);
    let s = c.boot();
    assert_eq!(s.app().failing_save().unwrap().0, "kof98.fs");
}

/// Kept for a card that is not back: this one gets a copy, by the name it has.
#[test]
fn a_save_kept_for_another_card_is_copied_under_its_own_name() {
    let c = Console::new();
    slot::root::ensure(c.root());
    let (held, card) = c.held();
    c.block("Saves");
    held.write_closed(Romset, c.job(Some(save(7)), Resume::Keep), &card);
    drop(held);
    let other = tempfile::tempdir().unwrap();
    slot::root::ensure(other.path());
    let (held, card) = <(HeldSaves, CardWrites)>::default();
    held.open_shelter(&c.place(), other.path(), &card);
    assert_eq!(held.missing().unwrap().file.as_deref(), Some("kof98.fs"));
    assert_eq!(persist::read_core_file(other.path(), Romset, "kof98").unwrap(), None);
    drop(held);
    c.unblock("Saves");
    drop(c.held());
    assert_eq!(c.on_card(), Some(save(7)));
}

/// The same for a cartridge's memory card: its file, and the patched version it is of.
#[test]
fn a_patched_cartridges_save_lost_with_the_power_is_said_by_its_version() {
    let c = Console::new();
    slot::root::ensure(c.root());
    c.put("Saves/NEOGEO/Slug [FR v1].mcr", &save(1));
    let (held, card) = c.held();
    held.saw_core_file(MemoryCard, "Slug [FR v1]", Some(&save(1)));
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    let job = c.job(Some(vec![0; 17 << 20]), Resume::Keep);
    held.write_closed(MemoryCard, Job { stem: "Slug [FR v1]".into(), core: Core::Geolith, ..job }, &card);
    assert_eq!(held.failing().unwrap().0, "Slug [FR v1].mcr");
    drop(held);
    assert_eq!(c.boot().app().failing_save().unwrap().0, "Slug [FR v1].mcr");
}
