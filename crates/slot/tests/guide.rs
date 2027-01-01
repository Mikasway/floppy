mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_guide_spot, GuideSpot, KidMode, Platform, SlotState};
use slot_ui::QuickRow;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
    common::guide_comes(a);
}

fn with_guide(lines: usize) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let dir = d.path().join("Guides/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    let text: String = (0..lines).map(|i| format!("line {i}\n")).collect();
    std::fs::write(dir.join("Emerald.txt"), text).unwrap();
    let a = app_playing_in(d.path(), "Emerald");
    (d, a)
}

fn to_row(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    common::reach(a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    common::reach(a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
}

fn top(a: &App) -> u32 {
    a.guide().expect("the guide is open").spot().line
}

#[test]
fn descriptions_wrap_and_return_to_the_game_menu() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let folder = d.path().join("Descriptions/GBA");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Emerald.txt");
    std::fs::write(&path, "À travers les îles. ".repeat(24)).unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    to_row(&mut a, QuickRow::GameDescription);
    press(&mut a, Btn::A);
    assert!(a.guide().unwrap().wrap());
    press(&mut a, Btn::Y);
    assert!(a.guide().is_none());
    assert_eq!(a.in_game_menu(), Some(QuickRow::GameDescription));
    assert!(read_guide_spot(d.path(), &path).is_none());
}

#[test]
fn the_shelf_description_closes_back_to_its_row() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let folder = d.path().join("Descriptions/GBA");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Emerald.txt"), "Des îles oubliées.").unwrap();
    slot_store::write_slot_state(d.path(), &slot_store::SlotState {
        clock_set: true,
        ..Default::default()
    }).unwrap();
    let mut a = App::boot(d.path());
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::ShelfDescription] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert!(a.guide().unwrap().wrap());
    press(&mut a, Btn::Y);
    assert!(a.guide().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::ShelfDescription));
}

fn shelf(root: &std::path::Path, state: SlotState) -> App {
    slot_store::write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let mut a = App::boot(root);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a
}

fn open_on_shelf(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::GameGuide] {
        common::reach(a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(a, Btn::A);
    }
}

fn put_guide(root: &std::path::Path, tag: &str, stem: &str, bytes: &[u8]) {
    let dir = root.join("Guides").join(tag);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{stem}.txt")), bytes).unwrap();
}

const LINES: &[u8] = &[b'\n'; 200];

fn numbered() -> Vec<u8> {
    [b"start", LINES, b"end"].concat()
}

#[test]
fn the_shelf_opens_the_guide_where_the_game_left_it_and_y_comes_back_to_the_row() {
    let (d, mut a) = with_guide(200);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::R1);
    let left = top(&a);
    assert!(left > 0);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    let mut a = shelf(d.path(), SlotState { cart: None, ..Default::default() });
    for _ in 0..4 {
        if a.selected_cart().unwrap().stem == "Emerald" {
            break;
        }
        press(&mut a, Btn::Right);
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
    }
    open_on_shelf(&mut a);
    assert_eq!(top(&a), left);
    press(&mut a, Btn::Down);
    a.apply(Action::QuickMenu);
    assert!(a.guide().unwrap().help());
    press(&mut a, Btn::B);
    press(&mut a, Btn::Y);
    assert!(a.guide().is_none());
    assert_eq!(a.quick_menu(), Some(QuickRow::GameGuide));
    press(&mut a, Btn::A);
    assert_eq!(top(&a), left + 1);
}

#[test]
fn a_child_and_a_game_without_a_guide_have_no_such_row_on_the_shelf() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let hidden = |state| {
        let mut a = shelf(d.path(), state);
        a.apply(Action::QuickMenu);
        a.hidden_rows().contains(&QuickRow::GameGuide)
    };
    assert!(hidden(SlotState::default()));
    put_guide(d.path(), "GBA", "Emerald", b"text");
    assert!(!hidden(SlotState::default()));
    assert!(hidden(SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() }));
}

/// A PSP game and a port have no such row while they run: the shelf is their way in.
#[test]
fn a_psp_game_and_a_port_have_their_guide_on_the_shelf() {
    for (tag, file, body) in [("PSP", "Jeu.iso", vec![0; 0x8000]), ("PORTS", "Jeu.port", b"blobbyvolley2\n".to_vec())] {
        let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == tag).unwrap();
        let d = tmp_root_with_carts(&[]);
        let game = d.path().join("Games").join(tag).join(file).with_extension(platform.extensions()[0]);
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, body).unwrap();
        let mut a = shelf(d.path(), SlotState::default());
        let stem = a.selected_cart().unwrap_or_else(|| panic!("{tag}: not on the shelf")).stem.clone();
        put_guide(d.path(), tag, &stem, &numbered());
        open_on_shelf(&mut a);
        assert!(a.guide().is_some(), "{tag}");
    }
}

