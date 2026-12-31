//! A DS game on a console with one panel: its two screens, the button that switches them, and the
//! stylus on the left stick.
#![cfg(feature = "nds")]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{reach, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::buttons_here::{Does, How, Press};
use slot::ds_screens::Shown;
use slot::session::Session;
use slot_input::{Action, Btn, Chord, RawEvent};
use slot_retro::ButtonMask;
use slot_store::{KidMode, Platform, SlotState};
use slot_ui::{QuickRow, QuickValue, Toast};

const FILE: &str = "Config/game_controls.json";
const RIGHT: [i16; 2] = [i16::MAX, 0];

fn card(state: SlotState) -> tempfile::TempDir {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/NDS")).unwrap();
    for game in ["Kart", "Zoo"] {
        std::fs::write(d.path().join(format!("Games/NDS/{game}.nds")), vec![0u8; 0x200]).unwrap();
    }
    let state = SlotState {
        cart: Some("Kart".into()),
        cart_platform: Some(Platform::Nds),
        clock_set: true,
        left_stick_dpad: true,
        ..state
    };
    slot_store::write_slot_state(d.path(), &state).unwrap();
    d
}

struct Play {
    s: Session,
    now: u64,
}

/// The game in the slot of `root`, on the stand-in core, which has the two screens of a DS.
fn playing(root: &Path, stick: bool) -> Play {
    std::env::remove_var("SLOT_CORE");
    let mut s = Session::boot(root.to_path_buf());
    s.app_mut().set_panel((720, 480));
    s.app_mut().set_left_stick(stick);
    let mut p = Play { s, now: 0 };
    let deadline = Instant::now() + Duration::from_secs(20);
    while !matches!(p.s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "{:?}", p.s.app().phase());
        // Hardcore resumes nothing: the game is put in by hand.
        match p.s.app().phase() {
            Phase::Shelf => p.tap(Btn::A),
            _ => p.step(&[]),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(p.s.app().playing_platform(), Platform::Nds);
    p
}

impl Play {
    fn step(&mut self, events: &[RawEvent]) {
        self.now += 16;
        self.s.feed(events.iter().copied(), self.now);
        self.s.update(1.0 / 60.0);
    }

    fn down(&mut self, b: Btn) {
        self.step(&[RawEvent::Down(b)]);
    }

    fn up(&mut self, b: Btn) {
        self.step(&[RawEvent::Up(b)]);
    }

    fn tap(&mut self, b: Btn) {
        self.down(b);
        self.up(b);
    }

    /// A tap of MENU, and the time it takes to know that it is not two.
    fn menu(&mut self) {
        self.tap(Btn::Menu);
        for _ in 0..40 {
            self.step(&[]);
        }
    }

    fn mask(&self) -> u16 {
        self.s.emu().expect("the core").input().0
    }

    fn app(&mut self) -> &mut App {
        self.s.app_mut()
    }
}

fn press(a: &mut App, b: Btn) {
    a.apply(Action::GbaDown(b));
    a.apply(Action::GbaUp(b));
}

fn controls(a: &mut App, row: QuickRow) {
    if a.in_game_menu().is_none() {
        a.apply(Action::QuickMenu);
    }
    if !a.in_game_menu().is_some_and(QuickRow::local_controls) {
        reach(a, QuickRow::More, App::in_game_menu, |a| press(a, Btn::Down));
        press(a, Btn::A);
        reach(a, QuickRow::GameControls, App::in_game_menu, |a| press(a, Btn::Down));
        press(a, Btn::A);
    }
    reach(a, row, App::in_game_menu, |a| press(a, Btn::Down));
}

#[test]
fn l2_switches_and_r2_touches_and_neither_reaches_the_game() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let first = p.app().ds_view();
    assert!(first.both && first.top);
    p.down(Btn::L2);
    assert_eq!(p.mask(), 0);
    assert!(!p.app().ds_view().top);
    for _ in 0..30 {
        p.step(&[]);
    }
    assert!(!p.app().ds_view().top, "held, L2 went on switching");
    p.up(Btn::L2);
    // Down and up between two frames.
    p.step(&[RawEvent::Down(Btn::L2), RawEvent::Up(Btn::L2)]);
    assert!(p.app().ds_view().top, "a short press was lost");
    p.down(Btn::R2);
    assert_eq!(p.mask(), 0);
    assert_eq!(p.app().steer_stylus([0, 0]), Some((128, 96)));
    p.down(Btn::A);
    assert_eq!(p.mask(), ButtonMask::A, "the game's own buttons stay its own");
    let dragged = p.app().steer_stylus(RIGHT).unwrap();
    assert!(dragged.0 > 128 && dragged.1 == 96);
    p.up(Btn::R2);
    assert_eq!(p.app().steer_stylus([0, 0]), None);
}

