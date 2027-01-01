//! The sheet of the buttons over the menu of the game or of the shelf: how it opens and closes, and that its rows say
//! all that [`slot::buttons_here`] says, once.

mod common;
#[path = "common/wav.rs"]
mod made;

use std::path::Path;

use common::{app_booting_at, app_playing_in, reach, tmp_root_with_carts, StubSnapshot, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::buttons_here::{buttons_here, way_out, Does, Here, How, InGame, Line, OnShelf};
use slot::buttons_sheet::{rows, Row};
use slot::in_game_rows::Can;
use slot::input::Table;
use slot_input::{Action, Btn, Gestures, Mod, RawEvent};
use slot_store::{
    write_shortcuts, write_slot_state, Binding, CarouselAction, CarouselKeys, Controls, Device,
    KidMode, Platform, Recent, Shortcut, ShortcutKeys, SlotState,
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
    std::fs::write(&rom, vec![0u8; 0x200]).unwrap();
    common::ready_dreamcast(root, &rom);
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
        link_menu: true,
        shoulders: vec![Btn::L1, Btn::R1],
        ds: [None; 2],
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

// The shelf's.

fn shelf_in(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    wait(&mut a, 2_000);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a
}

/// A shelf with one game of `platform` in front.
fn shelf_of(platform: Platform) -> (TempDir, App) {
    let d = tmp_root_with_carts(&[]);
    let ext = if platform == Platform::Ps1 { "iso" } else { platform.extensions()[0] };
    let rom = d.path().join(format!("Games/{}/Jeu.{ext}", platform.dir_name()));
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    let file = if platform == Platform::Port { b"blobbyvolley2\n".to_vec() } else { vec![0u8; 0x200] };
    std::fs::write(rom, file).unwrap();
    std::fs::create_dir_all(d.path().join("BIOS")).unwrap();
    std::fs::write(d.path().join("BIOS/neogeo.zip"), b"zip").unwrap();
    let a = shelf_in(d.path(), SlotState::default());
    assert_eq!(a.selected_cart().map(|c| c.platform), Some(platform), "setup");
    (d, a)
}

fn open(a: &mut App) {
    press(a, Btn::Menu);
    press(a, Btn::Start);
    assert_eq!(a.button_sheet(), Some(0));
}

fn words(a: &App) -> Vec<&'static str> {
    a.button_rows().iter().map(|r| r.does).collect()
}

#[test]
fn on_the_shelf_start_opens_it_from_the_menu_and_three_buttons_give_the_menu_back() {
    for close in [Btn::Start, Btn::B, Btn::Menu] {
        let d = tmp_root_with_carts(&["Birch", "Emerald"]);
        let mut a = shelf_in(d.path(), SlotState::default());
        press(&mut a, Btn::Menu);
        press(&mut a, Btn::Down);
        let row = a.quick_menu();
        assert_eq!(row, Some(QuickRow::General), "setup");
        press(&mut a, Btn::Start);
        assert_eq!(a.button_sheet(), Some(0));
        assert!(a.button_rows().len() > 9, "setup: one page only");
        // It stands still, and nothing under it moves.
        for btn in [Btn::A, Btn::Down, Btn::X, Btn::Y, Btn::Left] {
            press(&mut a, btn);
            assert_eq!((a.button_sheet(), a.quick_menu()), (Some(0), row), "{btn:?}");
        }
        press(&mut a, Btn::Right);
        assert_eq!((a.button_sheet(), a.quick_menu()), (Some(1), row));
        press(&mut a, close);
        assert_eq!((a.button_sheet(), a.quick_menu()), (None, row), "{close:?}");
        press(&mut a, Btn::B);
        assert!(matches!(a.phase(), Phase::Shelf), "{close:?}");
    }
}

/// Its legend is on the first page: START does nothing on the others, nor in the search.
#[test]
fn on_the_shelf_it_opens_from_the_first_page_alone() {
    let (_d, mut a) = shelf_of(Platform::Gba);
    press(&mut a, Btn::Menu);
    reach(&mut a, QuickRow::System, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    let row = a.quick_menu();
    assert!(row.is_some_and(|r| r.page() == QuickRow::SYSTEM), "setup: {row:?}");
    press(&mut a, Btn::Start);
    assert_eq!((a.button_sheet(), a.quick_menu()), (None, row));
}

/// Each console's shelf, Recents and an empty one: every line is on one row, and the way out of
/// the game comes last.
#[test]
fn the_rows_of_the_shelf_say_every_line_once() {
    let check = |what: &str, a: &mut App| {
        open(a);
        let out = a.selected_cart().and_then(|c| way_out(c.platform));
        // With no PPSSPP on the card, a PSP game is played by slot.
        let out = out.filter(|_| a.selected_cart().unwrap().platform == Platform::Port);
        let want: Vec<Line> = a.buttons_here().into_iter().chain(out).collect();
        assert_eq!(said(&a.button_rows()), want, "{what}");
        let mut all = words(a);
        let rows = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), rows, "{what}: two rows say the same");
    };
    for platform in Platform::ALL {
        let (_d, mut a) = shelf_of(platform);
        check(&format!("{platform:?}"), &mut a);
        assert!(words(&a).contains(&"Play"), "{platform:?}");
    }
    let d = tmp_root_with_carts(&[]);
    check("empty", &mut shelf_in(d.path(), SlotState::default()));
    let d = tmp_root_with_carts(&["Birch", "Emerald"]);
    let recents = vec![Recent { platform: Platform::Gba, stem: "Birch".into() }];
    let mut a = shelf_in(d.path(), SlotState { show_recents: true, recents, ..Default::default() });
    for _ in 0..6 {
        if a.buttons_here().iter().any(|l| l.does == Does::Action(Action::ForgetRecent)) {
            break;
        }
        press(&mut a, Btn::L1);
    }
    check("Recents", &mut a);
    assert!(words(&a).contains(&"Remove Recent"), "{:?}", words(&a));
    let d = tmp_root_with_carts(&["Birch", "Emerald"]);
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Mix.txt"), "gba/Birch\ngba/Emerald\n").unwrap();
    let mut a = shelf_in(d.path(), SlotState {
        shelf_mode: slot_store::ShelfMode::Collections,
        shelf: Some("collection/Mix".into()),
        shelf_cart: Some(Recent { platform: Platform::Gba, stem: "Birch".into() }),
        ..Default::default()
    });
    assert_eq!(a.shelf_key(), "collection/Mix");
    check("a collection of the player's", &mut a);
    assert!(words(&a).contains(&"Move Game"), "{:?}", words(&a));
    // Its list has START for itself.
    let mut a = shelf_in(d.path(), SlotState { shelf: Some("collection/Mix".into()), ..Default::default() });
    a.apply(Action::FavoriteHold);
    press(&mut a, Btn::Start);
    assert_eq!(a.button_sheet(), None);
    let (rows, _) = a.tick_list_view().expect("the page of the collection");
    assert_eq!(rows[0].label, "Rename");
}

