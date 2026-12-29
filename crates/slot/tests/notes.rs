//! The notes of the game being played: More, Notes, a list, and the keyboard over the game.

mod common;

use std::path::PathBuf;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_notes, write_slot_state, KidMode, Platform, SlotState, NOTES_MAX};
use slot_ui::QuickRow;
use tempfile::TempDir;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn to_notes(a: &mut App) {
    a.apply(Action::QuickMenu);
    common::reach(
        a,
        QuickRow::More,
        |a| a.in_game_menu(),
        |a| press(a, Btn::Down),
    );
    press(a, Btn::A);
    common::reach(
        a,
        QuickRow::Notes,
        |a| a.in_game_menu(),
        |a| press(a, Btn::Down),
    );
}

fn file(d: &TempDir) -> PathBuf {
    d.path().join("Notes/GBA/Emerald.txt")
}

fn put(d: &TempDir, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(file(d).parent().unwrap()).unwrap();
    std::fs::write(file(d), text).unwrap();
}

/// The list of notes open, over a file that holds `text`.
fn listed(text: &str) -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    if !text.is_empty() {
        put(&d, text);
    }
    let mut a = app_playing_in(d.path(), "Emerald");
    to_notes(&mut a);
    press(&mut a, Btn::A);
    assert!(a.note_view().is_some(), "the list did not open");
    (d, a)
}

fn view(a: &App) -> (Vec<String>, usize) {
    let (notes, selected) = a.note_view().expect("the list is closed");
    (notes.to_vec(), selected)
}

fn typed(a: &App) -> String {
    a.keyboard().expect("no keyboard").text()
}

/// Finds the key and presses it.
fn key(a: &mut App, label: &str) {
    let rows = a.keyboard().unwrap().rows().len();
    for _ in 0..rows {
        let kb = a.keyboard().unwrap();
        let row = kb.rows()[kb.row()];
        if let Some(col) = row.iter().position(|cap| kb.label(*cap) == label) {
            while a.keyboard().unwrap().col() != col {
                press(a, Btn::Right);
            }
            return press(a, Btn::A);
        }
        press(a, Btn::Down);
    }
    panic!("no key {label}");
}

fn write(a: &mut App, text: &str) {
    for ch in text.chars() {
        match ch {
            ' ' => press(a, Btn::X),
            c if c.is_ascii_uppercase() => {
                press(a, Btn::Select);
                key(a, &c.to_string());
                press(a, Btn::Select);
            }
            c => key(a, &c.to_string()),
        }
    }
}

#[test]
fn a_note_written_over_the_game_is_on_the_card_and_on_top() {
    let (d, mut a) = listed("");
    assert_eq!(view(&a), (vec![], 0));
    assert!(!d.path().join("Notes").exists(), "a look made a folder");
    for (text, notes) in [
        ("gT7m", vec!["gT7m"]),
        ("cle 4512", vec!["cle 4512", "gT7m"]),
    ] {
        while view(&a).1 > 0 {
            press(&mut a, Btn::Up);
        }
        press(&mut a, Btn::A);
        assert_eq!(typed(&a), "");
        write(&mut a, text);
        press(&mut a, Btn::Start);
        assert!(a.keyboard().is_none());
        assert_eq!(read_notes(&file(&d)).unwrap(), notes);
        assert_eq!(view(&a), (notes.iter().map(|n| n.to_string()).collect(), 1));
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn y_drops_what_was_typed() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, "ab");
    press(&mut a, Btn::Y);
    assert!(a.keyboard().is_none());
    assert_eq!(view(&a), (vec![], 0));
    assert!(!d.path().join("Notes").exists());
}

#[test]
fn a_note_of_spaces_makes_nothing() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, "  ");
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert!(!d.path().join("Notes").exists());
}

