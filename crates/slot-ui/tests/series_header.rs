// Pixel mode is one switch for the whole process: every test here holds the lock, so one
// drawing in pixel mode never reaches another.
use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_ui::text::set_pixel;
use slot_ui::{
    check_face, draw_series_header, emblem_pixels, series_emblem, series_header_face, series_header_name,
    series_header_rect, Canvas, Draw, Emblem, TexId, UndoFace, HEADER_H,
};

static TYPE: Mutex<()> = Mutex::new(());

fn classic() -> MutexGuard<'static, ()> {
    let guard = TYPE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(false);
    guard
}

const WIDE: f32 = 720.0;
/// The ground the name and the emblem sit in: the frame's 40 rows less its three bottom layers.
const GROUND: u32 = 34;

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

/// The columns holding the name's white ink, from `from` (past the emblem, whose highlights
/// may be white too).
fn ink_columns(f: &UndoFace, from: u32) -> (u32, u32) {
    let white = |x: u32| (0..f.h).any(|y| px(f, x, y)[..3].iter().all(|c| *c > 0xe0));
    let first = (from..f.w).find(|x| white(*x)).expect("the name has ink");
    let last = (0..f.w).rev().find(|x| white(*x)).unwrap();
    (first, last + 1)
}

/// The rows holding the name's white ink: top, bottom (exclusive).
fn ink_rows(f: &UndoFace, from: u32) -> (u32, u32) {
    let white = |y: u32| (from..f.w).any(|x| px(f, x, y)[..3].iter().all(|c| *c > 0xe0));
    let top = (0..f.h).find(|y| white(*y)).expect("the name has ink");
    (top, (0..f.h).rev().find(|y| white(*y)).unwrap() + 1)
}

/// The same in pixel mode, whose letters go from white at the top to a light grey at the foot.
fn letter_rows(f: &UndoFace, from: u32) -> (u32, u32) {
    let light = |y: u32| (from..f.w).any(|x| px(f, x, y)[..3].iter().all(|c| *c > 0xb0));
    let top = (0..f.h).find(|y| light(*y)).expect("the name has ink");
    (top, (0..f.h).rev().find(|y| light(*y)).unwrap() + 1)
}

#[test]
fn six_series_and_finished_have_an_emblem_the_rest_none() {
    let _g = classic();
    for (series, emblem) in [
        ("Final Fantasy", Emblem::FinalFantasy),
        ("Castlevania", Emblem::Castlevania),
        ("The Legend of Zelda", Emblem::Zelda),
        ("Mario", Emblem::Mario),
        ("Pokémon", Emblem::Pokemon),
        ("Mega Man", Emblem::MegaMan),
    ] {
        assert_eq!(series_emblem(series), Some(emblem), "{series}");
    }
    for series in ["Kirby", "Golden Sun", "Mana", "Wario", ""] {
        assert_eq!(series_emblem(series), None, "{series}");
    }
}

#[test]
fn the_emblems_keep_their_own_size() {
    let _g = classic();
    for (emblem, w, h) in [
        (Emblem::FinalFantasy, 22, 28),
        (Emblem::Castlevania, 34, 20),
        (Emblem::Zelda, 18, 28),
        (Emblem::Mario, 28, 28),
        (Emblem::Pokemon, 28, 28),
        (Emblem::MegaMan, 28, 24),
        (Emblem::Finished, 28, 22),
    ] {
        let (_, ew, eh) = emblem_pixels(emblem).expect("the emblem decodes");
        assert_eq!((ew, eh), (w, h), "{emblem:?}");
    }
}

