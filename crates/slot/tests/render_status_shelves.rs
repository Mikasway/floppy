//! The shelves of the statuses and their boxes in Auto Collections as they are drawn, in both
//! styles, both languages and at each width. On its own: the style and the language are the
//! process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::auto_collections::AutoListFaces;
use slot::screen::Screen;
use slot::series_header_faces::HeaderKey;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, Recent, ShelfMode, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, check_box_face, footer_ink, prompt_legends, quick_name_cuts, quick_name_face,
    series_header_face, title_line_face, CheckLine, QuickRow,
};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// The carts and the words of the shelf, as the frontend makes them.
fn dress_shelf(a: &mut App, r: &mut Raster) {
    for want in a.face_wants() {
        let face = cart_face(a.face_cart(want.shelf, want.index).expect("a cart"));
        let tex = r.tex(face.w, face.h, face.rgba);
        a.set_cart_face(want.shelf, want.index, tex);
    }
    let header = HeaderKey::of(a).map(|k| up(r, series_header_face(&k.name, k.emblem, k.canvas_w as f32)));
    a.set_series_header_face(header);
    if let Some(text) = a.slot_text() {
        let (tex, w, h) = up(r, title_line_face(&text));
        a.set_shelf_platform_face(tex, w, h);
    }
}

/// The words of the list, as the frontend makes them.
fn dress_list(a: &mut App, r: &mut Raster) {
    let (rows, _) = a.auto_list_view().expect("the list is open");
    let mut word = |text: &str| [false, true].map(|lit| up(r, quick_name_face(text, lit)));
    let lines = rows
        .iter()
        .map(|row| CheckLine {
            label: word(row.label),
            cuts: quick_name_cuts(row.label),
            count: Some(word(&row.count.to_string())),
            on: Some(row.on),
        })
        .collect();
    let boxes = [false, true].map(|on| [false, true].map(|lit| up(r, check_box_face(on, lit))));
    let legends = [false, true].map(|light| {
        prompt_legends(footer_ink(light), "Back", "Tick").map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    });
    a.set_auto_list_faces(AutoListFaces { lines, boxes: Some(boxes), legends: Some(legends), create: None });
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Advance Wars", "Apotris", "Emerald", "Fusion", "Golden Sun", "Zelda"]);
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        shelf_mode: ShelfMode::Collections,
        finished: vec![Recent { platform: Platform::Gba, stem: "Fusion".into() }],
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let put = |name: &str, body: &str| std::fs::write(d.path().join("Config").join(name), body).unwrap();
    put("status.txt", "try gba/Advance Wars\nplaying gba/Emerald\nplaying gba/Golden Sun\nplaying gba/Zelda\nhold gba/Apotris\n");
    put("series.txt", "To Try Games\nPlaying Games\nOn Hold Games\n");

    let mut a = App::boot(d.path());
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let shot = |a: &mut App, r: &mut Raster, name: &str| {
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

    let mut all = Vec::new();
    for (key, name) in [("auto/to-try", "1-to-try"), ("auto/playing", "2-playing"), ("auto/on-hold", "3-on-hold")] {
        for _ in 0..6 {
            if a.shelf_key() == key {
                break;
            }
            common::through(&mut a, Btn::R1);
        }
        assert_eq!(a.shelf_key(), key, "{what}");
        for _ in 0..4 {
            dress_shelf(&mut a, &mut r);
            (0..60).for_each(|_| a.update(1.0 / 60.0));
        }
        all.push(shot(&mut a, &mut r, name));
    }
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::AutoCollections] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Down);
    dress_list(&mut a, &mut r);
    (0..60).for_each(|_| a.update(1.0 / 60.0));
    all.push(shot(&mut a, &mut r, "4-boxes"));
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

#[test]
fn the_three_shelves_and_their_boxes_are_drawn() {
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
