//! The sheet of the buttons over the game's menu: how it opens and closes, and that its rows say
//! all that [`slot::buttons_here`] says, once.

mod common;

use std::path::Path;

use common::{app_playing_in, reach, tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot::buttons_here::{buttons_here, Here, InGame, Line};
use slot::buttons_sheet::{rows, Row};
use slot::in_game_rows::Can;
use slot::input::Table;
use slot_input::{Action, Btn, Gestures, Mod, RawEvent};
use slot_store::{
    write_shortcuts, write_slot_state, Binding, CarouselKeys, Controls, Device, KidMode, Platform,
    Shortcut, ShortcutKeys, SlotState,
};
use slot_ui::QuickRow;
use tempfile::TempDir;

/// A press of the console's own button, through the gestures.
fn press(a: &mut App, btn: Btn) {
    let mut g = Gestures::new();
    g.set_entries(a.button_entries());
    for ev in [RawEvent::Down(btn), RawEvent::Up(btn)] {
        g.set_context(a.input_context());
        for action in g.feed(ev, a.now()) {
            a.apply(action);
        }
        // Longer than two presses of MENU stand apart.
        wait(a, if ev == RawEvent::Up(btn) { 600 } else { 50 });
    }
}

fn wait(a: &mut App, ms: u64) {
    for _ in 0..ms / 10 {
        a.tick_ms(a.now() + 10);
        a.update(0.01);
    }
}

fn game(root: &Path, platform: Platform) -> App {
    let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
    let rom = root.join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(rom, vec![0u8; 0x200]).unwrap();
    std::fs::create_dir_all(root.join("BIOS")).unwrap();
    std::fs::write(root.join("BIOS/neogeo.zip"), b"zip").unwrap();
    let mut a = app_playing_in(root, "Jeu");
    a.set_platform(platform);
    a.set_palette_live(platform == Platform::Gb);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{platform:?} does not play");
    a
}

fn playing(platform: Platform) -> (TempDir, App) {
    let d = tmp_root_with_carts(&[]);
    let a = game(d.path(), platform);
    (d, a)
}

#[test]
fn start_opens_it_from_the_menu_and_three_buttons_give_the_menu_back() {
    for close in [Btn::Start, Btn::B, Btn::Menu] {
        let (_d, mut a) = playing(Platform::Gba);
        press(&mut a, Btn::Start);
        assert_eq!(a.button_sheet(), None, "with no menu, START is the game's");
        press(&mut a, Btn::Menu);
        press(&mut a, Btn::Down);
        press(&mut a, Btn::Start);
        assert_eq!(a.button_sheet(), Some(0));
        press(&mut a, close);
        assert_eq!(a.button_sheet(), None, "{close:?}");
        assert_eq!(a.in_game_menu(), Some(QuickRow::Save), "{close:?}: another row");
        // The menu is its own again.
        press(&mut a, Btn::B);
        assert_eq!(a.in_game_menu(), None, "{close:?}");
    }
}

#[test]
fn it_opens_from_the_first_page_alone() {
    let (_d, mut a) = playing(Platform::Gba);
    press(&mut a, Btn::Menu);
    reach(&mut a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    let row = a.in_game_menu();
    assert_ne!(row, Some(QuickRow::More), "setup");
    press(&mut a, Btn::Start);
    assert_eq!((a.button_sheet(), a.in_game_menu()), (None, row));
}

#[test]
fn left_and_right_turn_its_pages_and_nothing_else_moves() {
    let (_d, mut a) = playing(Platform::Gb);
    press(&mut a, Btn::Menu);
    press(&mut a, Btn::Start);
    for (btn, page) in [
        (Btn::Left, 0),
        (Btn::Right, 1),
        (Btn::Right, 1),
        (Btn::A, 1),
        (Btn::Down, 1),
        (Btn::X, 1),
        (Btn::Left, 0),
    ] {
        press(&mut a, btn);
        assert_eq!(a.button_sheet(), Some(page), "{btn:?}");
        assert_eq!(a.in_game_menu(), Some(QuickRow::Resume), "{btn:?} moved the menu");
        assert!(matches!(a.phase(), Phase::Playing { .. }), "{btn:?}");
    }
}

#[test]
fn it_goes_with_the_game() {
    let (_d, mut a) = playing(Platform::Gba);
    press(&mut a, Btn::Menu);
    press(&mut a, Btn::Start);
    a.apply(Action::Eject);
    wait(&mut a, 100);
    assert_eq!(a.button_sheet(), None);
}

/// Locked, MENU takes the game out: there is no menu to open it from, nor its legend.
#[test]
fn a_child_has_no_menu_to_open_it_from() {
    for mode in [KidMode::Shelves, KidMode::OneShelf] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let state = SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            kid_mode: mode,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &state).unwrap();
        let mut a = App::boot(d.path());
        a.set_snapshot(StubSnapshot::boxed());
        a.on_core_ready();
        for _ in 0..120 {
            a.update(1.0 / 60.0);
        }
        press(&mut a, Btn::Start);
        assert_eq!(a.button_sheet(), None, "{mode:?}");
        press(&mut a, Btn::Menu);
        assert_eq!((a.in_game_menu(), a.button_sheet()), (None, None), "{mode:?}");
        assert!(!matches!(a.phase(), Phase::Playing { .. }), "{mode:?}");
    }
}