/// The shelf of the music, a track of one tape in the player, then after `keys`.
fn music(keys: &[Btn]) -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Birch"]);
    let tape = d.path().join("Music/Album");
    std::fs::create_dir_all(&tape).unwrap();
    for file in ["01 One.wav", "02 Two.wav"] {
        std::fs::write(tape.join(file), made::wav(1, 8, 1, 4_000, 4_000 * 60)).unwrap();
    }
    let mut a = shelf_in(d.path(), SlotState::default());
    for _ in 0..10 {
        if a.shelf_key() != "music" {
            press(&mut a, Btn::R1);
        }
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while a.music().albums().is_empty() {
        assert!(std::time::Instant::now() < end, "the tape is never read");
        a.update(0.001);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for key in keys {
        press(&mut a, *key);
    }
    (d, a)
}

/// The player's own buttons have their words too, in each of its screens.
#[test]
fn the_rows_of_the_music_say_every_line_once() {
    let player = ["Play/Pause", "Track", "10 Seconds", "Volume", "Shuffle", "Repeat", "Turn Off"];
    let there: [(&[Btn], &[&str]); 4] = [
        (&[], &["Open"]),
        (&[Btn::A, Btn::A, Btn::B, Btn::B], &["Open", "Player"]),
        (&[Btn::A, Btn::A, Btn::B], &["Play/Pause", "Track", "Player"]),
        (&[Btn::A, Btn::A], &player),
    ];
    for (keys, want) in there {
        let (_d, mut a) = music(keys);
        open(&mut a);
        assert_eq!(said(&a.button_rows()), a.buttons_here(), "{keys:?}");
        assert_eq!(words(&a)[..want.len()], *want, "{keys:?}");
    }
}

fn full_shelf(keys: &CarouselKeys, list: bool) -> (Vec<Line>, Vec<Row>) {
    let table = Table::new(&Controls::default(), &ShortcutKeys::default(), keys);
    let shelf = Here::Shelf(OnShelf {
        game: Some(Platform::Gba),
        several: true,
        view: if list { slot_store::ShelfView::List } else { slot_store::ShelfView::Carts },
        other_shelf: true,
        other_collection: true,
        recents: false,
        collection: false,
        resume_insert: true,
        draws: true,
        moves: false,
        wall: false,
        under_wall: false,
        music: None,
    });
    let lines = buttons_here(&table.entries(), &shelf, None);
    let rows = rows(&lines, false);
    (lines, rows)
}

#[test]
fn the_shelves_the_collections_and_the_letters_are_one_row_each_while_they_go_together() {
    for (list, letters) in [(false, [Btn::Up, Btn::Down]), (true, [Btn::Left, Btn::Right])] {
        let (lines, rows) = full_shelf(&CarouselKeys::default(), list);
        assert_eq!(said(&rows), lines);
        for word in ["Shelf", "Collection", "Letter"] {
            assert_eq!(rows.iter().filter(|r| r.does == word && r.lines.len() == 2).count(), 1, "{word}");
        }
        let row = rows.iter().find(|r| r.does == "Letter").unwrap();
        assert_eq!([0, 1].map(|i| row.lines[i].press.chord.button), letters, "list: {list}");
    }
    let mut keys = CarouselKeys::default();
    keys.set(CarouselAction::NextShelf, Binding::pair(Device::Y, Device::X));
    keys.set(CarouselAction::NextCollection, Binding::pair(Device::Y, Device::A));
    let (lines, rows) = full_shelf(&keys, false);
    assert_eq!(said(&rows), lines);
    for word in ["Previous Shelf", "Next Shelf", "Previous Collection", "Next Collection"] {
        assert_eq!(rows.iter().filter(|r| r.does == word).count(), 1, "{word}");
    }
}

/// A game that runs without slot: the sheet says how to come back, the last thing on it.
#[test]
fn the_way_out_of_a_psp_or_pc_game_is_the_last_row() {
    let (_d, mut a) = shelf_of(Platform::Port);
    open(&mut a);
    assert_eq!(words(&a).last(), Some(&"In Game: Eject"));

    let (d, mut a) = shelf_of(Platform::Psp);
    open(&mut a);
    assert!(words(&a).iter().all(|w| !w.starts_with("In Game")), "slot plays it: {:?}", words(&a));
    press(&mut a, Btn::Start);
    for file in ["System/PPSSPP/PPSSPPSDL", "System/external/psp.sh"] {
        let file = d.path().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"x").unwrap();
    }
    press(&mut a, Btn::Start);
    assert_eq!(words(&a).last(), Some(&"In Game: Menu"));
    press(&mut a, Btn::Start);
    std::fs::write(d.path().join("System/PPSSPP/broken"), b"").unwrap();
    press(&mut a, Btn::Start);
    assert!(words(&a).iter().all(|w| !w.starts_with("In Game")), "PPSSPP can't play it");

    // Any other game has its own sheet once it runs.
    let (_d, mut a) = shelf_of(Platform::Gba);
    open(&mut a);
    assert!(words(&a).iter().all(|w| !w.starts_with("In Game")), "{:?}", words(&a));
}

