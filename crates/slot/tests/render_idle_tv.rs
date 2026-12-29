mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Language, SlotState};
use slot_ui::{QuickRow, QuickValue};

#[test]
fn the_shelf_television_is_opt_in_and_the_first_input_wakes_the_shelf() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for pixel in [false, true] {
            for fr in [false, true] {
                for enabled in [false, true] {
                    let card = tmp_root_with_carts(&["Sample"]);
                    let language = if fr {
                        Language::French
                    } else {
                        Language::English
                    };
                    write_slot_state(
                        card.path(),
                        &SlotState {
                            shelf_tv: enabled,
                            clock_set: true,
                            language,
                            language_picked: true,
                            pixel_ui: pixel,
                            ..SlotState::default()
                        },
                    )
                    .unwrap();
                    let mut app = App::boot(card.path());
                    app.set_panel((width, 480));
                    let size = (app.canvas().w as u32, app.canvas().h as u32);
                    let mut raster = Raster::new();
                    dress(&mut app, &mut raster, size, pixel);
                    for _ in 0..90 {
                        app.update(1.0 / 60.0);
                    }
                    assert!(app.browsed_rom().is_some());
                    let frames = |app: &App, raster: &mut Raster| {
                        let mut out = Vec::new();
                        app.draw(&mut out);
                        let television = matches!(out.first(), Some(slot_gfx::Draw::Rect { colour, .. }) if *colour == [0.035, 0.039, 0.047, 1.0]);
                        (television, shoot(raster, &out, size))
                    };
                    assert!(!frames(&app, &mut raster).0);
                    for _ in 0..1900 {
                        app.update(1.0 / 60.0);
                    }
                    let (idle, image) = frames(&app, &mut raster);
                    if enabled {
                        assert!(idle);
                        let lang = if fr { "fr" } else { "en" };
                        let style = if pixel { "pixel" } else { "normal" };
                        save_png(&image, size, &format!("idle-tv-{style}-{lang}-{width}"));
                        app.apply(Action::GbaDown(Btn::A));
                        app.apply(Action::GbaUp(Btn::A));
                        assert!(app.browsed_rom().is_some());
                        assert!(!frames(&app, &mut raster).0);
                        if width == 640 && !pixel && !fr {
                            app.tick_ms(34_000);
                            app.tick_ms(64_000);
                            assert!(frames(&app, &mut raster).0);
                            app.apply(Action::LidClose);
                            assert!(matches!(app.phase(), Phase::Doze { .. }));
                            assert!(!frames(&app, &mut raster).0);
                            app.apply(Action::LidOpen);
                            assert!(matches!(app.phase(), Phase::Shelf));
                        }
                        app.apply(Action::QuickMenu);
                        let press = |app: &mut App, button| {
                            app.apply(Action::GbaDown(button));
                            app.apply(Action::GbaUp(button));
                        };
                        common::reach(&mut app, QuickRow::General, App::quick_menu, |app| {
                            press(app, Btn::Down)
                        });
                        press(&mut app, Btn::A);
                        common::reach(&mut app, QuickRow::ShelfTv, App::quick_menu, |app| {
                            press(app, Btn::Down)
                        });
                        assert_eq!(app.quick_value(QuickRow::ShelfTv), Some(QuickValue::On));
                        for _ in 0..30 {
                            app.update(1.0 / 60.0);
                        }
                        let (_, menu) = frames(&app, &mut raster);
                        save_png(
                            &menu,
                            size,
                            &format!("idle-tv-settings-{style}-{lang}-{width}"),
                        );
                        press(&mut app, Btn::Right);
                        assert_eq!(app.quick_value(QuickRow::ShelfTv), Some(QuickValue::Off));
                        assert!(!read_slot_state(card.path()).shelf_tv);
                    } else {
                        assert!(!idle);
                    }
                }
            }
        }
    }
}
