mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{reach, tmp_root_with_carts};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, AnnualReview, Language, SlotState};
use slot_ui::{QuickRow, QuickValue};

fn press(app: &mut App, button: Btn) {
    app.apply(Action::GbaDown(button));
    app.apply(Action::GbaUp(button));
}

#[test]
fn the_shelf_setting_turns_off_the_annual_review() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for pixel in [false, true] {
            for fr in [false, true] {
                let card = tmp_root_with_carts(&["Sample"]);
                let language = if fr {
                    Language::French
                } else {
                    Language::English
                };
                write_slot_state(
                    card.path(),
                    &SlotState {
                        clock_set: true,
                        pixel_ui: pixel,
                        language,
                        language_picked: true,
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

                app.apply(Action::QuickMenu);
                reach(&mut app, QuickRow::General, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                press(&mut app, Btn::A);
                reach(&mut app, QuickRow::YearReview, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                assert_eq!(app.quick_value(QuickRow::YearReview), Some(QuickValue::On));
                press(&mut app, Btn::Right);
                assert_eq!(app.quick_value(QuickRow::YearReview), Some(QuickValue::Off));
                assert!(!AnnualReview::read(card.path()).unwrap().enabled);
                for _ in 0..30 {
                    app.update(1.0 / 60.0);
                }
                let mut out = Vec::new();
                app.draw(&mut out);
                let image = shoot(&mut raster, &out, size);
                let lang = if fr { "fr" } else { "en" };
                let style = if pixel { "pixel" } else { "normal" };
                save_png(
                    &image,
                    size,
                    &format!("year-review-setting-{style}-{lang}-{width}"),
                );
            }
        }
    }
}
