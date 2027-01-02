//! The console status uses the regular pixel message and is reachable from Network.
mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, reach, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Language, SlotState};
use slot_ui::{
    footer_ink, message_detail_face, message_title_face, update_legends, QuickRow, OUT_W,
};

#[test]
fn the_nas_status_is_reachable_in_both_languages_and_themes() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for fr in [false, true] {
            for light in [false, true] {
                let root = tmp_root_with_carts(&["Emerald"]);
                let state = SlotState {
                    clock_set: true,
                    appearance: if light {
                        Appearance::Light
                    } else {
                        Appearance::Dark
                    },
                    language: if fr {
                        Language::French
                    } else {
                        Language::English
                    },
                    language_picked: true,
                    ..SlotState::default()
                };
                write_slot_state(root.path(), &state).unwrap();
                let (mut app, _) = app_booting_at(root.path(), CLOCK_IS_SET);
                app.set_two_panels(false);
                app.set_panel((width, 480));
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                let mut raster = Raster::new();
                dress(&mut app, &mut raster, size, true);
                if light {
                    let [back, front] = [slot_ui::slot_back_light(), slot_ui::slot_front_light()]
                        .map(|p| raster.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
                    app.set_slot_faces(back, front);
                }
                app.apply(Action::QuickMenu);
                for row in [QuickRow::Network, QuickRow::NasCopy] {
                    reach(
                        &mut app,
                        row,
                        |a| a.quick_menu(),
                        |a| a.apply(Action::GbaDown(Btn::Down)),
                    );
                    app.apply(Action::GbaDown(Btn::A));
                }
                let (title, detail) = app.update_text().expect("NAS status opens");
                assert_eq!(title, "NAS copy");
                assert_eq!(detail, slot_ui::i18n::tr("Set it up in Gamebit"));
                app.set_update_legends([false, true].map(|light| {
                    update_legends(footer_ink(light)).map(|face| {
                        let (tex, w, _) = up(&mut raster, face);
                        (tex, w)
                    })
                }));
                app.tick_ms(app.now() + 250);
                let lang = if fr { "fr" } else { "en" };
                let theme = if light { "light" } else { "dark" };
                for (name, detail) in [
                    ("off", detail.as_str()),
                    ("paused", "Paused. It goes on from the shelf."),
                    ("partial", "Partial copy. Files left out: 12"),
                    ("readonly", "No write access on the NAS"),
                    ("store", "File refused by the NAS. Is it full?"),
                ] {
                    app.set_update_faces(vec![
                        up(&mut raster, message_title_face(&title)),
                        up(&mut raster, message_detail_face(detail)),
                    ]);
                    let mut draws = Vec::new();
                    app.draw(&mut draws);
                    let pixels = shoot(&mut raster, &draws, size);
                    save_png(&pixels, size, &format!("nas-{name}-{lang}-{theme}-{width}"));
                }
            }
        }
    }
}
