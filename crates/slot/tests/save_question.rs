//! A game two consoles played each on its own asks, when it is started, which save to go on
//! with. Every console and every core the same way, and nothing changes before the answer.

mod common;
#[path = "common/patches.rs"]
mod patches;

use std::path::Path;
use std::sync::RwLock;
use std::time::{Duration, Instant, UNIX_EPOCH};

use common::{app_booting_at, app_playing_with, tmp_root_with_carts, Clock, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::save_choice::settle::Pick;
use slot::save_choice::{store, Aside, Choice};
use slot::persist::Snapshot;
use slot::save_shelter::Place;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, KidMode, SlotState};
use slot_ui::Toast;
use tempfile::TempDir;

const SAV: &str = "Saves/GBA/Emerald.sav";
const RESUME: &str = "States/GBA/mgba/Emerald/resume.state";

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn read(root: &Path, path: &str) -> Vec<u8> {
    std::fs::read(root.join(path)).unwrap()
}

fn aside(path: &str) -> Aside {
    let copy = format!("Backups/sync/2026-12-24/{path}");
    Aside { path: path.to_string(), copy }
}

/// `files` as Salon's sync leaves them: its own in place, those of here aside.
fn replaced(root: &Path, game: &str, files: &[&str]) {
    for path in files {
        put(root, path, b"salon");
        put(root, &aside(path).copy, b"here");
    }
    let mut all = store::load(root);
    all.push(Choice {
        game: game.to_string(),
        from: "bbbb0002".into(),
        from_name: "Salon".into(),
        mine_time: 1_798_000_000,
        files: files.iter().map(|p| aside(p)).collect(),
        resumes: Vec::new(),
        back: false,
    });
    store::save(root, &all).unwrap();
}

/// `SLOT_RUN` belongs to the whole process, and an app booted with it leaves its loading mark
/// there, for another test to find: none boots while it is set.
static RUN: RwLock<()> = RwLock::new(());

/// `play` with a `/run` that has the lock of BaseOS's udevd: without it no port starts.
fn with_udevd(play: impl FnOnce()) {
    let _alone = RUN.write().unwrap_or_else(|e| e.into_inner());
    let run = tempfile::tempdir().unwrap();
    put(run.path(), "udev/baseos-udevd.lock", b"");
    std::env::set_var("SLOT_RUN", run.path());
    play();
    std::env::remove_var("SLOT_RUN");
}

fn boot(root: &Path, state: SlotState) -> (App, Clock) {
    let _run = RUN.read().unwrap_or_else(|e| e.into_inner());
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    app_booting_at(root, CLOCK_IS_SET)
}

/// Emerald on the shelf, replaced by Salon's.
fn emerald() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    replaced(d.path(), SAV, &[SAV]);
    let (a, _) = boot(d.path(), SlotState::default());
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// Until the answer is carried out.
fn settled(a: &mut App) {
    let end = Instant::now() + Duration::from_secs(20);
    while a.save_question().is_some_and(|q| q.working()) {
        assert!(Instant::now() < end, "it never ends");
        std::thread::sleep(Duration::from_millis(2));
        a.update(1.0 / 60.0);
    }
}

fn goes_in(a: &App) -> bool {
    matches!(a.phase(), Phase::Inserting { .. })
}

fn picked(a: &App) -> Pick {
    a.save_question().expect("nothing is asked").picked()
}