#[test]
fn a_button_of_the_game_given_to_the_screens_leaves_the_game() {
    let d = card(SlotState::default());
    std::fs::write(d.path().join(FILE), r#"{"NDS":{"":{"ds_switch":"l1","ds_touch":"menu+a"}}}"#).unwrap();
    let mut p = playing(d.path(), true);
    p.down(Btn::L1);
    assert_eq!(p.mask(), 0);
    assert!(!p.app().ds_view().top);
    p.up(Btn::L1);
    p.tap(Btn::L2);
    assert!(!p.app().ds_view().top, "L2 still switches");
}

#[test]
fn the_menu_and_the_top_screen_alone_let_the_stylus_go() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    assert!(!p.app().left_stick_dpad(), "the stick is the stylus while the game answers");
    p.down(Btn::R2);
    assert!(p.app().steer_stylus([0, 0]).is_some());
    p.menu();
    assert!(p.app().in_game_menu().is_some());
    assert_eq!(p.app().steer_stylus(RIGHT), None);
    assert!(p.app().left_stick_dpad(), "the stick is the cross again in the menu");
    controls(p.app(), QuickRow::LocalLayout);
    assert_eq!(p.app().quick_value(QuickRow::LocalLayout), Some(QuickValue::BothScreens));
    press(p.app(), Btn::Right);
    assert_eq!(p.app().quick_value(QuickRow::LocalLayout), Some(QuickValue::TopScreen));
    while p.app().in_game_menu().is_some() {
        press(p.app(), Btn::B);
    }
    p.up(Btn::R2);
    p.down(Btn::R2);
    assert_eq!(p.app().ds_view(), Shown::Top.view(false));
    assert_eq!(p.app().steer_stylus(RIGHT), None, "the top screen is not touched");
    p.tap(Btn::L2);
    assert!(p.app().steer_stylus([0, 0]).is_some(), "the bottom screen shows, and is touched");
}

#[test]
fn switching_is_for_this_time_and_the_row_brings_back_what_it_says() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    p.tap(Btn::L2);
    assert!(!p.app().ds_view().top);
    assert!(!d.path().join(FILE).exists(), "L2 wrote a setting");
    controls(p.app(), QuickRow::LocalLayout);
    for (shown, value, word) in [
        (Shown::Top, QuickValue::TopScreen, "top"),
        (Shown::Bottom, QuickValue::BottomScreen, "bottom"),
        (Shown::Both, QuickValue::BothScreens, "both"),
    ] {
        press(p.app(), Btn::Right);
        assert_eq!(p.app().quick_value(QuickRow::LocalLayout), Some(value));
        assert_eq!(p.app().ds_view(), shown.view(false));
        let kept = std::fs::read_to_string(d.path().join(FILE)).unwrap();
        assert!(kept.contains(&format!("\"ds_screens\": \"{word}\"")), "{kept}");
    }
    press(p.app(), Btn::Left);
    drop(p);
    let mut again = playing(d.path(), true);
    assert_eq!(again.app().ds_view(), Shown::Bottom.view(false));
}