/// Read for the PC game in front, it stays off the sheet of the game played next.
#[test]
fn the_way_out_of_a_pc_game_is_not_on_the_sheet_of_the_next_game() {
    let d = tmp_root_with_carts(&["Birch"]);
    let port = d.path().join(format!("Games/{}/Jeu.sh", Platform::Port.dir_name()));
    let port = port.with_extension(Platform::Port.extensions()[0]);
    std::fs::create_dir_all(port.parent().unwrap()).unwrap();
    std::fs::write(port, b"blobbyvolley2\n").unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    let to = |a: &mut App, platform| {
        for _ in 0..4 {
            if a.selected_cart().is_some_and(|c| c.platform == platform) {
                return;
            }
            a.apply(Action::NextShelf);
            wait(a, 2_000);
        }
        panic!("no shelf of {platform:?}");
    };
    to(&mut a, Platform::Port);
    open(&mut a);
    assert_eq!(words(&a).last(), Some(&"In Game: Eject"), "setup");
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    to(&mut a, Platform::Gba);
    a.set_snapshot(StubSnapshot::boxed());
    press(&mut a, Btn::A);
    wait(&mut a, 3_000);
    a.on_core_ready();
    wait(&mut a, 3_000);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "setup: {:?}", a.phase());
    open(&mut a);
    assert!(words(&a).iter().all(|w| !w.starts_with("In Game")), "{:?}", words(&a));
}