#[test]
fn the_save_in_place_is_played_and_no_save_is_written() {
    let (d, mut a) = emerald();
    let before = std::fs::metadata(d.path().join(SAV)).unwrap().modified().unwrap();
    press(&mut a, Btn::A);
    assert_eq!(picked(&a), Pick::InPlace);
    assert!(!goes_in(&a), "started before the answer");
    assert!(a.sync_waits(), "a sync could replace the save asked about");
    assert_eq!(a.save_question().unwrap().words().from, "Salon");
    press(&mut a, Btn::A);
    settled(&mut a);
    assert!(goes_in(&a));
    assert!(a.sync_waits(), "a sync could replace it as the game goes in");
    assert!(a.save_question().is_none());
    assert_eq!(read(d.path(), SAV), b"salon");
    let after = std::fs::metadata(d.path().join(SAV)).unwrap().modified().unwrap();
    assert_eq!(before, after);
    assert_eq!(read(d.path(), &aside(SAV).copy), b"here", "the other one is kept");
    assert!(!d.path().join("Backups/restore").exists());
    assert!(store::load(d.path()).is_empty(), "it would ask again");
}

#[test]
fn down_then_a_puts_the_save_of_here_back() {
    let (d, mut a) = emerald();
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    assert_eq!(picked(&a), Pick::Mine);
    press(&mut a, Btn::Down);
    assert_eq!(picked(&a), Pick::Mine);
    press(&mut a, Btn::Up);
    assert_eq!(picked(&a), Pick::InPlace);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    settled(&mut a);
    assert!(goes_in(&a));
    assert_eq!(read(d.path(), SAV), b"here");
    assert!(store::load(d.path()).is_empty());
}

#[test]
fn back_changes_nothing_and_it_is_asked_again() {
    let (d, mut a) = emerald();
    for _ in 0..2 {
        press(&mut a, Btn::A);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::B);
        a.update(1.0 / 60.0);
        assert!(a.save_question().is_none());
        assert!(matches!(a.phase(), Phase::Shelf));
        assert_eq!(read(d.path(), SAV), b"salon");
        assert_eq!(store::load(d.path()).len(), 1);
    }
    press(&mut a, Btn::A);
    assert_eq!(picked(&a), Pick::InPlace);
}

#[test]
fn the_other_keys_do_nothing_while_it_asks() {
    let (_d, mut a) = emerald();
    press(&mut a, Btn::A);
    for action in [Action::Insert, Action::QuickMenu, Action::ShelfRight, Action::Favorite] {
        a.apply(action);
        a.update(1.0 / 60.0);
        assert!(a.save_question().is_some() && matches!(a.phase(), Phase::Shelf), "{action:?}");
    }
    assert!(!matches!(a.input_context(), slot_input::Context::Shelf));
}

#[test]
fn turned_off_or_asleep_is_back() {
    for action in [Action::PowerTap, Action::PowerHold] {
        let (d, mut a) = emerald();
        press(&mut a, Btn::A);
        press(&mut a, Btn::Down);
        a.apply(action);
        assert!(a.save_question().is_none(), "{action:?}");
        assert_eq!(read(d.path(), SAV), b"salon");
        assert_eq!(store::load(d.path()).len(), 1);
    }
}

#[test]
fn an_answer_already_given_is_carried_out_when_the_console_sleeps() {
    let (d, mut a) = emerald();
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    a.apply(Action::PowerTap);
    assert_eq!(read(d.path(), SAV), b"here");
    assert!(store::load(d.path()).is_empty());
    assert!(!goes_in(&a), "a game started asleep");
}

#[test]
fn a_child_is_not_asked_and_the_note_stays() {
    let d = tmp_root_with_carts(&["Emerald"]);
    replaced(d.path(), SAV, &[SAV]);
    let kid = SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() };
    let (mut a, _) = boot(d.path(), kid);
    press(&mut a, Btn::A);
    assert!(a.save_question().is_none());
    assert!(goes_in(&a));
    assert_eq!(store::load(d.path()).len(), 1);
}

