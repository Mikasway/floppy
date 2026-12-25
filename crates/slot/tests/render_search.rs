//! The search as it is drawn: the menu, the keyboard and the found games, in both styles, both
//! languages and at each width. On its own: the style and the language are the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, tmp_root_with_carts, write_gb_cart, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot::search::Faces;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    footer_ink, hud_word, keyboard_faces, prompt_legends, quick_label_face, quick_legend_faces,
    quick_name_pointer_face, quick_pointer_face, result_room, result_row_face, NetLine,
    QuickMenuFaces, QuickRow, QuickValue, TexId, UndoFace,
};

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

fn up(raster: &mut Raster, f: UndoFace) -> (TexId, u32, u32) {
    (raster.tex(f.w, f.h, f.rgba), f.w, f.h)
}

/// The app's pictures, as the frontend hands them.
fn dress(a: &mut App, r: &mut Raster, (w, h): (u32, u32), pixel: bool) {
    let ground = slot_ui::blur_background_at(w, h).expect("a ground");
    let ground = r.tex(w, h, ground);
    a.set_ground(ground);
    a.set_blur(ground);
    a.set_wallpaper(ground);
    a.set_ground_width(w);
    let (back, front) = match pixel {
        true => (slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel()),
        false => (slot_ui::slot_back(), slot_ui::slot_front()),
    };
    let [back, front] = [back, front].map(|p| r.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
    a.set_slot_faces(back, front);
    let labels = QuickRow::ALL
        .iter()
        .map(|row| match QuickRow::MAIN.contains(row) {
            true => [false, true].map(|lit| up(r, quick_label_face(*row, lit))),
            false => [(TexId::from_raw(1), 1, 1); 2],
        });
    let labels = labels.collect();
    let mut legend = |light| {
        quick_legend_faces(footer_ink(light)).map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    };
    let [legend, legend_light] = [legend(false), legend(true)];
    let none = (TexId::from_raw(1), 1, 1);
    a.set_quick_menu_faces(QuickMenuFaces {
        labels,
        label_cuts: Vec::new(),
        pointer: up(r, quick_pointer_face()),
        values: vec![[none; 2]; QuickValue::ALL.len()],
        legend,
        legend_light,
        descriptions: [none; 2],
        language_heading: none,
        name_pointer: up(r, quick_name_pointer_face()),
    });
    let ink = footer_ink(false);
    let (clock, w, _) = up(r, hud_word("21:48", ink));
    a.set_shelf_clock_face(clock, w);
    let (percent, w, _) = up(r, hud_word("76%", ink));
    a.set_battery_percent_face(percent, w);
}

fn dress_keyboard(a: &mut App, r: &mut Raster) {
    let faces = keyboard_faces(a.keyboard().expect("no keyboard"), a.canvas(), a.light());
    let tex = faces.upload(|f| r.tex(f.w, f.h, f.rgba.clone()));
    a.set_keyboard_tex(Some(tex));
}

fn dress_list(a: &mut App, r: &mut Raster) {
    let room = result_room(a.canvas());
    let (count, _) = a.search().place().expect("no list");
    let rows = a.search().rows(0, count);
    let line = |row: &slot::search::Row, r: &mut Raster| NetLine {
        label: [false, true].map(|lit| up(r, result_row_face(&row.title, &row.place, room, lit))),
        cuts: Default::default(),
        value: None,
        lock: false,
        bars: None,
    };
    let lines = rows.iter().map(|row| line(row, r)).collect();
    let legends = [false, true].map(|light| {
        prompt_legends(footer_ink(light), "Back", "Show").map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    });
    a.set_search_faces(Faces {
        lines,
        legends: Some(legends),
    });
}

/// The frame, in tiles of the size the raster draws.
fn shoot(r: &mut Raster, out: &[Draw], (w, h): (u32, u32)) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for top in (0..h).step_by(OUT_H as usize) {
        for left in (0..w).step_by(OUT_W as usize) {
            let moved: Vec<Draw> = out
                .iter()
                .map(|d| shifted(d, left as f32, top as f32))
                .collect();
            r.fill([0.0, 0.0, OUT_W as f32, OUT_H as f32], |_, _| {
                [0.0, 0.0, 0.0, 1.0]
            });
            r.draw(&moved);
            let tile = r.rgba8();
            let len = (OUT_W.min(w - left) * 4) as usize;
            for y in 0..OUT_H.min(h - top) {
                let from = (y * OUT_W * 4) as usize;
                let to = (((top + y) * w + left) * 4) as usize;
                px[to..to + len].copy_from_slice(&tile[from..from + len]);
            }
        }
    }
    px
}

fn shifted(d: &Draw, left: f32, top: f32) -> Draw {
    let mut d = *d;
    if let Draw::Rect { x, y, .. } | Draw::Tex { x, y, .. } | Draw::Part { x, y, .. } = &mut d {
        *x -= left;
        *y -= top;
    }
    d
}

fn save_png(px: &[u8], (w, h): (u32, u32), name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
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
    dress_keyboard(&mut a, &mut r);
    let nothing = shot(&mut a, &mut r, "3-nothing");
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    dress_keyboard(&mut a, &mut r);
    let typed = shot(&mut a, &mut r, "4-typed");
    press(&mut a, Btn::Start);
    dress_list(&mut a, &mut r);
    let list = shot(&mut a, &mut r, "5-list");
    press(&mut a, Btn::Up);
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
