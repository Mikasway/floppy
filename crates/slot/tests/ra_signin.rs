mod common;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, KeyboardFor, Phase};
use slot::ra_signin::{Outcome, RaSignIn};
use slot_achievements::LoginError;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::QuickRow;
use tempfile::TempDir;

/// RetroAchievements as the tests see it: one account, "player" with "hunter2".
fn server(_root: &Path, username: &str, password: &str) -> Result<String, LoginError> {
    match (username, password) {
        ("player", "hunter2") => Ok("player".into()),
        _ => Err(LoginError::Refused),
    }
}

/// A server that spells the account its own way.
fn spelled(_root: &Path, _username: &str, _password: &str) -> Result<String, LoginError> {
    Ok("Player".into())
}

fn offline(_root: &Path, _username: &str, _password: &str) -> Result<String, LoginError> {
    Err(LoginError::Offline)
}

static HELD: AtomicBool = AtomicBool::new(true);

fn slow(_root: &Path, _username: &str, _password: &str) -> Result<String, LoginError> {
    while HELD.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok("player".into())
}

fn wait(ra: &mut RaSignIn) -> Outcome {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(outcome) = ra.poll() {
            return outcome;
        }
        assert!(Instant::now() < until, "the login never answered");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_good_password_signs_in_and_a_bad_one_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let mut ra = RaSignIn::with_login(server);
    assert!(ra.submit(root.path(), " player ", "nope".into()));
    assert_eq!(wait(&mut ra), Outcome::Refused);
    assert_eq!(ra.account(), None);
    assert!(ra.submit(root.path(), "player", "hunter2".into()));
    assert_eq!(wait(&mut ra), Outcome::SignedIn);
    assert_eq!(ra.account(), Some("player"));
    assert!(!ra.busy());
}

#[test]
fn the_account_shown_is_the_name_the_server_gave() {
    let root = tempfile::tempdir().unwrap();
    let mut ra = RaSignIn::with_login(spelled);
    assert!(ra.submit(root.path(), "player", "hunter2".into()));
    assert_eq!(wait(&mut ra), Outcome::SignedIn);
    assert_eq!(ra.account(), Some("Player"));
}

#[test]
fn no_network_says_so() {
    let root = tempfile::tempdir().unwrap();
    let mut ra = RaSignIn::with_login(offline);
    assert!(ra.submit(root.path(), "player", "hunter2".into()));
    assert_eq!(wait(&mut ra), Outcome::Offline);
    assert_eq!(ra.account(), None);
}

#[test]
fn the_login_runs_off_the_caller_and_one_at_a_time() {
    let root = tempfile::tempdir().unwrap();
    let mut ra = RaSignIn::with_login(slow);
    let asked = Instant::now();
    assert!(ra.submit(root.path(), "player", "hunter2".into()));
    assert!(
        asked.elapsed() < Duration::from_secs(1),
        "submit never waits"
    );
    assert_eq!(ra.poll(), None, "still out");
    assert!(ra.busy());
    assert!(
        !ra.submit(root.path(), "player", "hunter2".into()),
        "one at a time"
    );
    HELD.store(false, Ordering::Release);
    assert_eq!(wait(&mut ra), Outcome::SignedIn);
}

#[test]
fn a_sign_out_keeps_the_account_shown_until_its_files_are_gone() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("Config")).unwrap();
    let config = root.path().join("Config/retroachievements.toml");
    std::fs::write(
        &config,
        "enabled = true\nusername = \"player\"\ntoken = \"tok\"\n",
    )
    .unwrap();
    let mut ra = RaSignIn::with_login(server);
    ra.load(root.path());
    assert_eq!(
        ra.account(),
        Some("player"),
        "a token from before keeps working"
    );
    ra.sign_out();
    assert_eq!(ra.account(), Some("player"), "shown while signing out");
    assert!(ra.busy() && ra.signing_out());
    assert!(
        !ra.submit(root.path(), "player", "hunter2".into()),
        "no sign-in while signing out"
    );
    ra.signed_out(root.path());
    assert_eq!(ra.account(), Some("player"), "the card still has it");
    assert!(!ra.busy());
    ra.sign_out();
    std::fs::remove_file(&config).unwrap();
    ra.signed_out(root.path());
    assert_eq!(ra.account(), None);
}

fn booted() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    common::connect(&mut a);
    a.set_ra_login(server);
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

fn type_text(a: &mut App, text: &str) {
    for ch in text.chars() {
        let want = ch.to_string();
        let kb = a.keyboard().expect("no keyboard");
        let (r, c) = kb
            .rows()
            .iter()
            .enumerate()
            .find_map(|(r, row)| {
                row.iter()
                    .position(|cap| kb.label(*cap) == want)
                    .map(|c| (r, c))
            })
            .unwrap_or_else(|| panic!("no key for {ch}"));
        for _ in 0..12 {
            if a.keyboard().unwrap().row() == r {
                break;
            }
            press(a, Btn::Down);
        }
        for _ in 0..12 {
            if a.keyboard().unwrap().col() == c {
                break;
            }
            press(a, Btn::Right);
        }
        press(a, Btn::A);
    }
}

