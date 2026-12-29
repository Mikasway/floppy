//! What is said when slot gives something up for the game to keep up, as it is drawn over the
//! game. Both styles, both languages, each width. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::keeping_up::{REACTIVE, REWIND};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{toast_face, TexId, Toast};

#[test]
fn what_was_given_up_is_drawn_over_the_game() {
    std::env::remove_var("SLOT_LANG");
    for panel in [(640, 480), (720, 480)] {
        for (lang, tongue) in [(Lang::Fr, "fr"), (Lang::En, "en")] {
            for pixel in [false, true] {
                for (eased, toast, name) in [
                    (REACTIVE, Toast::ReactiveEased, "buttons"),
                    (REWIND, Toast::RewindStopped, "rewind"),
                ] {
                    let d = common::tmp_root_with_carts(&["Sample"]);
                    let mut a = common::app_playing_in(d.path(), "Sample");
                    a.set_two_panels(false);
                    a.set_panel(panel);
                    set_pixel(pixel);
                    set_lang(lang);
                    let size = (a.canvas().w as u32, a.canvas().h as u32);
                    let mut r = Raster::new();
                    dress(&mut a, &mut r, size, pixel);
                    let mut faces = vec![TexId::from_raw(1); Toast::all().len()];
                    let said = toast_face(toast);
                    faces[toast.index()] = r.tex(said.w, said.h, said.rgba);
                    a.set_toast_faces(faces);
                    let mut shot = |a: &slot::app::App| {
                        let mut out = Vec::new();
                        a.draw(&mut out);
                        shoot(&mut r, &out, size)
                    };
                    let before = shot(&a);
                    a.set_eased(eased);
                    let now = a.now();
                    a.tick_ms(now + 300);
                    let after = shot(&a);
                    let style = if pixel { "pixel" } else { "normal" };
                    let what = format!("{name}-{style}-{tongue}-{}", panel.0);
                    save_png(&after, size, &what);
                    assert_ne!(before, after, "{what}: nothing is drawn");
                }
            }
        }
    }
    set_pixel(false);
}