#[test]
fn with_an_emblem_the_frame_holds_pad_emblem_gap_name_pad() {
    let _g = classic();
    let f = series_header_face("Final Fantasy", Some(Emblem::FinalFantasy), WIDE);
    assert_eq!(f.h, HEADER_H);
    // The emblem: from x 33, in the middle of the ground (28 tall: rows 3 to 30).
    let (rgba, ew, eh) = emblem_pixels(Emblem::FinalFantasy).unwrap();
    let opaque = (0..eh)
        .flat_map(|y| (0..ew).map(move |x| (x, y)))
        .find(|(x, y)| rgba[((y * ew + x) * 4 + 3) as usize] == 0xff)
        .unwrap();
    let (x, y) = (33 + opaque.0, (GROUND - eh) / 2 + opaque.1);
    let i = ((opaque.1 * ew + opaque.0) * 4) as usize;
    assert_eq!(px(&f, x, y)[..3], rgba[i..i + 3], "the emblem is not where it goes");
    // 14 from the emblem to the name, and as much ground after the name as before the emblem.
    let (first, last) = ink_columns(&f, 33 + 22);
    assert!((68..=70).contains(&first), "the name starts at {first}");
    assert!((32..=34).contains(&(f.w - last)), "{} after the name, 33 before the emblem", f.w - last);
}

#[test]
fn without_an_emblem_the_name_sits_alone_in_the_middle() {
    let _g = classic();
    let f = series_header_face("Kirby", None, WIDE);
    let (first, last) = ink_columns(&f, 0);
    let (left, right) = (first as i32, (f.w - last) as i32);
    assert!((32..=34).contains(&left), "a hole was kept for an emblem: {left}");
    assert!((left - right).abs() <= 1, "off centre: {left} left, {right} right");
}

#[test]
fn the_name_s_capitals_sit_in_the_middle_of_the_ground_22_tall_and_20_in_pixel_mode() {
    let guard = classic();
    let plain = series_header_face("KIRBY", None, WIDE);
    set_pixel(true);
    let pixel = series_header_face("KIRBY", None, WIDE);
    set_pixel(false);
    drop(guard);
    let (top, bottom) = ink_rows(&plain, 0);
    assert!((22..=23).contains(&(bottom - top)), "label capitals {} tall", bottom - top);
    let (above, below) = (top as i32, (GROUND - bottom) as i32);
    assert!((above - below).abs() <= 1, "{above} above, {below} below");
    // One row under the middle: an accent and its free row take the eight above.
    assert_eq!(letter_rows(&pixel, 0), (8, 28), "pixel capitals rows 8 to 27");
    // The shadow, 2 down, stays in the ground: to row 29 in pixel mode (inside its cut corners).
    let black_row = |y: u32| (8..pixel.w - 8).any(|x| px(&pixel, x, y)[..3] == [0, 0, 0]);
    assert!(black_row(29) && !(30..GROUND).any(black_row), "the pixel shadow is not rows to 29");
}

#[test]
fn an_accent_runs_up_to_the_top_edge_the_capitals_kept_in_the_middle() {
    let guard = classic();
    for pixel in [false, true] {
        set_pixel(pixel);
        let f = series_header_face("Terminés", None, WIDE);
        let (top, bottom) = ink_rows(&f, 0);
        assert!(top <= 1, "the accent is not at the top edge (pixel {pixel}): {top}");
        assert_eq!(bottom, ink_rows(&series_header_face("Termines", None, WIDE), 0).1);
    }
    set_pixel(false);
    drop(guard);
}

#[test]
// In pixel mode, where every edge is hard and a pixel is all ink or none.
fn the_name_has_a_black_shadow_two_down_and_right() {
    let guard = classic();
    set_pixel(true);
    let f = series_header_face("KIRBY", None, WIDE);
    set_pixel(false);
    drop(guard);
    let white = |x: u32, y: u32| px(&f, x, y)[..3].iter().all(|c| *c > 0xe0);
    let shadowed = (0..f.h - 2)
        .flat_map(|y| (0..f.w - 2).map(move |x| (x, y)))
        .filter(|&(x, y)| px(&f, x, y) == [0xff, 0xff, 0xff, 0xff] && !white(x + 2, y + 2))
        .all(|(x, y)| px(&f, x + 2, y + 2)[..3] == [0, 0, 0]);
    assert!(shadowed, "a white pixel has no black shadow two down and right");
}