/// Both rows are there, one under the other, and each opens its own.
#[test]
fn a_game_with_a_guide_and_a_booklet_opens_both() {
    let (d, _) = with_guide(20);
    let pages = d.path().join("Guides/GBA/Emerald");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("1.png"), b"x").unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    to_row(&mut a, QuickRow::Guide);
    press(&mut a, Btn::A);
    assert!(a.guide().is_some() && a.booklet().is_none());
    press(&mut a, Btn::Y);
    press(&mut a, Btn::Down);
    assert_eq!(a.in_game_menu(), Some(QuickRow::Booklet));
    press(&mut a, Btn::A);
    assert!(a.booklet().is_some() && a.guide().is_none());
}

#[test]
fn a_guide_that_cannot_be_read_says_so() {
    let d = tmp_root_with_carts(&["Emerald"]);
    put_guide(d.path(), "GBA", "Emerald", b"PK\0\0");
    let mut a = app_playing_in(d.path(), "Emerald");
    to_row(&mut a, QuickRow::Guide);
    press(&mut a, Btn::A);
    assert!(a.guide().is_none());
    assert_eq!(a.toast().map(|t| t.text()).as_deref(), Some("Guide not opened"));
    assert_eq!(a.in_game_menu(), Some(QuickRow::Guide));
    let mut a = shelf(d.path(), SlotState::default());
    open_on_shelf(&mut a);
    assert!(a.guide().is_none());
    assert_eq!(a.toast().map(|t| t.text()).as_deref(), Some("Guide not opened"));
    assert_eq!(a.quick_menu(), Some(QuickRow::GameGuide));
}

#[test]
fn a_game_with_no_guide_has_the_row_off() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    assert!(a.in_game_off().contains(&QuickRow::Guide));
}

#[test]
fn the_guide_row_opens_the_guide_and_y_returns_to_the_row() {
    let (_d, mut a) = with_guide(200);
    to_row(&mut a, QuickRow::Guide);
    press(&mut a, Btn::A);
    assert!(a.guide().is_some());
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    assert_eq!(a.in_game_menu(), None);
    press(&mut a, Btn::Y);
    assert!(a.guide().is_none());
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), Some(QuickRow::Guide));
}

