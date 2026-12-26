//! The search as it is drawn: the menu, the keyboard and the found games, in both styles, both
//! languages and at each width. On its own: the style and the language are the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;
#[path = "common/picture.rs"]
mod picture;

use common::{app_booting_at, tmp_root_with_carts, write_gb_cart, CLOCK_IS_SET};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot::search_faces::SearchSync;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::keyboard_faces;

const GAMES: [&str; 9] = [
    "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two (Europe)",
    "Quake (Europe)",
    "Quake (USA)",
    "Quartet (Japan)",
    "Qix (World)",
    "Quidditch World Cup (Europe)",
    "Quad Desert Fury (USA)",
    "Quick Yoga Training (Europe) (En,Fr,De,Es,It)",
    "Zelda (Europe)",
];

fn dress_keyboard(a: &mut App, r: &mut Raster) {
    let faces = keyboard_faces(a.keyboard().expect("no keyboard"), a.canvas(), a.light());
    let tex = faces.upload(|f| r.tex(f.w, f.h, f.rgba.clone()));
    a.set_keyboard_tex(Some(tex));
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!(
        "{style}-{}-{}",
        if lang == Lang::Fr { "fr" } else { "en" },
        panel.0
    );
    let d = tmp_root_with_carts(&GAMES);
    write_gb_cart(&d, "Quarth (Japan)", "QUARTH");
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: match lang {
            Lang::Fr => Language::French,
            Lang::En => Language::English,
        },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let shot = |a: &mut App, r: &mut Raster, name: &str| {
        for _ in 0..60 {
            a.update(1.0 / 60.0);
        }
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(r, &out, size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    a.apply(Action::QuickMenu);
    let menu = shot(&mut a, &mut r, "1-menu");
    press(&mut a, Btn::A);
    dress_keyboard(&mut a, &mut r);
    let empty = shot(&mut a, &mut r, "2-keyboard");
    // Three "q" find nothing.
    for _ in 0..3 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    common::wait_for_search(&mut a);
    dress_keyboard(&mut a, &mut r);
    let nothing = shot(&mut a, &mut r, "3-nothing");
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    dress_keyboard(&mut a, &mut r);
    let typed = shot(&mut a, &mut r, "4-typed");
    press(&mut a, Btn::Start);
    common::wait_for_search(&mut a);
    let mut faces = SearchSync::default();
    faces.sync(&mut a, &mut r);
    let list = shot(&mut a, &mut r, "5-list");
    press(&mut a, Btn::Up);
    faces.sync(&mut a, &mut r);
    let end = shot(&mut a, &mut r, "6-list-end");
    let all = [menu, empty, nothing, typed, list, end];
    for pair in all.windows(2) {
        assert!(pair[0] != pair[1], "{what}: two screens look the same");
    }
}

#[test]
fn each_step_of_the_search_is_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
}