#[test]
fn in_pixel_mode_every_name_with_an_emblem_keeps_the_largest_letters() {
    let guard = classic();
    set_pixel(true);
    let names = [
        ("Final Fantasy", Emblem::FinalFantasy),
        ("Castlevania", Emblem::Castlevania),
        ("The Legend of Zelda", Emblem::Zelda),
        ("Mario", Emblem::Mario),
        ("Pokémon", Emblem::Pokemon),
        ("Mega Man", Emblem::MegaMan),
        ("Completed", Emblem::Finished),
        ("Terminés", Emblem::Finished),
    ];
    let mut small = Vec::new();
    for (name, emblem) in names {
        for cw in [640.0, 720.0] {
            // The largest capitals end on row 27; the next size's, 16 px tall, on row 24.
            let f = series_header_face(name, Some(emblem), cw);
            if letter_rows(&f, 33 + emblem_pixels(emblem).unwrap().1).1 != 28 {
                small.push(format!("{name} on {cw}"));
            }
        }
    }
    set_pixel(false);
    drop(guard);
    assert!(small.is_empty(), "dropped to a smaller size: {small:?}");
}

#[test]
fn the_frame_hangs_from_the_top_rim_gold_fillet_ground_its_bottom_corners_cut() {
    let _g = classic();
    let f = series_header_face("Kirby", None, WIDE);
    let (w, h) = (f.w, f.h);
    assert_eq!(h, 40);
    // No top side: the sides and the ground run up to the top edge.
    assert_eq!(px(&f, 0, 0), [0, 0, 0, 0xff], "rim, left side, at the top edge");
    assert_eq!(px(&f, 2, 0), [0xf0, 0xc8, 0x50, 0xff], "gold, left side, at the top edge");
    assert_eq!(px(&f, 4, 0), [0, 0, 0, 0xff], "fillet, left side, at the top edge");
    assert_eq!(px(&f, 10, 0), [0x1a, 0x1a, 0x1d, 0xff], "ground at the top edge");
    assert_eq!(px(&f, w - 1, 0), [0, 0, 0, 0xff], "rim, right side");
    // Down from the ground: ground to row 33, fillet 2, gold in shade 2, rim 2.
    assert_eq!(px(&f, 10, 33), [0x1a, 0x1a, 0x1d, 0xff], "ground");
    for (y, c, what) in [
        (34, [0, 0, 0], "fillet"),
        (35, [0, 0, 0], "fillet"),
        (36, [0xb0, 0x7a, 0x20], "gold in shade"),
        (37, [0xb0, 0x7a, 0x20], "gold in shade"),
        (38, [0, 0, 0], "rim"),
        (39, [0, 0, 0], "rim"),
    ] {
        assert_eq!(px(&f, 10, y)[..3], c, "{what} at row {y}");
    }
    // The bottom corners cut, the top ones off the screen.
    assert_eq!(px(&f, 0, h - 1)[3], 0, "the bottom corner is not cut");
    assert_eq!(px(&f, 1, h - 2)[3], 0, "the bottom corner is not cut");
}

#[test]
fn a_name_too_long_for_the_canvas_is_cut_with_an_ellipsis_never_wider_than_the_room() {
    let guard = classic();
    let long = "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";
    for pixel in [false, true] {
        set_pixel(pixel);
        for cw in [640.0, 720.0] {
            let f = series_header_face(long, Some(Emblem::FinalFantasy), cw);
            assert!(f.w as f32 <= cw - 32.0, "{} wide on {cw} (pixel {pixel})", f.w);
            let shown = series_header_name(long, Some(Emblem::FinalFantasy), cw);
            assert!(shown.ends_with('\u{2026}'), "cut without an ellipsis: {shown}");
        }
    }
    set_pixel(false);
    drop(guard);
}

#[test]
fn every_series_name_and_completed_fits_whole_on_640_and_720() {
    let guard = classic();
    let table = include_str!("../../slot-store/data/series.txt");
    let mut names: Vec<&str> = table
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(name, _)| name.trim()))
        .filter(|name| !name.is_empty())
        .collect();
    names.extend(["Completed", "Terminés"]);
    let mut cut = Vec::new();
    for pixel in [false, true] {
        set_pixel(pixel);
        for name in &names {
            let emblem = match *name {
                "Completed" | "Terminés" => Some(Emblem::Finished),
                n => series_emblem(n),
            };
            for cw in [640.0, 720.0] {
                if series_header_name(name, emblem, cw).ends_with('\u{2026}') {
                    cut.push(format!("{name} on {cw} (pixel {pixel})"));
                }
            }
        }
    }
    set_pixel(false);
    drop(guard);
    assert!(names.len() >= 98, "{} names read", names.len());
    assert!(cut.is_empty(), "cut: {cut:?}");
}

