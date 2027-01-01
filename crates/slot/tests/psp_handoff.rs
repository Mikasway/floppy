mod common;

use std::path::Path;

use common::tmp_root_with_carts;
use slot::app::{App, Phase, EJECT_S};
use slot::audio::Sfx;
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
    assert!(a.hands_over(), "no core is to load for a game going to PPSSPP");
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
        a.hands_over(),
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
    assert!(!a.hands_over());
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn a_ppsspp_that_could_not_start_leaves_psp_games_to_the_core() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    std::fs::write(d.path().join("System/PPSSPP/broken"), b"exit 127").unwrap();
    let mut a = App::boot(d.path());
    a.update(1.0);
    assert!(!a.hands_over());
    assert!(!a.relaunching(), "slot handed a game to a PPSSPP marked broken");
}

/// Starts the card's PSP game and plays its way in: whether slot stepped aside for PPSSPP.
fn handed_over(root: &Path) -> bool {
    let mut a = App::boot(root);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.relaunching()
}

// A hard link stands for any link, where Windows lets a user make no symbolic one.
#[test]
fn the_note_is_never_written_through_what_was_left_in_its_place() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let (note, theirs) = (run.0.path().join("slot-external"), run.0.path().join("theirs"));
    std::fs::write(&theirs, "kept").unwrap();
    std::fs::hard_link(&theirs, &note).unwrap();
    assert!(handed_over(d.path()));
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
    let rom = d.path().join("Games").join("PSP").join("Game.iso");
    assert_eq!(std::fs::read_to_string(&note).unwrap(), format!("psp\n{}\n\n{}\n", rom.display(), SlotState::default().zone.posix()));
}

#[test]
fn ppsspp_gets_the_picture_of_the_game_for_its_menu() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let picture = run.0.path().join("slot-game.png");
    std::fs::write(&picture, "the last game's").unwrap();
    assert!(handed_over(d.path()));
    let png = std::fs::File::open(&picture).unwrap();
    let info = png::Decoder::new(std::io::BufReader::new(png)).read_info().unwrap();
    assert!(info.info().width > 200 && info.info().height > 200, "{:?}", info.info());
}

#[test]
fn ppsspp_gets_the_achievements_of_the_game_and_no_account() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let left = run.0.path().join("slot-achievements");
    std::fs::write(&left, "the last game's").unwrap();
    assert!(handed_over(d.path()));
    assert!(!left.exists(), "without an account there is nothing to give");

    let d = psp_card(true);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        d.path().join("Config/retroachievements.toml"),
        "enabled = true\nusername = 'Player'\ntoken = 'fixture-token'\n",
    )
    .unwrap();
    let account = d.path().join("Saves/RetroAchievements").join(slot_achievements::md5_hex(b"player"));
    std::fs::create_dir_all(&account).unwrap();
    let hash = "0123456789abcdef0123456789abcdef";
    let rom = d.path().join("Games").join("PSP").join("Game.iso");
    let rom = rom.display().to_string().replace('\\', "\\\\");
    std::fs::write(
        account.join("library.json"),
        format!(r#"{{"{rom}":{{"size":0,"modified_ns":0,"hash":"{hash}","console":41}}}}"#),
    )
    .unwrap();
    std::fs::write(
        account.join(format!("{hash}.json")),
        r#"[{"ID":1,"ConsoleID":41,"Title":"A game","Achievements":[{"ID":7,"Title":"One","Description":"","Points":5,"Flags":3,"MemAddr":"0xH000000=1"}]},[]]"#,
    )
    .unwrap();
    assert!(handed_over(d.path()));
    let text = std::fs::read_to_string(&left).expect("PPSSPP was not given the achievements");
    assert!(text.starts_with(&format!("floppy-achievements 1\n{hash}\n")), "{text}");
    assert!(!text.contains("fixture-token") && !text.contains("Player"), "{text}");
}

