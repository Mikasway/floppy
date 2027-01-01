mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, reach, tmp_root_with_carts};
use picture::{dress_with_pages, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot_input::{Action, Btn, Context, Gestures, RawEvent};
use slot_store::{Language, SlotState};
use slot_ui::{quick_value_face, QuickRow, QuickValue};

const FILE: &str = "Config/game_controls.json";

fn press(app: &mut App, button: Btn) {
    app.apply(Action::GbaDown(button));
    app.apply(Action::GbaUp(button));
}

fn at(app: &mut App, row: QuickRow) {
    reach(app, row, App::in_game_menu, |app| press(app, Btn::Down));
}

fn open(app: &mut App) {
    app.apply(Action::QuickMenu);
    at(app, QuickRow::More);
    press(app, Btn::A);
    at(app, QuickRow::GameControls);
    press(app, Btn::A);
}

#[test]
fn game_over_console_over_general_and_one_press_to_restore() {
    let dir = tmp_root_with_carts(&["Sample"]);
    std::fs::write(
        dir.path().join(FILE),
        r#"{"GBA":{"":{"rumble":"off","a":"x"},"Sample":{"rumble":"on","a":"y"}}}"#,
    )
    .unwrap();
    let mut app = app_playing_in(dir.path(), "Sample");
    assert!(app.rumble_enabled());
    open(&mut app);
    at(&mut app, QuickRow::LocalA);
    let shown = app.binding_texts();
    assert!(shown.contains(&"Y".to_string()));
    press(&mut app, Btn::A);
    assert_eq!(app.capture_row(), Some(QuickRow::LocalA));
    app.capture_input(RawEvent::Down(Btn::L1));
    let settings = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
    assert!(settings.contains("\"a\": \"l1\""));
    press(&mut app, Btn::Y);
    assert!(!app.rumble_enabled());
    assert!(!std::fs::read_to_string(dir.path().join(FILE))
        .unwrap()
        .contains("\"Sample\""));
    at(&mut app, QuickRow::LocalScope);
    press(&mut app, Btn::A);
    assert_eq!(
        app.quick_value(QuickRow::LocalScope),
        Some(QuickValue::ControlConsole)
    );
    at(&mut app, QuickRow::RestoreLocalControls);
    press(&mut app, Btn::A);
    assert!(app.rumble_enabled());
    assert_eq!(
        std::fs::read_to_string(dir.path().join(FILE)).unwrap(),
        "{}"
    );
}

#[test]
fn changing_game_buttons_keeps_menu_save_and_eject_reachable() {
    let dir = tmp_root_with_carts(&["Sample"]);
    std::fs::write(
        dir.path().join(FILE),
        r#"{"GBA":{"Sample":{"a":"select","b":"r1","start":"none","l":"menu+r1"}}}"#,
    )
    .unwrap();
    let app = app_playing_in(dir.path(), "Sample");
    let mut keys = Gestures::new();
    keys.set_context(Context::Game);
    keys.set_entries(app.button_entries());
    let mut events = Vec::new();
    for (time, event) in [
        (0, RawEvent::Down(Btn::Select)),
        (20, RawEvent::Down(Btn::R1)),
        (40, RawEvent::Up(Btn::R1)),
        (60, RawEvent::Up(Btn::Select)),
        (100, RawEvent::Down(Btn::Menu)),
        (120, RawEvent::Up(Btn::Menu)),
        (900, RawEvent::Down(Btn::Menu)),
    ] {
        events.extend(keys.feed(event, time));
    }
    events.extend(keys.tick(3000));
    for action in [Action::SaveState, Action::QuickMenu, Action::Eject] {
        assert!(events.contains(&action), "{action:?} absent: {events:?}");
    }
}

#[test]
fn a_button_the_console_has_not_has_no_row() {
    let hidden_on = |dir: &tempfile::TempDir| app_playing_in(dir.path(), "Sample").in_game_hidden();
    let gb = hidden_on(&common::tmp_root_with_gb_carts(&["Sample"]));
    let gba = hidden_on(&tmp_root_with_carts(&["Sample"]));
    for row in [QuickRow::LocalL, QuickRow::LocalR] {
        assert!(gb.contains(&row) && !gba.contains(&row), "{row:?}");
    }
    assert!(!gb.contains(&QuickRow::LocalTurboA));
    // The rows of a DS game's screens.
    for row in [QuickRow::LocalLayout, QuickRow::LocalSwitch, QuickRow::LocalTouch] {
        assert!(gb.contains(&row) && gba.contains(&row), "{row:?}");
    }
}

#[test]
fn corrupt_or_unknown_settings_fall_back_to_general() {
    let dir = tmp_root_with_carts(&["Sample"]);
    for contents in ["{\"", r#"{"GBA":{"Sample":{"rumble":"future"}}}"#] {
        std::fs::write(dir.path().join(FILE), contents).unwrap();
        let app = app_playing_in(dir.path(), "Sample");
        assert!(app.rumble_enabled());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(FILE)).unwrap(),
            contents
        );
    }
}

#[test]
fn menu_captures() {
    if std::env::var_os("SCRATCH_PNG_DIR").is_none() {
        return;
    }
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        let pixel = true;
        for fr in [false, true] {
            let dir = tmp_root_with_carts(&["Sample"]);
            let state = SlotState {
                clock_set: true,
                language_picked: true,
                language: if fr {
                    Language::French
                } else {
                    Language::English
                },
                ..SlotState::default()
            };
            slot_store::write_slot_state(dir.path(), &state).unwrap();
            let mut app = App::boot(dir.path());
            app.set_panel((width, 480));
            slot_ui::i18n::set_lang(if fr {
                slot_ui::i18n::Lang::Fr
            } else {
                slot_ui::i18n::Lang::En
            });
            app.apply(Action::Insert);
            app.set_snapshot(common::StubSnapshot::boxed());
            app.on_core_ready();
            for _ in 0..120 {
                app.update(1.0 / 60.0);
            }
            let size = (app.canvas().w as u32, app.canvas().h as u32);
            let mut raster = Raster::new();
            dress_with_pages(
                &mut app,
                &mut raster,
                size,
                pixel,
                &[QuickRow::LocalScope.page()],
            );
            open(&mut app);
            for text in app.binding_texts() {
                let faces = [false, true].map(|lit| up(&mut raster, quick_value_face(&text, lit)));
                app.add_binding_face(text, faces);
            }
            let lang = if fr { "fr" } else { "en" };

            for (row, screen) in [
                (QuickRow::LocalScope, "buttons"),
                (QuickRow::LocalRumble, "rumble"),
            ] {
                at(&mut app, row);
                for _ in 0..35 {
                    app.update(1.0 / 60.0);
                }
                let mut out = Vec::new();
                app.draw(&mut out);
                let pixels = shoot(&mut raster, &out, size);
                save_png(
                    &pixels,
                    size,
                    &format!("game-controls-{screen}-pixel-{lang}-{width}"),
                );
            }
        }
    }
}

#[test]
fn the_controls_entry_is_hidden_in_child_mode() {
    let dir = tmp_root_with_carts(&["Sample"]);
    slot_store::write_slot_state(
        dir.path(),
        &SlotState {
            cart: Some("Sample".into()),
            clock_set: true,
            kid_mode: slot_store::KidMode::Shelves,
            ..SlotState::default()
        },
    )
    .unwrap();
    let app = App::boot(dir.path());
    assert!(app.kid_locked());
    assert!(app.in_game_hidden().contains(&QuickRow::GameControls));
}
