mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
use slot_store::{read_slot_state, write_slot_state, Platform, SlotState};

fn psp_card(with_ppsspp: bool) -> tempfile::TempDir {
    let d = tmp_root_with_carts(&["Zzz"]);
    let games = d.path().join("Games/PSP");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("Game.iso"), vec![0u8; 0x200]).unwrap();
    if with_ppsspp {
        for dir in ["System/PPSSPP", "System/external"] {
            std::fs::create_dir_all(d.path().join(dir)).unwrap();
        }
        std::fs::write(d.path().join("System/PPSSPP/PPSSPPSDL"), b"elf").unwrap();
        std::fs::write(d.path().join("System/external/psp.sh"), b"#").unwrap();
    }
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Game".into()),
            cart_platform: Some(Platform::Psp),
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

/// `SLOT_RUN` belongs to the whole process, and `App::boot` leaves its loading mark in the folder
/// it names. Run as threads of one process, these tests would write that mark into each other's
/// folder, and a game found marked at boot is not seated again. Each test holds this for its
/// whole run, and the one that sets the variable takes it away when it is done.
fn run_dir_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct RunDir(tempfile::TempDir);

impl RunDir {
    fn set() -> RunDir {
        let run = tempfile::tempdir().unwrap();
        std::env::set_var("SLOT_RUN", run.path());
        RunDir(run)
    }
}

impl Drop for RunDir {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

#[test]
fn a_psp_game_goes_to_ppsspp_and_slot_comes_back_on_the_shelf() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let run = &run.0;
    let mut a = App::boot(d.path());
    assert!(a.hands_to_ppsspp(), "no core is to load for a game going to PPSSPP");
    assert!(
        !run.path().join("slot-external").exists(),
        "handed over before the UMD went in"
    );
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    let note = std::fs::read_to_string(run.path().join("slot-external")).expect("no note left");
    let mut lines = note.lines();
    assert_eq!(lines.next(), Some("psp"));
    assert!(
        Path::new(lines.next().unwrap()).ends_with("Games/PSP/Game.iso"),
        "{note}"
    );
    assert!(a.relaunching(), "slot did not step aside for PPSSPP");
    assert!(
        a.hands_to_ppsspp(),
        "once handed over, the PSP core would load while slot steps aside"
    );
    assert!(!matches!(a.phase(), Phase::Playing { .. }));
    let state = read_slot_state(d.path());
    assert_eq!(state.cart, None, "the PSP game stays seated: slot would hand it over forever");
}

#[test]
fn back_from_ppsspp_the_only_game_of_the_card_waits_on_the_shelf() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    std::fs::remove_file(d.path().join("Games/GBA/Zzz.gba")).unwrap();
    let _run = RunDir::set();
    for relaunched in [true, false] {
        let mut a = App::boot(d.path());
        for _ in 0..120 {
            a.update(1.0 / 60.0);
        }
        assert_eq!(a.relaunching(), relaunched, "{:?}", a.phase());
        assert_eq!(matches!(a.phase(), Phase::Shelf), !relaunched, "{:?}", a.phase());
    }
}

#[test]
fn without_ppsspp_a_psp_game_plays_on_the_core() {
    let _alone = run_dir_lock();
    let d = psp_card(false);
    let a = App::boot(d.path());
    assert!(!a.relaunching());
    assert!(!a.hands_to_ppsspp());
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn a_ppsspp_that_could_not_start_leaves_psp_games_to_the_core() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    std::fs::write(d.path().join("System/PPSSPP/broken"), b"exit 127").unwrap();
    let mut a = App::boot(d.path());
    a.update(1.0);
    assert!(!a.hands_to_ppsspp());
    assert!(!a.relaunching(), "slot handed a game to a PPSSPP marked broken");
}
