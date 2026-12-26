//! The notes of the game in front, from the shelf: System, Notes. The same list, keyboard and
//! file as over the game, for the games slot does not play itself too.

mod common;

use std::path::{Path, PathBuf};

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_notes, write_slot_state, KidMode, Platform, SlotState, NOTES_MAX};
use slot_ui::QuickRow;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn boot(root: &Path, state: SlotState) -> App {
    let state = SlotState { clock_set: true, ..state };
    write_slot_state(root, &state).unwrap();
    let mut a = App::boot(root);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a
}

fn to_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::GameNotes] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::System {
            press(a, Btn::A);
        }
    }
}

fn file(root: &Path) -> PathBuf {
    root.join("Notes/GBA/Emerald.txt")
}

fn put(path: &Path, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The list open from the shelf, over a file that holds `text`.
fn listed(text: &str) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald"]);
    if !text.is_empty() {
        put(&file(d.path()), text);
    }
    let mut a = boot(d.path(), SlotState::default());
    to_row(&mut a);
    press(&mut a, Btn::A);
    assert!(a.note_view().is_some(), "the list did not open");
    (d, a)
}

/// Types the letter the keyboard starts on, `n` times.
fn write(a: &mut App, n: usize) {
    for _ in 0..n {
        press(a, Btn::A);
    }
}

fn view(a: &App) -> Vec<String> {
    a.note_view().expect("the list is closed").0.to_vec()
}

#[test]
fn a_note_of_the_shelf_is_read_over_the_game_and_back() {
    let (d, mut a) = listed("");
    assert!(view(&a).is_empty());
    assert!(!d.path().join("Notes").exists(), "a look made a folder");
    press(&mut a, Btn::A);
    write(&mut a, 2);
    press(&mut a, Btn::Start);
    assert_eq!(view(&a), ["qq"]);
    assert_eq!(read_notes(&file(d.path())).unwrap(), ["qq"]);

    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Notes] {
        common::reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert_eq!(view(&a), ["qq"]);
    press(&mut a, Btn::A);
    write(&mut a, 3);
    press(&mut a, Btn::Start);

    let mut a = boot(d.path(), SlotState::default());
    to_row(&mut a);
    press(&mut a, Btn::A);
    assert_eq!(view(&a), ["qqq", "qq"]);
}

#[test]
fn b_and_menu_come_back_to_the_row() {
    for out in [Action::GbaDown(Btn::B), Action::QuickMenu] {
        let (_d, mut a) = listed("un\n");
        a.apply(out);
        assert!(a.note_view().is_none(), "{out:?}");
        assert_eq!(a.quick_menu(), Some(QuickRow::GameNotes), "{out:?}");
    }
}

#[test]
fn y_drops_what_was_typed_and_an_emptied_note_goes() {
    let (d, mut a) = listed("u\n");
    press(&mut a, Btn::A);
    write(&mut a, 1);
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert_eq!(view(&a), ["u"]);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    press(&mut a, Btn::B);
    press(&mut a, Btn::Start);
    assert!(view(&a).is_empty());
    assert!(read_notes(&file(d.path())).unwrap().is_empty());
}

/// PSP games and ports have no menu of slot's while they run: this is their only way in.
#[test]
fn every_game_has_its_notes_on_the_shelf() {
    for platform in Platform::ALL {
        let d = tmp_root_with_carts(&[]);
        let tag = platform.dir_name();
        let ext = match platform {
            Platform::Ps1 => "iso",
            p => p.extensions()[0],
        };
        let body = match platform {
            Platform::Port => b"blobbyvolley2\n".to_vec(),
            _ => vec![0; 0x8000],
        };
        put(&d.path().join(format!("Games/{tag}/Jeu.{ext}")), body);
        put(&d.path().join("BIOS/neogeo.zip"), b"zip");
        let mut a = boot(d.path(), SlotState::default());
        let cart = a.selected_cart().unwrap_or_else(|| panic!("{platform:?}: not on the shelf"));
        let path = slot_store::note_file(d.path(), cart.platform, &cart.stem);
        to_row(&mut a);
        press(&mut a, Btn::A);
        press(&mut a, Btn::A);
        write(&mut a, 1);
        press(&mut a, Btn::Start);
        assert_eq!(read_notes(&path).unwrap(), ["q"], "{platform:?}");
        assert!(path.starts_with(d.path().join("Notes")), "{path:?}");
        assert!(!a.shelf_menu_off().contains(&QuickRow::GameNotes), "{platform:?}");
    }
}