#[test]
fn b_comes_back_to_the_row_and_menu_to_the_game() {
    let (_d, mut a) = listed("un\n");
    press(&mut a, Btn::B);
    assert!(a.note_view().is_none());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Notes));
    press(&mut a, Btn::A);
    a.apply(Action::QuickMenu);
    assert!(a.note_view().is_none());
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn a_note_is_changed_in_its_place_and_emptied_it_goes() {
    let (d, mut a) = listed("un\r\n\r\ndeux\r\ntrois\r\n");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(typed(&a), "deux");
    write(&mut a, "2");
    press(&mut a, Btn::Start);
    assert_eq!(
        std::fs::read(file(&d)).unwrap(),
        b"un\r\n\r\ndeux2\r\ntrois\r\n"
    );
    assert_eq!(view(&a).1, 2, "the cursor left the note");
    press(&mut a, Btn::A);
    for _ in 0.."deux2".len() {
        press(&mut a, Btn::B);
    }
    press(&mut a, Btn::Start);
    assert_eq!(std::fs::read(file(&d)).unwrap(), b"un\r\n\r\ntrois\r\n");
    assert_eq!(view(&a), (vec!["un".into(), "trois".into()], 2));
    // The last one gone, the cursor stays on a row there is.
    press(&mut a, Btn::A);
    for _ in 0.."trois".len() {
        press(&mut a, Btn::B);
    }
    press(&mut a, Btn::Start);
    assert_eq!(view(&a), (vec!["un".into()], 1));
}

#[test]
fn the_cursor_goes_round_the_rows() {
    let (_d, mut a) = listed("1\n2\n3\n4\n5\n6\n7\n8\n");
    press(&mut a, Btn::Up);
    assert_eq!(view(&a).1, 8);
    press(&mut a, Btn::Down);
    assert_eq!(view(&a).1, 0);
    press(&mut a, Btn::R1);
    assert_eq!(view(&a).1, 6);
    press(&mut a, Btn::R1);
    assert_eq!(view(&a).1, 8);
    press(&mut a, Btn::L1);
    assert_eq!(view(&a).1, 2);
}

#[test]
fn a_note_stops_at_eighty_letters() {
    let (d, mut a) = listed(&format!("{}\n", "a".repeat(79)));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    write(&mut a, "bcd");
    press(&mut a, Btn::Start);
    assert_eq!(
        read_notes(&file(&d)).unwrap(),
        [format!("{}b", "a".repeat(79))]
    );
}

/// Cut to fit the keyboard it would lose its end: it is read here, and changed on a computer.
#[test]
fn a_longer_line_from_a_computer_is_not_opened() {
    let long = "a".repeat(81);
    let (d, mut a) = listed(&format!("{long}\ncourt\n"));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_none());
    assert!(a.refusal_active(a.now()));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(typed(&a), "court");
    assert_eq!(read_notes(&file(&d)).unwrap()[0], long);
}

/// A file where the folder should be: nothing can be written.
#[test]
fn a_note_the_card_refuses_stays_at_the_keyboard() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, "ab");
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(typed(&a), "ab");
    let kb = a.keyboard().unwrap();
    assert!(kb.alert());
    assert_eq!(kb.subtitle(), Some("Note not saved"));
    write(&mut a, "c");
    assert!(
        !a.keyboard().unwrap().alert(),
        "still told off after a change"
    );
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert!(a.keyboard().is_none());
    assert_eq!(read_notes(&file(&d)).unwrap(), ["abc"]);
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
        write(&mut a, "ab");
        stop(&mut a);
        assert_eq!(read_notes(&file(&d)).unwrap(), ["ab", "un"], "{what}");
        // Asleep too long, the console powers off: the note is not written twice.
        a.apply(Action::PowerHold);
        assert_eq!(
            read_notes(&file(&d)).unwrap(),
            ["ab", "un"],
            "{what}, then off"
        );
    }
}

#[test]
fn a_console_woken_is_back_on_the_paused_game() {
    let (d, mut a) = listed("un\n");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    write(&mut a, "2");
    a.apply(Action::LidClose);
    a.apply(Action::LidOpen);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert!(a.keyboard().is_none() && a.note_view().is_none());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Notes));
    assert_eq!(read_notes(&file(&d)).unwrap(), ["un2"]);
}

/// Emptied to be typed again: only START takes a note away.
#[test]
fn a_note_emptied_when_the_lid_closes_is_not_lost() {
    let (d, mut a) = listed("un\n");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    assert_eq!(typed(&a), "");
    a.apply(Action::LidClose);
    assert_eq!(read_notes(&file(&d)).unwrap(), ["un"]);
}