/// Linked, the menu opens the sheet too, with nothing on it that slot would refuse.
#[test]
fn a_linked_game_has_a_sheet_without_what_is_refused() {
    let (_d, mut a) = playing(Platform::Gba);
    a.apply(Action::SaveState);
    wait(&mut a, 500);
    let words = |a: &App| a.button_rows().iter().map(|r| r.does).collect::<Vec<_>>();
    let refused = ["Load", "States", "Rewind", "Fast Forward", "Fast Forward Lock"];
    assert!(refused.iter().all(|w| words(&a).contains(w)), "setup: {:?}", words(&a));
    a.begin_link(0);
    press(&mut a, Btn::Menu);
    press(&mut a, Btn::Start);
    assert_eq!(a.button_sheet(), Some(0));
    let linked = words(&a);
    assert!(refused.iter().all(|w| !linked.contains(w)), "{linked:?}");
    assert!(linked.contains(&"Save") && linked.contains(&"Link"), "{linked:?}");
}

fn said(rows: &[Row]) -> Vec<Line> {
    rows.iter().flat_map(|r| r.lines.clone()).collect()
}

/// Each line of each console is on one row, in its place, and each row says something of its own.
#[test]
fn its_rows_say_every_line_once() {
    for platform in Platform::ALL.into_iter().filter(|p| *p != Platform::Port) {
        let (_d, mut a) = playing(platform);
        a.apply(Action::SaveState);
        wait(&mut a, 500);
        press(&mut a, Btn::Menu);
        press(&mut a, Btn::Start);
        let rows = a.button_rows();
        assert_eq!(said(&rows), a.buttons_here(), "{platform:?}");
        let mut words: Vec<_> = rows.iter().map(|r| r.does).collect();
        assert!(words.iter().all(|w| !w.is_empty()), "{platform:?}");
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), rows.len(), "{platform:?}: two rows say the same");
    }
}

fn everything(keys: ShortcutKeys, platform: Platform) -> (Vec<Line>, Vec<Row>) {
    let table = Table::new(&Controls::default(), &keys, &CarouselKeys::default());
    let game = Here::Game(InGame {
        platform,
        can: Can { save: true, load: true, states: true, guide: true, cheats: true, linked: false },
        rewind: true,
        fast_forward: true,
        palette: true,
        colour: true,
        sunlight: true,
        link_menu: true,
        shoulders: vec![Btn::L1, Btn::R1],
    });
    let lines = buttons_here(&table.entries(), &game, None);
    let rows = rows(&lines, platform.is_console());
    (lines, rows)
}

/// Every shortcut set to a button of its own: none is without words.
#[test]
fn no_shortcut_is_without_words() {
    let free = [
        Device::A, Device::B, Device::X, Device::Y, Device::Up, Device::Down, Device::Left,
        Device::Right, Device::R1, Device::R2,
    ];
    let mut chords = [Device::L1, Device::L2]
        .into_iter()
        .flat_map(|first| free.map(|second| Binding::pair(first, second)));
    let mut keys = ShortcutKeys::default();
    for s in Shortcut::ALL {
        keys.set(s, chords.next().unwrap());
    }
    for platform in [Platform::Gba, Platform::Snes] {
        let (lines, rows) = everything(keys, platform);
        assert!(lines.len() >= Shortcut::ALL.len(), "setup: {lines:?}");
        assert_eq!(said(&rows), lines, "{platform:?}");
    }
}

#[test]
fn a_pair_is_one_row_while_its_buttons_go_together() {
    let bright = |rows: &[Row]| -> Vec<(&str, usize)> {
        let on = |r: &&Row| r.does.starts_with("Brightness");
        rows.iter().filter(on).map(|r| (r.does, r.lines.len())).collect()
    };
    let (_, rows) = everything(ShortcutKeys::default(), Platform::Gba);
    assert_eq!(bright(&rows), [("Brightness", 2)]);
    let mut keys = ShortcutKeys::default();
    keys.set(Shortcut::BrightnessUp, Binding::pair(Device::L1, Device::X));
    let (_, rows) = everything(keys, Platform::Gba);
    assert_eq!(bright(&rows), [("Brightness Down", 1), ("Brightness Up", 1)]);
    keys.set(Shortcut::BrightnessUp, None);
    let (_, rows) = everything(keys, Platform::Gba);
    assert_eq!(bright(&rows), [("Brightness Down", 1)]);
}

/// The sheet follows the shortcuts of the card.
#[test]
fn a_button_changed_or_cleared_is_so_on_the_sheet() {
    let d = tmp_root_with_carts(&[]);
    let mut keys = ShortcutKeys::default();
    keys.set(Shortcut::Screenshot, Binding::pair(Device::L1, Device::X));
    keys.set(Shortcut::ColorCorrection, None);
    write_shortcuts(d.path(), &keys).unwrap();
    let mut a = game(d.path(), Platform::Gba);
    press(&mut a, Btn::Menu);
    press(&mut a, Btn::Start);
    let rows = a.button_rows();
    let shot = rows.iter().find(|r| r.does == "Screenshot").expect("no Screenshot");
    let chord = shot.lines[0].press.chord;
    let both = [Some(chord.button), chord.modifier.and_then(|m| match m {
        Mod::Button(b) => Some(b),
        _ => None,
    })];
    assert!(both.contains(&Some(Btn::L1)) && both.contains(&Some(Btn::X)), "{chord:?}");
    assert!(rows.iter().all(|r| r.does != "Color Correction"));
}
