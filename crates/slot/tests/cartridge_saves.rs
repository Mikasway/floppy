//! A Neo Geo cartridge's saves: Geolith has its files in the console's memory, and slot writes
//! them on the card as any other, whatever the card does during the game.
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::save_shelter::Place;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};

const ROM: &str = "Games/NEOGEO/Slug.neo";
const NV: &str = "Saves/NEOGEO/Slug.nv";
const SRM: &str = "Saves/NEOGEO/Slug.srm";
const MCR: &str = "Saves/NEOGEO/Slug.mcr";

/// As long as the core has them.
fn save(name: &str, n: u8) -> Vec<u8> {
    let len = match name {
        NV => 0x10000,
        SRM => 0x2000,
        _ => 0x800,
    };
    let mut out = vec![9; len];
    out[0] = n;
    out
}

/// Built once: every test has its own copy.
fn core() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("cartridge_core-{}.{}", std::process::id(), std::env::consts::DLL_EXTENSION));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/cartridge_core.rs");
        let built = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "cdylib", "--crate-name", "cartridge", "-o"])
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
        let c = Console { card: tmp_root_with_carts(&[]), own, _alone: alone };
        for file in [ROM, "BIOS/neogeo.zip"] {
            c.put(file, &[1; 0x200]);
        }
        let to = format!("System/geolith_libretro.{}", std::env::consts::DLL_EXTENSION);
        c.put(&to, &std::fs::read(core()).unwrap());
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

    fn on_card(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root().join(name)).ok()
    }

    /// How many times each file of the folder was written.
    fn saves(&self) -> BTreeMap<String, u8> {
        let files = std::fs::read_dir(self.root().join("Saves/NEOGEO")).into_iter().flatten().flatten();
        files
            .map(|f| (f.file_name().into_string().unwrap(), std::fs::read(f.path()).unwrap()[0]))
            .collect()
    }

    fn work(&self) -> PathBuf {
        self.own.path().join("run/slot-saves")
    }

    fn in_memory(&self, end: &str) -> Vec<u8> {
        std::fs::read(self.work().join(format!("Slug.{end}"))).unwrap()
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

fn counts(all: &[(&str, u8)]) -> BTreeMap<String, u8> {
    all.iter().map(|(name, n)| (name.to_string(), *n)).collect()
}

#[test]
fn the_core_has_the_cards_saves_as_they_are_and_the_card_gets_what_it_makes_of_them() {
    let c = Console::new();
    c.put(ROM, &[5; 0x200]);
    for (name, n) in [(NV, 5), (SRM, 6), (MCR, 7)] {
        c.put(name, &save(name, n));
    }
    let mut s = c.playing();
    assert_eq!(c.in_memory("nv"), save(NV, 5));
    assert_eq!(c.in_memory("srm"), save(SRM, 6));
    assert_eq!(c.in_memory("mcr"), save(MCR, 7));
    out(&mut s);
    for (name, n) in [(NV, 6), (SRM, 7), (MCR, 8)] {
        assert_eq!(c.on_card(name), Some(save(name, n)), "{name}");
    }
    assert_eq!(c.saves().len(), 3, "another file on the card: {:?}", c.saves());
    assert!(!c.work().exists(), "left in memory");
    assert!(c.copies().is_empty() && s.app().failing_save().is_none());
}

#[test]
fn a_first_game_makes_the_files_the_core_makes() {
    let c = Console::new();
    let _ = std::fs::remove_dir_all(c.root().join("Saves/NEOGEO"));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.saves(), counts(&[("Slug.mcr", 1), ("Slug.nv", 1)]));
}

/// Full or taken out, the card has neither: both wait, off the card too, and go on it later.
#[test]
fn a_card_that_refuses_costs_nothing() {
    let c = Console::new();
    c.put(NV, &save(NV, 5));
    c.put(MCR, &save(MCR, 7));
    let (saves, away) = (c.root().join("Saves"), c.root().join("away"));
    let mut s = c.playing();
    std::fs::rename(&saves, &away).unwrap();
    std::fs::write(&saves, b"").unwrap();
    out(&mut s);
    let failing = s.app().failing_save().unwrap().0;
    assert!(["Slug.nv", "Slug.mcr"].contains(&failing.as_str()), "{failing}");
    // A slot from before this looks at none of these files.
    let ends = c.sheltered();
    assert!(["neo-nv", "neo-mcr"].iter().all(|end| ends.iter().any(|e| e == end)), "{ends:?}");
    // Put in again before the card takes them.
    c.play(&mut s);
    assert_eq!((c.in_memory("nv"), c.in_memory("mcr")), (save(NV, 6), save(MCR, 8)));
    out(&mut s);
    // The console goes off, and the card is good again.
    drop(s);
    std::fs::remove_file(&saves).unwrap();
    std::fs::rename(&away, &saves).unwrap();
    let s = c.boot();
    assert_eq!((c.on_card(NV), c.on_card(MCR)), (Some(save(NV, 7)), Some(save(MCR, 9))));
    assert!(s.app().held_saves().is_empty());
    assert!(c.sheltered().is_empty(), "{:?}", c.sheltered());
}

