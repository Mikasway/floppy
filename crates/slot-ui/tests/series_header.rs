// Pixel mode is one switch for the whole process: every test here holds the lock, so one
// drawing in pixel mode never reaches another.
use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_ui::text::{label_font, line_width, set_pixel};
use slot_ui::{
    draw_series_header, emblem_pixels, series_emblem, series_header_face, series_header_name,
    series_header_rect, Canvas, Draw, Emblem, TexId, UndoFace, HEADER_H,
};

static TYPE: Mutex<()> = Mutex::new(());

fn classic() -> MutexGuard<'static, ()> {
    let guard = TYPE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(false);
    guard
}

const WIDE: f32 = 720.0;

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

/// The name's width at full size: 34 px in the label font, 28 px (twice its own) in the pixel
/// font, two of its pixels between letters.
fn name_width(name: &str) -> u32 {
    let font = label_font().unwrap();
    let upper = name.to_uppercase();
    let w = match slot_ui::text::pixel() {
        true => line_width(font, &upper, 28.0, 4.0),
        false => line_width(font, &upper, 34.0, 3.0),
    };
    w.ceil() as u32
}

/// The rows holding the name's white ink: top, bottom (exclusive).
fn ink_rows(f: &UndoFace, from: u32) -> (u32, u32) {
    let white = |y: u32| (from..f.w).any(|x| px(f, x, y)[..3].iter().all(|c| *c > 0xe0));
    let top = (0..f.h).find(|y| white(*y)).expect("the name has ink");
    (top, (0..f.h).rev().find(|y| white(*y)).unwrap() + 1)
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
        (Emblem::FinalFantasy, 26, 36),
        (Emblem::Castlevania, 34, 20),
        (Emblem::Zelda, 18, 36),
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
    let tw = name_width("Final Fantasy");
    assert_eq!(f.h, HEADER_H);
    assert_eq!(f.w, 30 + 26 + 14 + tw + 30);
    // The emblem: from x 30, in the frame's middle (36 tall: rows 12 to 48).
    let (rgba, ew, eh) = emblem_pixels(Emblem::FinalFantasy).unwrap();
    let opaque = (0..eh)
        .flat_map(|y| (0..ew).map(move |x| (x, y)))
        .find(|(x, y)| rgba[((y * ew + x) * 4 + 3) as usize] == 0xff)
        .unwrap();
    let (x, y) = (30 + opaque.0, (HEADER_H - eh) / 2 + opaque.1);
    let i = ((opaque.1 * ew + opaque.0) * 4) as usize;
    assert_eq!(px(&f, x, y)[..3], rgba[i..i + 3], "the emblem is not where it goes");
    let (first, last) = ink_columns(&f, 30 + 26);
    assert!(first >= 30 + 26 + 14, "the name ran over the emblem at {first}");
    assert!(f.w - last >= 18, "the name ran into the frame's right side");
}

#[test]
fn without_an_emblem_the_name_sits_alone_in_the_middle() {
    let _g = classic();
    let f = series_header_face("Kirby", None, WIDE);
    let tw = name_width("Kirby");
    assert_eq!(f.w, 30 + tw + 30, "a hole was kept for an emblem");
    let (first, last) = ink_columns(&f, 0);
    let (left, right) = (first as i32, (f.w - last) as i32);
    assert!((left - right).abs() <= 2, "off centre: {left} left, {right} right");
}