#[test]
fn the_header_is_centred_on_every_canvas_hanging_from_the_top_edge() {
    let _g = classic();
    let f = series_header_face("Final Fantasy", Some(Emblem::FinalFantasy), 640.0);
    for (cw, ch) in [(720.0, 480.0), (640.0, 480.0), (800.0, 600.0)] {
        let canvas = Canvas { w: cw, h: ch };
        let [x, y, w, h] = series_header_rect(canvas, f.w, f.h);
        assert_eq!((y, h), (0.0, 40.0), "on {cw}x{ch}");
        assert!((x - (cw - w) / 2.0).abs() <= 0.5, "off centre on {cw}x{ch}");
        assert_eq!(x, x.round(), "between pixels on {cw}x{ch}");
        let mut out = Vec::new();
        draw_series_header(canvas, Some((TexId::from_raw(3), f.w, f.h)), 1.0, &mut out);
        assert!(matches!(out[..], [Draw::Tex { y: 0.0, alpha, .. }] if alpha == 1.0));
    }
    let mut out = Vec::new();
    draw_series_header(Canvas { w: 720.0, h: 480.0 }, None, 1.0, &mut out);
    assert!(out.is_empty());
    // Dimmed with the row under the core picker.
    draw_series_header(Canvas { w: 720.0, h: 480.0 }, Some((TexId::from_raw(3), 9, 9)), 0.25, &mut out);
    assert!(matches!(out[..], [Draw::Tex { alpha, .. }] if alpha == 0.25));
}

#[test]
fn pixel_mode_keeps_the_frame_and_its_geometry() {
    let guard = classic();
    let plain = series_header_face("Final Fantasy", Some(Emblem::FinalFantasy), WIDE);
    set_pixel(true);
    let pixel = series_header_face("Final Fantasy", Some(Emblem::FinalFantasy), WIDE);
    set_pixel(false);
    drop(guard);
    assert_eq!(pixel.h, plain.h);
    // Pad, emblem, gap, the name in the titles' letters, pad.
    let name = slot_ui::lettering::advance_px(slot_ui::lettering::Size::T3X2, "FINAL FANTASY");
    assert_eq!(pixel.w, 33 + 22 + 14 + name + 33);
    for (x, y) in [(0, 0), (4, 0), (10, 34), (10, 38), (10, 0)] {
        assert_eq!(px(&pixel, x, y), px(&plain, x, y), "the frame changed at {x},{y}");
    }
    // Only its gold is another: the finished check's, in shade along the bottom.
    assert_eq!(px(&pixel, 2, 0)[..3], slot_ui::CHECK_INK);
    assert_eq!(px(&pixel, 10, 36)[..3], slot_ui::CHECK_SHADE);
    let (first, _) = ink_columns(&pixel, 33 + 22);
    assert!(first >= 33 + 22 + 14);
}

#[test]
fn the_finished_check_is_in_the_gold_of_a_finished_games_check() {
    let _g = classic();
    let check = check_face(1);
    let gold: std::collections::HashSet<[u8; 3]> =
        check.rgba.chunks(4).filter(|p| p[3] == 255).map(|p| [p[0], p[1], p[2]]).collect();
    let (rgba, w, h) = emblem_pixels(Emblem::Finished).unwrap();
    assert_eq!((w, h), (28, 22));
    let colours: std::collections::HashSet<[u8; 3]> =
        rgba.chunks(4).filter(|p| p[3] == 255).map(|p| [p[0], p[1], p[2]]).collect();
    assert_eq!(colours, gold, "not the check's gold and rim, every one of them");
    // The header carries it: its gold, not the old green.
    let f = series_header_face("Completed", Some(Emblem::Finished), WIDE);
    let green = (0..f.h).any(|y| (0..f.w).any(|x| px(&f, x, y)[..3] == [106, 224, 106]));
    assert!(!green, "still green");
    assert!((0..f.h).any(|y| (0..f.w).any(|x| px(&f, x, y)[..3] == [0xff, 0xd2, 0x3f])));
}