#[test]
fn a_held_press_still_starts_from_the_save() {
    for (held, clean) in [(false, false), (true, true)] {
        let d = tmp_root_with_carts(&["Emerald"]);
        replaced(d.path(), SAV, &[SAV]);
        let resume = SlotState { resume_insert: true, ..SlotState::default() };
        let (mut a, _) = boot(d.path(), resume);
        a.apply(Action::GbaDown(Btn::A));
        for _ in 0..if held { 120 } else { 0 } {
            a.update(1.0 / 60.0);
        }
        a.apply(Action::GbaUp(Btn::A));
        assert_eq!(picked(&a), Pick::InPlace, "held: {held}");
        press(&mut a, Btn::A);
        settled(&mut a);
        assert!(
            matches!(a.phase(), Phase::Inserting { clean: c, .. } if *c == clean),
            "held: {held}"
        );
    }
}

#[test]
fn a_save_that_cannot_come_back_starts_nothing_and_is_asked_again() {
    let (d, mut a) = emerald();
    // A file where the copy of the save in place would go.
    put(d.path(), "Backups/restore", b"");
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    settled(&mut a);
    assert!(a.save_question().is_none());
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(a.toast(), Some(Toast::SaveNotChanged));
    assert_eq!(read(d.path(), SAV), b"salon");
    press(&mut a, Btn::A);
    assert_eq!(picked(&a), Pick::InPlace);
}

#[test]
fn every_console_asks_in_the_same_words() {
    const PSP: &str = "Saves/PSP/SAVEDATA/ULES00001";
    let games: [(&str, &str, &[&str], Option<&str>); 6] = [
        ("Games/GBA/Game.gba", "Saves/GBA/Game.sav", &["Saves/GBA/Game.sav"], None),
        ("Games/GB/Game.gb", "Saves/GB/Game.srm", &["Saves/GB/Game.srm"], None),
        ("Games/SNES/Game.sfc", "Saves/SNES/Game.srm", &["Saves/SNES/Game.srm"], None),
        ("Games/NDS/Game.nds", "Saves/NDS/Game.sav", &["Saves/NDS/Game.sav"], None),
        (
            "Games/PSP/Game.iso",
            PSP,
            &["Saves/PSP/SAVEDATA/ULES00001A/DATA.BIN", "Saves/PSP/SAVEDATA/ULES00001B/DATA.BIN"],
            Some("Unknown PSP game"),
        ),
        (
            "Games/PORTS/Blobby Volley 2.port",
            "Saves/PORTS/blobbyvolley2",
            &["Saves/PORTS/blobbyvolley2/config.xml"],
            None,
        ),
    ];
    for (rom, game, files, title) in games {
        if rom.ends_with(".nds") && !cfg!(feature = "nds") {
            continue;
        }
        let d = tmp_root_with_carts(&[]);
        let body = if rom.ends_with(".port") { b"blobbyvolley2\n".to_vec() } else { vec![0; 0x8000] };
        put(d.path(), rom, &body);
        for file in ["blobby.aarch64", "gptokeyb", "blobby.gptk", "libs/libphysfs.so.1", "gl4es/libGL.so.1"] {
            put(d.path(), &format!("Games/PORTS/blobbyvolley2/{file}"), b"x");
        }
        for file in ["port.sh", "psp.sh"] {
            put(d.path(), &format!("System/external/{file}"), b"x");
        }
        put(d.path(), "System/PPSSPP/PPSSPPSDL", b"x");
        put(d.path(), "System/PPSSPP/lib/libSDL2-2.0.so.0", b"x");
        replaced(d.path(), game, files);
        let (mut a, _) = boot(d.path(), SlotState::default());
        assert!(a.browsed_rom().is_some_and(|r| r.ends_with(rom)), "{:?}", a.browsed_rom());
        with_udevd(|| {
            press(&mut a, Btn::A);
            let why = a.launch_notice().cloned();
            let words = a.save_question().unwrap_or_else(|| panic!("{rom}: {why:?}")).words();
            assert_eq!((words.from.as_str(), words.game.as_deref()), ("Salon", title), "{rom}");
            press(&mut a, Btn::Down);
            press(&mut a, Btn::A);
            settled(&mut a);
        });
        assert!(goes_in(&a), "{rom}");
        for file in files {
            assert_eq!(read(d.path(), file), b"here", "{file}");
        }
    }
}