#[test]
fn a_screen_shown_alone_fills_the_panel_when_asked() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let a = p.app();
    let fitted = a.game_layout().rect;
    assert!(a.in_game_hidden().contains(&QuickRow::LocalScale), "nothing to fill with both");
    controls(a, QuickRow::LocalLayout);
    press(a, Btn::Right);
    assert!(!a.in_game_hidden().contains(&QuickRow::LocalScale));
    assert_eq!(a.quick_value(QuickRow::LocalScale), Some(QuickValue::Fit));
    assert_eq!(a.game_layout().rect, fitted);
    press(a, Btn::Down);
    press(a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LocalScale), Some(QuickValue::FullScreen));
    let whole = a.game_layout().rect;
    assert_eq!(whole, slot_gfx::GameLayout::BAND.rect);
    assert_ne!(whole, fitted);
    let kept = std::fs::read_to_string(d.path().join(FILE)).unwrap();
    assert!(kept.contains("\"ds_fill\": \"on\""), "{kept}");
    drop(p);
    let mut again = playing(d.path(), true);
    assert_eq!(again.app().game_layout().rect, whole);
    controls(again.app(), QuickRow::LocalLayout);
    press(again.app(), Btn::Left);
    assert_eq!(again.app().game_layout().rect, fitted, "both screens keep their shape");
    press(again.app(), Btn::Right);
    press(again.app(), Btn::Down);
    press(again.app(), Btn::A);
    assert_eq!(again.app().game_layout().rect, fitted);
}

#[test]
fn an_older_file_is_read_and_an_unknown_word_leaves_the_defaults() {
    let d = card(SlotState::default());
    std::fs::write(d.path().join(FILE), r#"{"NDS":{"Kart":{"a":"b","rumble":"off"}}}"#).unwrap();
    let mut p = playing(d.path(), true);
    assert_eq!(p.app().ds_view(), Shown::Both.view(false));
    assert!(!p.app().rumble_enabled());
    p.down(Btn::B);
    assert_ne!(p.mask() & ButtonMask::A, 0);
    drop(p);
    std::fs::write(d.path().join(FILE), r#"{"NDS":{"":{"ds_screens":"side"}}}"#).unwrap();
    let mut p = playing(d.path(), true);
    assert_eq!(p.app().ds_view(), Shown::Both.view(false));
}

#[test]
fn menu_alone_cancels_the_ds_screen_and_stylus_captures() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let a = p.app();
    let bindings = a.binding_texts();
    for row in [QuickRow::LocalSwitch, QuickRow::LocalTouch] {
        controls(a, row);
        press(a, Btn::A);
        assert_eq!(a.capture_row(), Some(row));
        a.capture_input(RawEvent::Down(Btn::Menu));
        a.capture_input(RawEvent::Up(Btn::Menu));
        assert!(!a.capturing());
        assert_eq!(a.in_game_menu(), Some(row));
        assert_eq!(a.binding_texts(), bindings);
        assert!(!d.path().join(FILE).exists());
    }
}

#[test]
fn the_two_buttons_are_set_as_the_others_and_say_what_they_clash_with() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let a = p.app();
    controls(a, QuickRow::LocalSwitch);
    press(a, Btn::A);
    assert!(a.capturing());
    a.capture_input(RawEvent::Down(Btn::X));
    assert_eq!(a.toast(), Some(Toast::Duplicate(QuickRow::LocalTurboA)));
    assert_eq!(Toast::Duplicate(QuickRow::LocalTurboA).text(), "Same as X Button");
    assert_eq!(a.clash(QuickRow::LocalTurboA), Some(QuickRow::LocalSwitch));
    assert_eq!(a.clash(QuickRow::LocalTurboB), None);
    press(a, Btn::X);
    assert_eq!(a.clash(QuickRow::LocalTurboA), None);
    assert!(std::fs::read_to_string(d.path().join(FILE)).unwrap().contains("\"ds_switch\": \"none\""));
    press(a, Btn::Y);
    let kept = std::fs::read_to_string(d.path().join(FILE)).unwrap();
    assert!(!kept.contains("ds_switch"), "{kept}");
    assert!(a.binding_texts().contains(&"L2".to_string()));
}

#[test]
fn without_a_stick_there_is_no_stylus_but_there_are_two_screens() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), false);
    let hidden = p.app().in_game_hidden();
    assert!(hidden.contains(&QuickRow::LocalTouch));
    assert!(!hidden.contains(&QuickRow::LocalLayout) && !hidden.contains(&QuickRow::LocalSwitch));
    p.down(Btn::R2);
    assert_eq!(p.app().steer_stylus(RIGHT), None);
    p.up(Btn::R2);
    p.tap(Btn::L2);
    assert!(!p.app().ds_view().top);
}

