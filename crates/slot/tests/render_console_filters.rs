mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, reach, tmp_root_with_carts};
use picture::{dress_with_pages, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::Platform;
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{QuickRow, QuickValue};

fn press(app: &mut App, btn: Btn) {
    app.apply(Action::GbaDown(btn));
    app.apply(Action::GbaUp(btn));
}

#[test]
fn the_console_pause_menu_draws_both_families_of_filters() {
    std::env::remove_var("SLOT_LANG");
    let card = tmp_root_with_carts(&[]);
    let games = card.path().join("Games/PS1");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("Sample.iso"), b"fixture").unwrap();

    for width in [640, 720] {
        for pixel in [false, true] {
            for lang in [Lang::En, Lang::Fr] {
                let mut app = app_playing_in(card.path(), "Sample");
                assert_eq!(
                    app.seated_cart().map(|cart| cart.platform),
                    Some(Platform::Ps1)
                );
                app.set_panel((width, 480));
                set_pixel(pixel);
                set_lang(lang);
                let mut raster = Raster::new();
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                dress_with_pages(
                    &mut app,
                    &mut raster,
                    size,
                    pixel,
                    &[&QuickRow::PLAY_SCREEN],
                );
                let carts = slot_store::scan(card.path())
                    .unwrap()
                    .into_iter()
                    .map(|cart| {
                        let face = slot_ui::cart_face(&cart);
                        raster.tex(face.w, face.h, face.rgba)
                    });
                app.set_faces(carts.collect());
                let toasts = slot_ui::Toast::all().into_iter().map(|toast| {
                    let face = slot_ui::toast_face(toast);
                    raster.tex(face.w, face.h, face.rgba)
                });
                app.set_toast_faces(toasts.collect());
                app.apply(Action::QuickMenu);
                for step in [QuickRow::More, QuickRow::Settings, QuickRow::PlayScreen] {
                    reach(
                        &mut app,
                        step,
                        |a| a.in_game_menu(),
                        |a| press(a, Btn::Down),
                    );
                    press(&mut app, Btn::A);
                }
                let row = QuickRow::Shader;
                reach(&mut app, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
                assert_eq!(app.quick_value(row), Some(QuickValue::Sharp));

                for _ in 0..6 {
                    press(&mut app, Btn::Right);
                }
                for (choice, name) in [
                    (QuickValue::OldTvLow, "old-tv-1"),
                    (QuickValue::OldTvMedium, "old-tv-2"),
                    (QuickValue::OldTvHigh, "old-tv-3"),
                    (QuickValue::ClearPixelsLow, "clear-pixels-1"),
                    (QuickValue::ClearPixelsMedium, "clear-pixels-2"),
                    (QuickValue::ClearPixelsHigh, "clear-pixels-3"),
                ] {
                    press(&mut app, Btn::Right);
                    assert_eq!(app.quick_value(row), Some(choice));
                    for _ in 0..25 {
                        app.update(1.0 / 60.0);
                    }
                    let mut draw = Vec::new();
                    app.draw(&mut draw);
                    let image = shoot(&mut raster, &draw, size);
                    let lang = if lang == Lang::Fr { "fr" } else { "en" };
                    let style = if pixel { "pixel" } else { "normal" };
                    save_png(
                        &image,
                        size,
                        &format!("pause-{name}-{style}-{lang}-{width}"),
                    );
                }
            }
        }
    }
}
