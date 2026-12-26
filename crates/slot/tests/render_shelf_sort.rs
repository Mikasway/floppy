//! Sort By as it is drawn: its row on each value, the shelf behind it and the line that says why
//! the game is there, under the lowest carts and without a title too, in both styles, both
//! languages and at each width. On its own: the style and the language are the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, ShelfSort, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, footer_ink, hud_word, quick_label_cuts, quick_label_face, quick_legend_faces,
    quick_name_pointer_face, quick_pointer_face, quick_value_face, reason_face, title_line_face,
    title_over_reason_face, QuickMenuFaces,
    QuickRow, QuickValue, TexId, UndoFace,
};

const LONG: &str = "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two";
const GAMES: [&str; 7] =
    ["Advance Wars", "Apotris", "Emerald", "Fusion", "Golden Sun", LONG, "Zelda"];
/// The seconds, the days since, the game.
const PLAYED: [(u64, i64, &str); 6] = [
    (600, 0, "gba/Zelda"),
    (9000, 1, "gba/Emerald"),
    (60, 1, "gba/Golden Sun"),
    (45_600, 200, "gba/Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two"),
    (45_600, 2, "gb/Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two"),
    (45_600, 0, "gg/Quest"),
];
/// The days since each came, none when the clock was wrong. The others were there before.
const ADDED: [(Option<i64>, &str); 4] = [
    (Some(0), "gba/Golden Sun"),
    (None, "gba/Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two"),
    (Some(300), "gba/Emerald"),
    (Some(1), "gg/Quest"),
];
const BEFORE: &str = "gba/Advance Wars\ngba/Apotris\ngba/Fusion\ngba/Zelda\ngb/Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two\n";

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
    let carts = a.carts().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
    a.set_faces(carts);
    let none = (TexId::from_raw(1), 1, 1);
    let drawn = |row: &QuickRow| QuickRow::MAIN.contains(row) || QuickRow::GENERAL.contains(row);
    let labels = QuickRow::ALL
        .iter()
        .map(|row| match drawn(row) {
            true => [false, true].map(|lit| up(r, quick_label_face(*row, lit))),
            false => [none; 2],
        })
        .collect();
    let values = QuickValue::ALL
        .iter()
        .map(|v| [false, true].map(|lit| up(r, quick_value_face(v.text(), lit))))
        .collect();
    let mut legend = |light| {
        quick_legend_faces(footer_ink(light)).map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    };
    let [legend, legend_light] = [legend(false), legend(true)];
    a.set_quick_menu_faces(QuickMenuFaces {
        labels,
        label_cuts: QuickRow::ALL.iter().map(|row| quick_label_cuts(*row)).collect(),
        pointer: up(r, quick_pointer_face()),
        values,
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

/// The faces of the shelf's words, as the frontend makes them.
fn dress_words(a: &mut App, r: &mut Raster) {
    let reason = a.reason_text().map(|text| up(r, reason_face(&text)));
    a.set_shelf_reason_face(reason);
    a.clear_shelf_title();
    if let Some(text) = a.title_text() {
        let face = if reason.is_some() { title_over_reason_face(&text) } else { title_line_face(&text) };
        let (tex, w, h) = up(r, face);
        a.set_shelf_title_face(tex, w, h);
    }
    if let Some(text) = a.slot_text() {
        let (tex, w, h) = up(r, title_line_face(&text));
        a.set_shelf_platform_face(tex, w, h);
    }
}

/// The shelf says its name before the game's words.
fn let_the_name_go(a: &mut App, r: &mut Raster) {
    for _ in 0..5 {
        dress_words(a, r);
        (0..60).for_each(|_| a.update(1.0 / 60.0));
    }
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let style = if pixel { "pixel" } else { "normal" };
    let tongue = if lang == Lang::Fr { "fr" } else { "en" };
    let what = format!("{style}-{tongue}-{}", panel.0);
    let d = tmp_root_with_carts(&GAMES);
    common::write_gb_cart(&d, LONG, "QUEST");
    std::fs::create_dir_all(d.path().join("Games/GG")).unwrap();
    std::fs::write(d.path().join("Games/GG/Quest.gg"), [0u8; 0x8000]).unwrap();
    let line = |(secs, days, game): (u64, i64, &str)| format!("{secs} {} {game}\n", CLOCK_IS_SET - days * 86_400);
    std::fs::write(d.path().join("Config/played.txt"), PLAYED.map(line).concat()).unwrap();
    let line = |(days, game): (Option<i64>, &str)| format!("{} {game}\n", days.map_or(0, |n| CLOCK_IS_SET - n * 86_400));
    std::fs::write(d.path().join("Config/added.txt"), ADDED.map(line).concat() + BEFORE).unwrap();
    let state = SlotState {
        clock_set: true,
        show_titles: true,
        pixel_ui: pixel,
        language: if lang == Lang::Fr { Language::French } else { Language::English },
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
        dress_words(a, r);
        let mut top = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(r, &out, size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            top.extend(px);
        }
        top
    };

    while a.selected_stem() != Some("Golden Sun") {
        common::through(&mut a, Btn::Right);
    }
    let_the_name_go(&mut a, &mut r);
    let mut seen = vec![shot(&mut a, &mut r, "1-shelf-by-name")];
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::SortBy] {
        common::reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        if row == QuickRow::General {
            press(&mut a, Btn::A);
        }
    }
    for name in ["2-row-name", "3-row-last-played", "4-row-play-time", "4b-row-recently-added"] {
        seen.push(shot(&mut a, &mut r, name));
        press(&mut a, Btn::Right);
    }
    press(&mut a, Btn::Right);
    // Out of the page, then out of the menu.
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    assert!(a.quick_menu().is_none());
    assert_eq!(a.selected_stem(), Some("Golden Sun"));
    seen.push(shot(&mut a, &mut r, "5-shelf-by-last-played"));
    while a.selected_stem() != Some(LONG) {
        common::through(&mut a, Btn::Right);
    }
    seen.push(shot(&mut a, &mut r, "6-long-title"));
    while a.selected_stem() != Some("Fusion") {
        common::through(&mut a, Btn::Right);
    }
    seen.push(shot(&mut a, &mut r, "7-never-played"));
    for (shelf, name) in [("Game Boy", "8-long-title-game-boy"), ("Game Gear", "9-game-gear")] {
        for _ in 0..12 {
            if a.shelf_platform_name() != Some(shelf) {
                common::through(&mut a, Btn::R1);
            }
        }
        assert_eq!(a.shelf_platform_name(), Some(shelf));
        let_the_name_go(&mut a, &mut r);
        seen.push(shot(&mut a, &mut r, name));
    }
    drop(a);
    for (show_titles, shelf_sort, games) in [
        (false, ShelfSort::PlayTime, &[("Emerald", "10-titles-hidden-play-time")][..]),
        (
            true,
            ShelfSort::Added,
            &[
                ("Golden Sun", "11-added-today"),
                (LONG, "12-added-date-unknown"),
                ("Emerald", "13-added-long-ago"),
                ("Fusion", "14-already-on-the-card"),
            ],
        ),
    ] {
        write_slot_state(d.path(), &SlotState { show_titles, shelf_sort, ..state.clone() }).unwrap();
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.set_two_panels(panel.0 == 1024);
        a.set_panel(panel);
        set_pixel(pixel);
        set_lang(lang);
        dress(&mut a, &mut r, size, pixel);
        for (stem, name) in games {
            while a.selected_stem() != Some(stem) {
                common::through(&mut a, Btn::Right);
            }
            let_the_name_go(&mut a, &mut r);
            seen.push(shot(&mut a, &mut r, name));
        }
    }
    for (i, one) in seen.iter().enumerate() {
        assert!(!seen[..i].contains(one), "{what}: screen {i} looks like one before it");
    }
}

#[test]
fn the_row_and_the_shelf_are_drawn_on_each_value() {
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