#[test]
fn two_saves_waiting_are_both_asked_before_the_game() {
    let d = tmp_root_with_carts(&[]);
    put(d.path(), "Games/PSP/Game.iso", &[0; 0x8000]);
    for id in ["ULES00001", "ULES00002"] {
        let game = format!("Saves/PSP/SAVEDATA/{id}");
        replaced(d.path(), &game, &[&format!("{game}/DATA.BIN")]);
    }
    let (mut a, _) = boot(d.path(), SlotState::default());
    press(&mut a, Btn::A);
    for left in [2, 1] {
        assert_eq!(store::load(d.path()).len(), left);
        assert_eq!(a.save_question().unwrap().words().game.as_deref(), Some("Unknown PSP game"));
        press(&mut a, Btn::A);
        settled(&mut a);
    }
    assert!(goes_in(&a));
}

/// Emerald asked about, its two saves made at these times.
fn dates_said(there: u64, mine: u64, clock_24h: bool) -> [Option<String>; 2] {
    let d = tmp_root_with_carts(&["Emerald"]);
    replaced(d.path(), SAV, &[SAV]);
    let file = std::fs::File::options().write(true).open(d.path().join(SAV)).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(there)).unwrap();
    drop(file);
    let mut all = store::load(d.path());
    all[0].mine_time = mine;
    store::save(d.path(), &all).unwrap();
    let (mut a, _) = boot(d.path(), SlotState { clock_24h, ..SlotState::default() });
    press(&mut a, Btn::A);
    let dates = a.save_question().unwrap().words().dates.clone();
    dates
}

/// Each date is the save's own, with its year: the two may be of different ones.
#[test]
fn a_save_is_dated_with_its_year() {
    let said = |s: &str| Some(s.to_string());
    let dates = dates_said(1_798_150_500, 1_750_000_000, true);
    assert_eq!(dates, [said("2026-12-24 22:15"), said("2025-06-15 15:06")]);
    let dates = dates_said(1_798_150_500, 1_750_000_000, false);
    assert_eq!(dates, [said("2026-12-24 10:15 PM"), said("2025-06-15 3:06 PM")]);
}

/// The console refuses such a time for its own clock too.
#[test]
fn a_save_from_a_clock_never_set_has_no_date() {
    let dates = dates_said(1_577_836_800, 1_577_836_799, true);
    assert_eq!(dates, [Some("2020-01-01 00:00".to_string()), None]);
}

struct Playing(Vec<u8>);

impl Snapshot for Playing {
    fn state(&self) -> Option<Vec<u8>> {
        Some(vec![3; 64])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(self.0.clone())
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
}

/// Playing Emerald, whose save the card refuses once it is out.
fn refused(root: &Path) -> App {
    let mut a = {
        let _run = RUN.read().unwrap_or_else(|e| e.into_inner());
        app_playing_with(root, "Emerald", Box::new(Playing(vec![7; 32])))
    };
    let _ = std::fs::remove_dir_all(root.join("Saves"));
    std::fs::write(root.join("Saves"), b"").unwrap();
    a.apply(Action::Eject);
    a.settle_saves();
    assert!(!a.held_saves().is_empty(), "the card took it");
    let end = Instant::now() + Duration::from_secs(20);
    while !matches!(a.phase(), Phase::Shelf) {
        assert!(Instant::now() < end, "never on the shelf");
        a.update(1.0 / 60.0);
    }
    // The last frame may have started another try, beside what the test does next.
    a.finish_writes();
    a
}

/// The save the card refused is the one in place: written after the answer, it would undo it.
#[test]
fn a_save_still_to_be_written_lands_before_it_is_asked() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = refused(d.path());
    std::fs::remove_file(d.path().join("Saves")).unwrap();
    replaced(d.path(), SAV, &[SAV]);
    std::fs::remove_file(d.path().join(SAV)).unwrap();
    press(&mut a, Btn::A);
    assert_eq!(picked(&a), Pick::InPlace);
    assert!(a.held_saves().is_empty());
    assert_eq!(read(d.path(), SAV), [7; 32]);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    settled(&mut a);
    a.settle_saves();
    assert_eq!(read(d.path(), SAV), b"here", "written over by the late one");
}