fn answered(a: &mut App) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let t = a.now();
        a.tick_ms(t + 16);
        let title = a.update_text().map(|(title, _)| title).unwrap_or_default();
        if title != "Signing in" {
            return title;
        }
        assert!(Instant::now() < until, "the sign-in never answered");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn files_hold(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let path = e.path();
        match path.is_dir() {
            true => files_hold(&path, needle),
            false => {
                std::fs::read(&path).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
            }
        }
    })
}

fn sign_in(a: &mut App, username: &str, password: &str) -> String {
    open_at(a, QuickRow::RaSignIn);
    press(a, Btn::A);
    assert_eq!(a.keyboard_for(), Some(&KeyboardFor::RaUsername));
    type_text(a, username);
    press(a, Btn::Start);
    assert_eq!(
        a.keyboard_for(),
        Some(&KeyboardFor::RaPassword {
            username: username.into()
        })
    );
    let kb = a.keyboard().unwrap();
    assert!(kb.is_masked(), "the password is masked");
    type_text(a, password);
    let kb = a.keyboard().unwrap();
    assert_eq!(kb.text(), password);
    assert_eq!(kb.shown_text(), "*".repeat(password.len()));
    press(a, Btn::Start);
    assert!(a.keyboard().is_none());
    answered(a)
}

#[test]
fn tools_has_the_account_page_with_sign_in_until_signed_in() {
    let (_d, mut a) = booted();
    assert!(QuickRow::NETWORK.contains(&QuickRow::Ra));
    assert_eq!(a.ra_account(), None);
    open_at(&mut a, QuickRow::Ra);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::RaSignIn));
    assert_eq!(
        QuickRow::RaSignIn.shown(&a.hidden_rows()),
        [QuickRow::RaSignIn, QuickRow::RaHardcore, QuickRow::RaHardcoreInfo]
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Ra));
}

#[test]
fn signing_in_on_the_console_keeps_no_password_and_signing_out_forgets_the_account() {
    let (d, mut a) = booted();
    assert_eq!(sign_in(&mut a, "player", "hunter2"), "Signed in");
    assert_eq!(a.ra_account(), Some("player"));
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::RaAccount),
        "the bar left Sign In"
    );
    assert_eq!(
        QuickRow::RaAccount.shown(&a.hidden_rows()),
        [QuickRow::RaAccount, QuickRow::RaSignOut, QuickRow::RaHardcore, QuickRow::RaHardcoreInfo]
    );
    assert!(
        !files_hold(d.path(), b"hunter2"),
        "the password is on no file"
    );
    press(&mut a, Btn::B);
    assert!(a.update_text().is_none());
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::RaSignOut));
    let config = d.path().join("Config/retroachievements.toml");
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(
        &config,
        "enabled = true\nusername = \"player\"\ntoken = \"tok\"\n",
    )
    .unwrap();
    press(&mut a, Btn::A);
    assert_eq!(
        a.ra_account(),
        Some("player"),
        "shown until its files are gone"
    );
    let title = a.update_text().map(|(title, _)| title);
    assert_eq!(title.as_deref(), Some("Signing out"));
    let until = Instant::now() + Duration::from_secs(5);
    while config.exists() {
        assert!(Instant::now() < until, "the sign-out never ended");
        let t = a.now();
        a.tick_ms(t + 16);
        std::thread::sleep(Duration::from_millis(2));
    }
    while a.ra_account().is_some() {
        assert!(Instant::now() < until, "the account never left");
        let t = a.now();
        a.tick_ms(t + 16);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(a.update_text().is_none(), "nothing went wrong");
    assert_eq!(a.quick_menu(), Some(QuickRow::RaSignIn));
}

#[test]
fn a_sign_out_whose_workers_never_stop_gives_up_and_keeps_the_account() {
    use slot::achievements::{Achievements, SIGN_OUT_WAIT_MS};
    // No service runs: its workers can never be seen to stop.
    let mut ach = Achievements::default();
    ach.sign_out(1_000);
    ach.tick(1_000 + SIGN_OUT_WAIT_MS - 1, false, None);
    assert_eq!(ach.take_signed_out(), None, "still waiting");
    ach.tick(1_000 + SIGN_OUT_WAIT_MS, false, None);
    assert_eq!(ach.take_signed_out(), Some(false), "it gave up");
    ach.tick(1_000 + 2 * SIGN_OUT_WAIT_MS, false, None);
    assert_eq!(ach.take_signed_out(), None, "once");
}

#[test]
fn a_wrong_password_says_so_and_signs_nobody_in() {
    let (_d, mut a) = booted();
    assert_eq!(
        sign_in(&mut a, "player", "nope"),
        "Wrong username or password"
    );
    assert_eq!(a.ra_account(), None);
}

#[test]
fn y_cancels_at_either_keyboard() {
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::RaSignIn);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::RaSignIn));
    press(&mut a, Btn::A);
    type_text(&mut a, "player");
    press(&mut a, Btn::Start);
    type_text(&mut a, "hunter2");
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert!(a.update_text().is_none(), "nothing was sent");
    assert_eq!(a.ra_account(), None);
}

#[test]
fn an_empty_username_stays_on_the_keyboard() {
    let (_d, mut a) = booted();
    open_at(&mut a, QuickRow::RaSignIn);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert_eq!(a.keyboard_for(), Some(&KeyboardFor::RaUsername));
    assert!(a.keyboard().unwrap().alert());
}