#[test]
fn the_name_s_capitals_are_24_tall_in_the_frame_s_middle_and_20_in_pixel_mode() {
    let guard = classic();
    let plain = series_header_face("KIRBY", None, WIDE);
    set_pixel(true);
    let pixel = series_header_face("KIRBY", None, WIDE);
    set_pixel(false);
    drop(guard);
    for (f, tall) in [(&plain, 23..=25), (&pixel, 20..=20)] {
        let (top, bottom) = ink_rows(f, 0);
        assert!(tall.contains(&(bottom - top)), "capitals {} tall", bottom - top);
        let (above, below) = (top as i32, (f.h - bottom) as i32);
        assert!((above - below).abs() <= 1, "{above} above, {below} below");
    }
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
fn in_pixel_mode_every_name_with_an_emblem_keeps_twice_the_font_s_size() {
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
        let ew = emblem_pixels(emblem).unwrap().1;
        for cw in [640.0, 720.0] {
            let f = series_header_face(name, Some(emblem), cw);
            if f.w != 30 + ew + 14 + name_width(name) + 30 {
                small.push(format!("{name} on {cw}"));
            }
        }
    }
    set_pixel(false);
    drop(guard);
    assert!(small.is_empty(), "dropped to 14 px: {small:?}");
}

#[test]
fn the_frame_is_rim_gold_fillet_ground_with_its_corners_cut() {
    let _g = classic();
    let f = series_header_face("Kirby", None, WIDE);
    let h = f.h;
    assert_eq!(px(&f, 0, 0)[3], 0, "the corner is not cut");
    assert_eq!(px(&f, 1, 1)[3], 0, "the corner is not cut");
    assert_eq!(px(&f, 2, 0), [0, 0, 0, 0xff], "rim");
    assert_eq!(px(&f, 10, 1), [0, 0, 0, 0xff], "rim");
    assert_eq!(px(&f, 10, 2), [0xf0, 0xc8, 0x50, 0xff], "gold");
    assert_eq!(px(&f, 10, h - 3), [0xb0, 0x7a, 0x20, 0xff], "gold in shade, below");
    assert_eq!(px(&f, 10, h - 4), [0xb0, 0x7a, 0x20, 0xff], "gold in shade, below");
    assert_eq!(px(&f, 10, 4), [0, 0, 0, 0xff], "fillet");
    assert_eq!(px(&f, 10, h - 5), [0, 0, 0, 0xff], "fillet");
    assert_eq!(px(&f, 10, 6), [0x1a, 0x1a, 0x1d, 0xff], "ground");
    assert_eq!(px(&f, 10, h / 2), [0x1a, 0x1a, 0x1d, 0xff], "ground");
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
fn the_header_is_centred_on_every_canvas_its_middle_46_from_the_top() {
    let _g = classic();
    let f = series_header_face("Final Fantasy", Some(Emblem::FinalFantasy), 640.0);
    for (cw, ch) in [(720.0, 480.0), (640.0, 480.0), (800.0, 600.0)] {
        let canvas = Canvas { w: cw, h: ch };
        let [x, y, w, h] = series_header_rect(canvas, f.w, f.h);
        assert_eq!((y, h), (16.0, 60.0), "on {cw}x{ch}");
        assert!((x - (cw - w) / 2.0).abs() <= 0.5, "off centre on {cw}x{ch}");
        assert_eq!(x, x.round(), "between pixels on {cw}x{ch}");
        let mut out = Vec::new();
        draw_series_header(canvas, Some((TexId::from_raw(3), f.w, f.h)), 1.0, &mut out);
        assert!(matches!(out[..], [Draw::Tex { y: 16.0, alpha, .. }] if alpha == 1.0));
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
    let tw = name_width("Final Fantasy");
    set_pixel(false);
    drop(guard);
    assert_eq!(pixel.h, plain.h);
    assert_eq!(pixel.w, 30 + 26 + 14 + tw + 30);
    assert!((330..=354).contains(&pixel.w), "{} wide, the mockup 342", pixel.w);
    for (x, y) in [(10, 2), (10, pixel.h - 3), (10, 4), (10, 6)] {
        assert_eq!(px(&pixel, x, y), px(&plain, x, y), "the frame changed at {x},{y}");
    }
    let (first, _) = ink_columns(&pixel, 30 + 26);
    assert!(first >= 30 + 26 + 14);
}