#[test]
fn a_note_the_card_refuses_as_the_lid_closes_is_still_there_after() {
    let (d, mut a) = listed("");
    press(&mut a, Btn::A);
    write(&mut a, "ab");
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    a.apply(Action::LidClose);
    a.apply(Action::LidOpen);
    assert_eq!(typed(&a), "ab");
    assert!(a.keyboard().unwrap().alert());
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(&d)).unwrap(), ["ab"]);
}

#[test]
fn a_file_changed_meanwhile_loses_nothing() {
    let (d, mut a) = listed("un\ndeux\n");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    put(&d, "neuf\ndeux\n");
    write(&mut a, "2");
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(&d)).unwrap(), ["un2", "neuf", "deux"]);
}

#[test]
fn a_file_too_big_does_not_open_and_is_left_alone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let text = vec![b'a'; NOTES_MAX + 1];
    put(&d, &text);
    let mut a = app_playing_in(d.path(), "Emerald");
    to_notes(&mut a);
    press(&mut a, Btn::A);
    assert!(a.note_view().is_none());
    assert!(a.refusal_active(a.now()));
    assert_eq!(std::fs::read(file(&d)).unwrap(), text);
}

#[test]
fn the_row_is_off_in_a_linked_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    assert!(
        !a.in_game_off().contains(&QuickRow::Notes),
        "off with no note yet"
    );
    a.begin_link(0);
    assert!(a.in_game_off().contains(&QuickRow::Notes));
}

#[test]
fn a_child_has_no_notes() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put(&d, "un\n");
    let state = SlotState {
        cart: Some("Emerald".into()),
        clock_set: true,
        kid_mode: KidMode::Shelves,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.apply(Action::QuickMenu);
    assert!(a.in_game_menu().is_none() && a.note_view().is_none());
}

/// The word is in the French of the menus: a note that reads the same is not.
#[test]
fn a_note_is_listed_as_it_was_typed() {
    let (_d, a) = listed("Save\ngT7m \u{1b}Qx\n");
    assert_eq!(view(&a).0, ["Save", "gT7m Qx"]);
}

#[test]
fn every_console_has_its_notes() {
    // A port runs in slot's place: it has no menu of slot's.
    for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Port) {
        let d = tmp_root_with_carts(&[]);
        let ext = if platform == Platform::Ps1 {
            "iso"
        } else {
            platform.extensions()[0]
        };
        let tag = platform.dir_name();
        let game = d.path().join(format!("Games/{tag}/Jeu.{ext}"));
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, vec![0u8; 0x200]).unwrap();
        common::ready_dreamcast(d.path(), &game);
        std::fs::create_dir_all(d.path().join("BIOS")).unwrap();
        std::fs::write(d.path().join("BIOS/neogeo.zip"), b"zip").unwrap();
        let mut a = app_playing_in(d.path(), "Jeu");
        a.set_platform(platform);
        to_notes(&mut a);
        press(&mut a, Btn::A);
        press(&mut a, Btn::A);
        write(&mut a, "ab");
        press(&mut a, Btn::Start);
        let path = d.path().join(format!("Notes/{tag}/Jeu.txt"));
        assert_eq!(read_notes(&path).unwrap(), ["ab"], "{platform:?}");
    }
}

const SECRET: &str = "zqsecretqz";

/// What a session with notes prints, run by the test below in a process of its own.
#[test]
#[ignore = "run by a_note_is_never_in_the_log"]
fn a_session_with_a_secret() {
    let (d, mut a) = listed(&format!("{SECRET}1\n"));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    write(&mut a, "2");
    // Not a leftover: the test below also looks for the secret in what these print as `Debug`.
    eprintln!("{:?} {:?} {:?}", a.keyboard(), a.keyboard_for(), a.phase());
    std::fs::rename(d.path().join("Notes"), d.path().join("Aside")).unwrap();
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    press(&mut a, Btn::Start);
    a.apply(Action::LidClose);
    a.apply(Action::LidOpen);
    std::fs::remove_file(d.path().join("Notes")).unwrap();
    press(&mut a, Btn::Start);
    assert_eq!(read_notes(&file(&d)).unwrap(), [format!("{SECRET}12")]);
}

/// A note may be a password, and the log goes in the report a player sends.
#[test]
fn a_note_is_never_in_the_log() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_session_with_a_secret",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("slot: notes:"),
        "the failed write is not in the log: {said}"
    );
    assert!(!said.contains(SECRET), "{said}");
}
