mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, reach, tmp_root_with_carts};
use picture::{dress_with_pages, save_png, shoot};
use raster::Raster;
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Language, SlotState};
use slot_ui::{QuickRow, QuickValue, Toast};

fn press(app: &mut App, button: Btn) {
    app.apply(Action::GbaDown(button));
    app.apply(Action::GbaUp(button));
}

#[test]
fn the_next_launch_skips_resume_and_guarded_shortcuts_are_refused() {
    let dir = tmp_root_with_carts(&["Sample"]);
    let state = SlotState {
        cart: Some("Sample".into()),
        clock_set: true,
        resume_power_on: true,
        resume_insert: true,
        ra_hardcore: true,
        ..SlotState::default()
    };
    write_slot_state(dir.path(), &state).unwrap();
    let mut app = App::boot(dir.path());
    assert!(matches!(app.phase(), Phase::Shelf));
    assert_eq!(app.toast(), Some(Toast::HardcoreFresh));
    app.apply(Action::Insert);
    assert!(app.starting_clean());
    assert_eq!(app.resume_read(Ok(Some(vec![5]))), Some(None));
    app.set_snapshot(common::StubSnapshot::boxed());
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    assert!(matches!(app.phase(), Phase::Playing { .. }));
    assert!(!app.may_load_state());
    assert!(!app.may_rewind());
    for aid in [Action::LoadState, Action::RewindStart] {
        app.apply(aid);
        assert_eq!(app.toast(), Some(Toast::HardcoreBlocked));
    }
}

#[test]
fn the_in_game_setting_never_restarts_a_running_game() {
    let dir = tmp_root_with_carts(&["Sample"]);
    let mut app = app_playing_in(dir.path(), "Sample");
    assert!(app.may_load_state());
    app.apply(Action::QuickMenu);
    reach(&mut app, QuickRow::More, App::in_game_menu, |app| {
        press(app, Btn::Down)
    });
    press(&mut app, Btn::A);
    reach(&mut app, QuickRow::GameHardcore, App::in_game_menu, |app| {
        press(app, Btn::Down)
    });
    press(&mut app, Btn::A);
    assert!(matches!(app.phase(), Phase::Playing { .. }));
    assert!(app.may_load_state());
    assert!(read_slot_state(dir.path()).ra_hardcore);
    press(&mut app, Btn::A);
    assert!(!read_slot_state(dir.path()).ra_hardcore);
}

#[test]
fn the_achievements_page_explains_local_hardcore() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for pixel in [false, true] {
            for fr in [false, true] {
                let dir = tmp_root_with_carts(&["Sample"]);
                let state = SlotState {
                    clock_set: true,
                    pixel_ui: pixel,
                    language_picked: true,
                    language: if fr {
                        Language::French
                    } else {
                        Language::English
                    },
                    ..SlotState::default()
                };
                write_slot_state(dir.path(), &state).unwrap();
                let mut app = App::boot(dir.path());
                app.set_panel((width, 480));
                slot_ui::i18n::set_lang(if fr {
                    slot_ui::i18n::Lang::Fr
                } else {
                    slot_ui::i18n::Lang::En
                });
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                let mut raster = Raster::new();
                dress_with_pages(&mut app, &mut raster, size, pixel, &[&QuickRow::RA]);
                for _ in 0..90 {
                    app.update(1.0 / 60.0);
                }
                app.apply(Action::QuickMenu);
                reach(&mut app, QuickRow::Network, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                press(&mut app, Btn::A);
                reach(&mut app, QuickRow::Ra, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                press(&mut app, Btn::A);
                reach(&mut app, QuickRow::RaHardcore, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                assert_eq!(app.quick_value(QuickRow::RaHardcore), Some(QuickValue::Off));
                press(&mut app, Btn::Right);
                assert_eq!(app.quick_value(QuickRow::RaHardcore), Some(QuickValue::On));
                for _ in 0..35 {
                    app.update(1.0 / 60.0);
                }
                let mut out = Vec::new();
                app.draw(&mut out);
                let pixels = shoot(&mut raster, &out, size);
                let lang = if fr { "fr" } else { "en" };
                let style = if pixel { "pixel" } else { "normal" };
                save_png(&pixels, size, &format!("hardcore-{style}-{lang}-{width}"));
            }
        }
    }
}