/// Opening a game for two loads it again: the core closes, and what it saves then is the newest.
#[test]
fn a_game_loaded_again_to_host_goes_on_from_what_the_core_wrote_as_it_closed() {
    let c = Console::new();
    let _link = common::link_port_lock();
    c.put(NV, &save(NV, 5));
    let mut s = c.playing();
    let launches = s.launches();
    s.app_mut().apply(Action::GameMenu);
    s.app_mut().apply(Action::GbaDown(Btn::A));
    until(&mut s, "loaded again", |s| s.launches() > launches && s.has_core());
    assert_eq!(c.on_card(NV), Some(save(NV, 6)), "lost as the game was loaded again");
    until(&mut s, "given back", |_| c.work().join("Slug.nv").exists());
    assert_eq!(c.in_memory("nv"), save(NV, 6));
}

#[test]
fn a_save_cut_in_memory_never_reaches_the_card_and_the_other_one_does() {
    let c = Console::new();
    c.put(ROM, &[2; 0x200]);
    c.put(NV, &save(NV, 5));
    c.put(MCR, &save(MCR, 7));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!((c.on_card(NV), c.on_card(MCR)), (Some(save(NV, 5)), Some(save(MCR, 8))));
}

/// The game started without it: what it makes instead is not the player's save.
#[test]
fn a_save_that_does_not_read_is_not_written_over_and_the_other_one_is_written() {
    let c = Console::new();
    c.put(NV, &save(NV, 5));
    std::fs::create_dir_all(c.root().join(MCR)).unwrap();
    let mut s = c.playing();
    assert_eq!(s.app().failing_save().unwrap().0, "Slug.mcr");
    out(&mut s);
    assert!(c.root().join(MCR).is_dir());
    assert_eq!(c.on_card(NV), Some(save(NV, 6)));
}

/// One a full card cut before this: the core starts from nothing, and what is left of it is kept.
#[test]
fn a_save_too_short_for_the_core_is_copied_before_it_is_written_over() {
    let c = Console::new();
    let cut = save(NV, 5)[..0x8000].to_vec();
    c.put(NV, &cut);
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.on_card(NV).unwrap().len(), 0x10000);
    assert_eq!(c.copies(), [cut]);
}

/// Another console put one there during the game: the game's goes on, that one is kept.
#[test]
fn a_save_the_game_never_saw_is_copied_before_it_is_written_over() {
    let c = Console::new();
    c.put(MCR, &save(MCR, 1));
    let mut s = c.playing();
    c.put(MCR, &save(MCR, 8));
    out(&mut s);
    assert_eq!(c.on_card(MCR), Some(save(MCR, 2)));
    assert_eq!(c.copies(), [save(MCR, 8)]);
}

struct NoInput;

impl slot_input::InputSource for NoInput {
    fn poll(&mut self, _: slot_input::Millis) -> Vec<slot_input::RawEvent> {
        Vec::new()
    }
}

/// Turned off in the game: the core is closed first, and its files are on the card.
#[test]
fn slot_stopped_in_the_game_has_the_last_saves_on_the_card() {
    use slot::frontend::Frontend;
    let c = Console::new();
    c.put(NV, &save(NV, 5));
    let platform = Box::new(slot_power::SimPlatform::at(c.root().to_path_buf()));
    let mut f = Frontend::boot_with(platform, Box::new(StubSink::new()));
    f.app_mut().apply(Action::Insert);
    let end = Instant::now() + Duration::from_secs(20);
    while !matches!(f.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < end, "never played: {:?}", f.app().phase());
        std::thread::sleep(Duration::from_millis(1));
        f.advance(&mut NoInput);
    }
    f.stop();
    assert_eq!(c.saves(), counts(&[("Slug.mcr", 1), ("Slug.nv", 6)]));
}