#[test]
fn a_card_that_still_refuses_is_not_asked_about() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = refused(d.path());
    let mut note = Choice { game: SAV.into(), files: vec![aside(SAV)], ..Choice::default() };
    note.from_name = "Salon".into();
    note.from = "bbbb0002".into();
    put(d.path(), &aside(SAV).copy, b"here");
    store::save(d.path(), &[note]).unwrap();
    press(&mut a, Btn::A);
    assert!(a.save_question().is_none());
    assert!(goes_in(&a), "as today: from the save still in memory");
    assert_eq!(store::load(d.path()).len(), 1, "asked once the card writes");
}

/// A patched game has the file of its original, and saves of its own.
#[test]
fn a_patched_game_is_asked_about_its_own_save() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let stem = patches::patch_gba(d.path(), "Emerald");
    let own = format!("Saves/GBA/{stem}.sav");
    replaced(d.path(), &own, &[&own]);
    put(d.path(), SAV, b"original");
    let (mut a, _) = boot(d.path(), SlotState::default());
    common::through(&mut a, Btn::Right);
    press(&mut a, Btn::A);
    assert_eq!(picked(&a), Pick::InPlace);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    settled(&mut a);
    assert!(goes_in(&a));
    assert_eq!(read(d.path(), &own), b"here");
    assert_eq!(read(d.path(), SAV), b"original");
    // The original has nothing to ask.
    replaced(d.path(), &own, &[&own]);
    let (mut a, _) = boot(d.path(), SlotState::default());
    press(&mut a, Btn::A);
    assert!(a.save_question().is_none());
    assert!(goes_in(&a));
    assert_eq!(store::load(d.path()).len(), 1);
}

/// The other card has the same game, and a choice of its own waiting.
#[test]
fn an_answer_is_not_for_the_card_put_in_meanwhile() {
    const ID: &str = "Config/card-id.txt";
    let (d, mut a) = emerald();
    let own = tempfile::tempdir().unwrap();
    put(d.path(), ID, &[b'a'; 32]);
    a.open_shelter(&Place::sound(own.path().to_owned()));
    for down in [false, true] {
        put(d.path(), ID, &[b'a'; 32]);
        press(&mut a, Btn::A);
        assert_eq!(picked(&a), Pick::InPlace);
        if down {
            press(&mut a, Btn::Down);
        }
        put(d.path(), ID, &[b'b'; 32]);
        press(&mut a, Btn::A);
        settled(&mut a);
        assert!(a.save_question().is_none());
        assert!(!goes_in(&a));
        assert_eq!(read(d.path(), SAV), b"salon");
        assert_eq!(store::load(d.path()).len(), 1, "its choice is taken away");
    }
    // Nor is anything asked from what that card says.
    press(&mut a, Btn::A);
    assert!(a.save_question().is_none());
    assert_eq!(store::load(d.path()).len(), 1);
}

/// The resume state of here comes back with its save, and is the one the game starts from.
#[test]
fn the_resume_state_of_here_comes_back_with_its_save() {
    let (d, mut a) = emerald();
    let mut all = store::load(d.path());
    all[0].resumes = vec![aside(RESUME)];
    store::save(d.path(), &all).unwrap();
    put(d.path(), &aside(RESUME).copy, b"state of here");
    put(d.path(), RESUME, b"state of salon");
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    settled(&mut a);
    assert_eq!(read(d.path(), RESUME), b"state of here");
}