#[test]
fn what_is_typed_is_kept_when_the_console_stops() {
    type Stop = fn(&mut App);
    let stops: [(&str, Stop); 3] = [
        ("the lid", |a| a.apply(Action::LidClose)),
        ("a tap of power", |a| a.apply(Action::PowerTap)),
        ("power held", |a| a.apply(Action::PowerHold)),
    ];
    for (what, stop) in stops {
        let (d, mut a) = listed("un\n");
        press(&mut a, Btn::A);
        write(&mut a, 2);
        stop(&mut a);
        a.update(1.0 / 60.0);
        assert_eq!(read_notes(&file(d.path())).unwrap(), ["qq", "un"], "{what}");
        a.apply(Action::PowerHold);
        a.update(1.0 / 60.0);
        assert_eq!(read_notes(&file(d.path())).unwrap(), ["qq", "un"], "{what}, then off");
    }
}

#[test]
fn a_note_the_card_refuses_stays_at_the_keyboard() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, 1);
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::Start);
    for _ in 0..5 {
        a.update(1.0 / 60.0);
    }
    let kb = a.keyboard().expect("the keyboard is gone");
    assert!(kb.alert() && kb.text() == "q");
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(d.path())).unwrap(), ["q"]);
}

#[test]
fn a_note_the_card_refuses_as_the_lid_closes_is_still_there_after() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, 2);
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    for lid in [Action::LidClose, Action::LidOpen] {
        a.apply(lid);
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.keyboard().map(|kb| kb.text()).as_deref(), Some("qq"));
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(d.path())).unwrap(), ["qq"]);
}

#[test]
fn a_file_too_big_does_not_open_and_is_left_alone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let text = vec![b'a'; NOTES_MAX + 1];
    put(&file(d.path()), &text);
    let mut a = boot(d.path(), SlotState::default());
    to_row(&mut a);
    press(&mut a, Btn::A);
    assert!(a.note_view().is_none());
    assert!(a.refusal_active(a.now()));
    assert_eq!(std::fs::read(file(d.path())).unwrap(), text);
}

#[test]
fn a_child_and_an_empty_shelf_have_no_such_row() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let hidden = |a: &App| a.hidden_rows().contains(&QuickRow::GameNotes);
    assert!(hidden(&boot(d.path(), SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() })));
    assert!(hidden(&boot(tmp_root_with_carts(&[]).path(), SlotState::default())));
    let a = boot(d.path(), SlotState::default());
    assert!(!hidden(&a) && matches!(a.phase(), Phase::Shelf));
}

const SECRET: &str = "zqsecretqz";

/// What a session with notes prints, run by the test below in a process of its own.
#[test]
#[ignore = "run by a_note_is_never_in_the_log"]
fn a_session_with_a_secret() {
    let (d, mut a) = listed(&format!("{SECRET}\n"));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    write(&mut a, 1);
    // Not a leftover: the test below also looks for the secret in what these print as `Debug`.
    eprintln!("{:?} {:?} {:?}", a.keyboard(), a.keyboard_for(), a.phase());
    std::fs::rename(d.path().join("Notes"), d.path().join("Aside")).unwrap();
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::Start);
    a.apply(Action::LidClose);
    a.apply(Action::LidOpen);
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(d.path())).unwrap(), [format!("{SECRET}q")]);
}

/// A note may be a password, and the log goes in the report a player sends.
#[test]
fn a_note_is_never_in_the_log() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_session_with_a_secret", "--ignored", "--nocapture"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    assert!(out.status.success(), "{said}");
    assert!(said.contains("slot: notes:"), "the failed write is not in the log: {said}");
    assert!(!said.contains(SECRET), "{said}");
}