#[test]
fn the_sheet_names_the_two_buttons_as_they_are_set() {
    let d = card(SlotState::default());
    std::fs::write(d.path().join(FILE), r#"{"NDS":{"":{"ds_touch":"menu+x"}}}"#).unwrap();
    let said = |stick| {
        let mut p = playing(d.path(), stick);
        p.app().buttons_here()
    };
    let lines = said(true);
    let plain = |button| Chord { modifier: None, button };
    let line = |does| lines.iter().find(|l| l.does == does).map(|l| l.press);
    assert_eq!(line(Does::SwitchScreens), Some(Press { chord: plain(Btn::L2), how: How::Tap }));
    let touch = Chord { modifier: Some(slot_input::Mod::Menu), button: Btn::X };
    assert_eq!(line(Does::TouchScreen), Some(Press { chord: touch, how: How::Hold }));
    for none in [Does::Stretch, Does::ActualSize, Does::LockFastForward] {
        assert_eq!(line(none), None);
    }
    let without = said(false);
    assert!(without.iter().any(|l| l.does == Does::SwitchScreens));
    assert!(!without.iter().any(|l| l.does == Does::TouchScreen));
}

#[test]
fn a_game_with_a_code_is_moved_by_the_left_stick_and_touched_by_the_right_one() {
    const TILTED: [i16; 4] = [9000, -8000, i16::MAX, 0];
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let a = p.app();
    // `Session::update` says again what the core said: no step from here on.
    a.set_right_stick(true);
    assert!(!a.stick_moves(), "no code");
    assert!(a.in_game_hidden().contains(&QuickRow::LocalStick));
    assert_eq!(a.share_ds_sticks([0, 0, i16::MAX, 0]), (None, [0; 4]));
    a.set_stick_code(1);
    a.set_right_stick(false);
    assert!(!a.stick_moves(), "one stick stays the stylus");
    a.set_right_stick(true);
    assert_eq!(a.share_ds_sticks(TILTED), (None, [9000, -8000, 0, 0]));
    p.down(Btn::R2);
    p.app().set_stick_code(1);
    let (touch, game) = p.app().share_ds_sticks(TILTED);
    assert!(touch.unwrap().0 > 128);
    assert_eq!((touch.unwrap().1, game), (96, [9000, -8000, 0, 0]));
    // A game that aims with the right stick has it but while the stylus is down.
    p.app().set_stick_code(2);
    let (before, game) = p.app().share_ds_sticks(TILTED);
    assert_eq!(game, [9000, -8000, 0, 0]);
    p.up(Btn::R2);
    p.app().set_stick_code(2);
    assert_eq!(p.app().share_ds_sticks(TILTED), (None, TILTED));
    p.down(Btn::R2);
    p.app().set_stick_code(2);
    let (after, _) = p.app().share_ds_sticks([0; 4]);
    assert!(after.unwrap().0 > before.unwrap().0, "the point is chosen before it touches");
    p.up(Btn::R2);
    p.app().set_stick_code(2);
    let a = p.app();
    controls(a, QuickRow::LocalStick);
    assert_eq!(a.share_ds_sticks(TILTED), (None, [0; 4]), "the menu has the sticks");
    assert_eq!(a.quick_value(QuickRow::LocalStick), Some(QuickValue::On));
    press(a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::LocalStick), Some(QuickValue::Off));
    assert!(!a.stick_moves());
    assert!(std::fs::read_to_string(d.path().join(FILE)).unwrap().contains("\"ds_stick\": \"off\""));
}

#[test]
fn drawing_code_needs_no_stick_and_remembers_the_game_setting() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), false);
    let a = p.app();
    assert!(a.in_game_hidden().contains(&QuickRow::LocalDrawing));
    a.set_drawing_code(true);
    assert!(a.skip_drawing());
    controls(a, QuickRow::LocalDrawing);
    assert_eq!(a.quick_value(QuickRow::LocalDrawing), Some(QuickValue::On));
    press(a, Btn::Right);
    assert!(!a.skip_drawing());
    drop(p);
    let mut again = playing(d.path(), false);
    again.app().set_drawing_code(true);
    assert!(!again.app().skip_drawing());
}

