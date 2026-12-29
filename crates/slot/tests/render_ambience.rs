//! The Ambience page as the whole app draws it, in both styles, both languages and both sizes,
//! in the original colours and in the others. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, reach, through, tmp_root_with_carts, CLOCK_IS_SET};
use picture::{dress_with_pages, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Language, MenuColors, SlotState};
use slot_ui::i18n::{set_lang, Lang};

use slot_ui::{tone, QuickRow};

#[test]
fn the_page_in_every_colour() {
    let sizes = [(640, 480), (720, 480), (720, 720)];
    for lang in [Lang::Fr, Lang::En] {
        let pixel = true;
        for size in sizes {
            // Every colour once at the smallest size, one of them at the others.
            let colors = if size.0 == 640 { &MenuColors::ALL[..] } else { &MenuColors::ALL[1..2] };
            let dark = colors.iter().map(|c| (*c, Appearance::Dark));
            for (menu_colors, appearance) in dark.chain([(MenuColors::Ocean, Appearance::Light)]) {
                let d = tmp_root_with_carts(&["Emerald"]);
                let state = SlotState {
                    clock_set: true,
                    language: if lang == Lang::Fr { Language::French } else { Language::English },
                    language_picked: true,
                    menu_colors,
                    appearance,
                    button_sounds: 4,
                    // The card has no `Music/`: the row says so.
                    shelf_music: 4,
                    ..SlotState::default()
                };
                write_slot_state(d.path(), &state).unwrap();
                let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
                a.set_panel(size);

                set_lang(lang);
                let mut r = Raster::new();
                dress_with_pages(&mut a, &mut r, size, pixel, &[&QuickRow::AMBIENCE]);
                a.apply(Action::QuickMenu);
                let style = if appearance == Appearance::Light { "pixel-light" } else { "pixel" };
                let name = |page| format!("{style}-{lang:?}-{}x{}-{}-{page}", size.0, size.1, menu_colors.key());
                for page in [QuickRow::General, QuickRow::Ambience] {
                    reach(&mut a, page, App::quick_menu, |a| through(a, Btn::Down));
                    if page == QuickRow::Ambience && menu_colors == MenuColors::Ocean {
                        picture(&mut a, &mut r, size, &name("etagere"));
                    }
                    through(&mut a, Btn::A);
                }
                let px = picture(&mut a, &mut r, size, &name("ambiance"));
                let accent = tone::lit_ink(menu_colors);
                assert!(px.chunks_exact(4).any(|p| p[..3] == accent), "{menu_colors:?}: the chosen row is not in its colour");
            }
        }
    }
    tone::set(MenuColors::Original);
}

fn picture(a: &mut App, r: &mut Raster, size: (u32, u32), name: &str) -> Vec<u8> {
    a.update(1.0);
    let mut out = Vec::new();
    a.draw(&mut out);
    let px = shoot(r, &out, size);
    save_png(&px, size, name);
    px
}