/// Those buttons are not slot's: they are what the scripts of the card hand over.
#[test]
fn the_scripts_still_leave_a_game_by_the_buttons_the_sheet_says() {
    let external = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../card/System/external");
    let read = |name| std::fs::read_to_string(external.join(name)).unwrap();
    let port = read("port.sh");
    // gptokeyb ends the game on SELECT + START, unless HOTKEY names another button.
    assert!(port.contains("./gptokeyb -1 \"$game\"") && !port.contains("HOTKEY"));
    assert!(port.contains("back:b6") && port.contains("start:b7"));
    let said = |platform| {
        let press = way_out(platform).unwrap().press;
        (press.chord.modifier, press.chord.button, press.how)
    };
    assert_eq!(said(Platform::Port), (Some(Mod::Select), Btn::Start, How::Tap));
    assert_eq!(said(Platform::Psp), (None, Btn::Menu, How::Tap));
    let psp = read("psp.sh");
    assert!(psp.contains("guide:b8") && psp.contains("PauseMenuExitsEmulator = True"));
}

/// Locked, MENU does nothing on the shelf: there is no menu to open it from.
#[test]
fn a_child_has_no_sheet_on_the_shelf() {
    for mode in [KidMode::Shelves, KidMode::OneShelf] {
        let d = tmp_root_with_carts(&["Emerald"]);
        let mut a = shelf_in(d.path(), SlotState { kid_mode: mode, ..Default::default() });
        press(&mut a, Btn::Menu);
        press(&mut a, Btn::Start);
        assert_eq!((a.quick_menu(), a.button_sheet()), (None, None), "{mode:?}");
    }
}

/// Nothing set and no game: there is nothing to say, and START opens nothing.
#[test]
fn a_shelf_whose_buttons_do_nothing_has_no_sheet() {
    let d = tmp_root_with_carts(&[]);
    let none = Shortcut::ALL.into_iter().fold(ShortcutKeys::default(), |mut keys, s| {
        keys.set(s, None);
        keys
    });
    write_shortcuts(d.path(), &none).unwrap();
    let mut a = shelf_in(d.path(), SlotState::default());
    assert!(a.buttons_here().is_empty(), "setup: {:?}", a.buttons_here());
    press(&mut a, Btn::Menu);
    press(&mut a, Btn::Start);
    assert_eq!(a.button_sheet(), None);
}