#[test]
fn drawing_code_inherits_the_console_setting_until_the_game_overrides_it() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    let a = p.app();
    a.set_right_stick(true);
    a.set_stick_code(1);
    a.set_drawing_code(true);
    controls(a, QuickRow::LocalScope);
    press(a, Btn::A);
    controls(a, QuickRow::LocalDrawing);
    press(a, Btn::A);
    assert!(!a.skip_drawing());
    assert!(a.stick_moves());
    controls(a, QuickRow::LocalScope);
    press(a, Btn::A);
    controls(a, QuickRow::LocalDrawing);
    press(a, Btn::A);
    assert!(a.skip_drawing());
    controls(a, QuickRow::LocalScope);
    press(a, Btn::A);
    assert_eq!(a.quick_value(QuickRow::LocalDrawing), Some(QuickValue::Off));
}

#[test]
fn hardcore_leaves_the_code_off() {
    let d = card(SlotState { ra_hardcore: true, ..SlotState::default() });
    let mut p = playing(d.path(), true);
    let a = p.app();
    a.set_right_stick(true);
    a.set_stick_code(1);
    a.set_drawing_code(true);
    assert!(!a.skip_drawing());
    assert!(a.in_game_hidden().contains(&QuickRow::LocalDrawing));
    assert!(!a.stick_moves());
    assert!(a.in_game_hidden().contains(&QuickRow::LocalStick));
}

#[test]
fn a_child_switches_and_touches_but_sets_nothing() {
    let d = card(SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() });
    let mut p = playing(d.path(), true);
    assert!(p.app().kid_locked());
    assert!(p.app().in_game_hidden().contains(&QuickRow::GameControls));
    p.tap(Btn::L2);
    assert!(!p.app().ds_view().top);
    p.down(Btn::R2);
    assert!(p.app().steer_stylus([0, 0]).is_some());
}

#[test]
fn two_panels_keep_l2_r2_and_the_stick_as_they_were() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    p.app().set_two_panels(true);
    let a = p.app();
    assert!(!a.one_panel_ds() && !a.has_stylus());
    assert!(a.left_stick_dpad());
    assert_eq!(a.steer_stylus(RIGHT), None);
    let hidden = a.in_game_hidden();
    for row in [QuickRow::LocalLayout, QuickRow::LocalScale, QuickRow::LocalSwitch, QuickRow::LocalTouch, QuickRow::LocalStick] {
        assert!(hidden.contains(&row));
    }
    assert!(!a.buttons_here().iter().any(|l| matches!(l.does, Does::SwitchScreens | Does::TouchScreen)));
    p.tap(Btn::L2);
    p.app().set_two_panels(false);
    assert!(p.app().ds_view().top);
}

#[test]
fn another_game_starts_on_the_first_screen_again() {
    let d = card(SlotState::default());
    let mut p = playing(d.path(), true);
    p.tap(Btn::L2);
    assert!(!p.app().ds_view().top);
    p.app().apply(Action::Eject);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !matches!(p.app().phase(), Phase::Shelf) {
        assert!(Instant::now() < deadline);
        assert_eq!(p.app().steer_stylus(RIGHT), None);
        p.step(&[]);
    }
    p.tap(Btn::A);
    while !matches!(p.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "{:?}", p.app().phase());
        p.step(&[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(p.app().ds_view().top);
}

#[test]
fn a_state_keeps_the_top_screen_and_not_a_slanted_piece_of_it() {
    let (w, h) = (slot_retro::DS_W, slot_retro::DS_H);
    let frame: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| [x as u8, y as u8, (y >= h / 2) as u8, 0]))
        .flatten()
        .collect();
    let png = slot::thumb::of(&frame, (w, h)).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut px = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut px).unwrap();
    for (i, p) in px.chunks_exact(3).enumerate() {
        let (x, y) = (i % 240, i / 240);
        assert_eq!(p, [0, (y + 16) as u8, (x + 8) as u8], "{x} {y}");
    }
}