#[test]
fn a_note_that_cannot_be_left_hands_nothing_over() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    std::fs::create_dir(run.0.path().join("slot-external")).unwrap();
    assert!(!handed_over(d.path()));
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_in_place_of_the_note_is_replaced() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let (note, theirs) = (run.0.path().join("slot-external"), run.0.path().join("theirs"));
    std::fs::write(&theirs, "kept").unwrap();
    std::os::unix::fs::symlink(&theirs, &note).unwrap();
    assert!(handed_over(d.path()));
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "kept");
    assert!(std::fs::symlink_metadata(&note).unwrap().is_file());
}

#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_the_note_does_not_freeze_slot() {
    use std::os::unix::ffi::OsStrExt;
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let note = run.0.path().join("slot-external");
    let c_path = std::ffi::CString::new(note.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let (tx, rx) = std::sync::mpsc::channel();
    let root = d.path().to_path_buf();
    std::thread::spawn(move || tx.send(handed_over(&root)));
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(30)), Ok(true));
    assert!(std::fs::symlink_metadata(&note).unwrap().is_file());
}

/// The note of a start, as if the game had begun `secs` earlier.
fn begun_earlier(run: &Path, secs: u64) {
    let path = run.join("slot-outside-since");
    let note = std::fs::read_to_string(&path).expect("no time of the start left");
    let (since, game) = note.split_once('\n').unwrap();
    let since = since.parse::<u64>().unwrap() - secs;
    std::fs::write(&path, format!("{since}\n{game}")).unwrap();
}

#[test]
fn a_game_played_in_ppsspp_heads_the_file_and_its_time_is_added_at_the_return() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    let played = || std::fs::read_to_string(d.path().join("Config/played.txt")).unwrap();
    std::fs::write(d.path().join("Config/played.txt"), "50 7 gba/Zzz\n100 7 psp/Game\n").unwrap();
    assert!(handed_over(d.path()));
    let text = played();
    assert!(text.starts_with("100 ") && text.ends_with(" psp/Game\n50 7 gba/Zzz\n"), "{text}");
    begun_earlier(run.0.path(), 30);
    drop(App::boot(d.path()));
    let secs = |text: String| text.split(' ').next().unwrap().parse::<u64>().unwrap();
    let first = secs(played());
    assert!((130..=135).contains(&first), "{}", played());
    // Once.
    drop(App::boot(d.path()));
    assert_eq!(secs(played()), first);
}

#[test]
fn back_from_ppsspp_the_umd_leaves_the_slot_once() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let run = RunDir::set();
    assert!(handed_over(d.path()));
    std::fs::remove_file(run.0.path().join("slot-external")).unwrap();

    let mut a = App::boot(d.path());
    assert!(matches!(a.phase(), Phase::Ejecting { cart, .. } if cart == "Game"), "{:?}", a.phase());
    assert_eq!(a.seat(), 1.0);
    // The first picture of slot takes longer than the whole eject on the console.
    a.update(0.6);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }) && a.seat() > 0.8, "skipped: {:?}", a.phase());
    let mut heard: Vec<Sfx> = a.take_sfx().into_iter().collect();
    let frames = (1..200).find(|_| {
        a.update(1.0 / 60.0);
        heard.extend(a.take_sfx());
        matches!(a.phase(), Phase::Shelf)
    });
    assert_eq!(heard, [Sfx::Eject]);
    let long = (EJECT_S * 60.0).ceil() as u32;
    assert!(frames.is_some_and(|n| n <= long + 1), "{frames:?} frames for an eject of {long}");
    assert!(!a.relaunching() && !a.hands_over(), "back, it started again");
    assert_eq!(a.selected_cart().map(|c| c.stem.as_str()), Some("Game"));
    // The console turned on again.
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));
}

#[test]
fn a_psp_game_that_never_started_does_not_come_out_of_the_slot() {
    let _alone = run_dir_lock();
    let d = psp_card(true);
    let _run = RunDir::set();
    assert!(handed_over(d.path()));
    let broken = d.path().join("System/PPSSPP/broken");
    std::fs::write(&broken, b"exit 127").unwrap();
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));
    // Nor later, once PPSSPP is repaired.
    std::fs::remove_file(&broken).unwrap();
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));
}