#[test]
fn the_shortcut_opens_and_closes_the_guide_straight_to_the_game() {
    let (_d, mut a) = with_guide(200);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    assert!(a.guide().is_some());
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    assert!(a.guide().is_none());
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn the_shortcut_with_no_guide_does_nothing() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    assert!(a.guide().is_none());
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn the_pad_scrolls_and_the_shoulders_page() {
    let (_d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    assert_eq!(top(&a), 2);
    press(&mut a, Btn::Up);
    assert_eq!(top(&a), 1);
    let rows = a.guide().unwrap().rows(a.canvas()) as u32;
    press(&mut a, Btn::R1);
    assert_eq!(top(&a), rows);
    press(&mut a, Btn::L1);
    press(&mut a, Btn::L1);
    assert_eq!(top(&a), 0);
}

#[test]
fn the_spot_and_zoom_come_back_next_time() {
    let (d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    let zoom = a.guide().unwrap().spot().zoom;
    press(&mut a, Btn::R1);
    press(&mut a, Btn::A);
    let left = a.guide().unwrap().spot();
    assert_eq!(left.zoom, zoom + 1);
    press(&mut a, Btn::Y);
    let path = d.path().join("Guides/GBA/Emerald.txt");
    assert_eq!(read_guide_spot(d.path(), &path), Some(left));
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    assert_eq!(a.guide().unwrap().spot(), left);
}

#[test]
fn the_guide_opens_at_its_saved_spot() {
    let (d, _) = with_guide(500);
    let path = d.path().join("Guides/GBA/Emerald.txt");
    let spot = GuideSpot {
        line: 300,
        col: 0,
        zoom: 1,
        wrap: false,
        mark: None,
    };
    slot_store::write_guide_spot(d.path(), &path, spot).unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    assert_eq!(a.guide().unwrap().spot(), spot);
}

#[test]
fn closing_the_lid_on_the_guide_keeps_the_spot() {
    let (d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::R1);
    let left = a.guide().unwrap().spot();
    a.apply(Action::LidClose);
    assert!(a.guide().is_none());
    let path = d.path().join("Guides/GBA/Emerald.txt");
    assert_eq!(read_guide_spot(d.path(), &path), Some(left));
}

#[test]
fn powering_off_on_the_guide_keeps_the_spot() {
    let (d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::R1);
    let left = a.guide().unwrap().spot();
    a.apply(Action::PowerHold);
    assert!(a.powering_off());
    let path = d.path().join("Guides/GBA/Emerald.txt");
    assert_eq!(read_guide_spot(d.path(), &path), Some(left));
}

#[test]
fn menu_shows_the_help_and_b_puts_it_away_before_leaving() {
    let (_d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    a.apply(Action::QuickMenu);
    assert!(a.guide().unwrap().help());
    press(&mut a, Btn::Down);
    assert_eq!(top(&a), 0, "the pad scrolled under the help");
    press(&mut a, Btn::Y);
    assert!(a.guide().is_some_and(|g| g.help()), "Y left the help");
    press(&mut a, Btn::B);
    assert!(a.guide().is_some_and(|g| !g.help()), "B left the guide");
    a.apply(Action::QuickMenu);
    a.apply(Action::QuickMenu);
    assert!(!a.guide().unwrap().help());
    press(&mut a, Btn::Down);
    assert_eq!(top(&a), 1);
}

#[test]
fn a_double_tap_of_menu_does_not_leave_the_guide() {
    let (_d, mut a) = with_guide(500);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    a.apply(Action::Polaroids);
    assert!(a.guide().is_some());
}

#[test]
fn x_toggles_wrap_and_it_comes_back_next_time() {
    let (d, mut a) = with_guide(50);
    to_row(&mut a, QuickRow::Guide);
    press(&mut a, Btn::A);
    press(&mut a, Btn::X);
    assert!(a.guide().unwrap().wrap());
    press(&mut a, Btn::Y);
    let path = d.path().join("Guides/GBA/Emerald.txt");
    assert!(slot_store::read_guide_spot(d.path(), &path).unwrap().wrap);
}

#[test]
fn a_and_b_zoom_and_b_does_not_leave() {
    let (_d, mut a) = with_guide(50);
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    let zoom = a.guide().unwrap().spot().zoom;
    press(&mut a, Btn::B);
    assert_eq!(a.guide().unwrap().spot().zoom, zoom - 1);
    press(&mut a, Btn::A);
    assert_eq!(a.guide().unwrap().spot().zoom, zoom);
}

/// Too long, or not a file: its row stays and says so.
#[test]
fn a_description_that_cannot_be_read_says_so() {
    for folder in [false, true] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let path = d.path().join("Descriptions/GBA/Emerald.txt");
        std::fs::create_dir_all(if folder { &path } else { path.parent().unwrap() }).unwrap();
        if !folder {
            std::fs::write(&path, vec![b'a'; slot_store::ABOUT_MAX + 1]).unwrap();
        }
        let mut a = app_playing_in(d.path(), "Emerald");
        to_row(&mut a, QuickRow::GameDescription);
        press(&mut a, Btn::A);
        assert!(a.guide().is_none());
        assert_eq!(a.toast().map(|t| t.text()).as_deref(), Some("Description not opened"));
        assert_eq!(a.in_game_menu(), Some(QuickRow::GameDescription));
    }
}

#[test]
fn the_shoulders_jump_chapters_and_the_mark_outlives_the_guide() {
    let (d, _) = with_guide(1);
    let chapter = |n: usize| format!("\nPLACE {n}\n-------\n{}", "text\n".repeat(97));
    let text: String = (0..4).map(chapter).collect();
    let path = d.path().join("Guides/GBA/Emerald.txt");
    std::fs::write(&path, text).unwrap();
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::Start);
    assert!(a.refusal_active(a.now()), "no page is marked yet");
    press(&mut a, Btn::R2);
    press(&mut a, Btn::R2);
    assert_eq!(top(&a), 101);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Select);
    press(&mut a, Btn::L2);
    assert_eq!(top(&a), 101);
    press(&mut a, Btn::L2);
    assert_eq!(top(&a), 1);
    press(&mut a, Btn::Y);
    assert_eq!(read_guide_spot(d.path(), &path).unwrap().mark, Some(102));
    a.apply(Action::Guide);
    common::guide_comes(&mut a);
    press(&mut a, Btn::Start);
    assert_eq!(top(&a), 102);
}
