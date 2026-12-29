// Pixel mode is one switch for the whole process: every test here holds the lock, so one
// drawing in pixel mode never reaches another.
use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_ui::text::set_pixel;
use slot_ui::{
    draw_shelf_header, shelf_header_face, shelf_header_name, shelf_header_rect, Canvas, Draw, TexId,
    UndoFace,
};

static TYPE: Mutex<()> = Mutex::new(());

fn classic() -> MutexGuard<'static, ()> {
    let guard = TYPE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(false);
    guard
}

const WIDE: f32 = 720.0;
/// The ground the name sits in: the frame's 40 rows less its three bottom layers.
const GROUND: u32 = 34;

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

/// The columns holding the name's white ink, from `from`.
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
fn the_name_sits_in_the_middle() {
    let _g = classic();
    let f = shelf_header_face("Kirby", WIDE);
    let (first, last) = ink_columns(&f, 0);
    let (left, right) = (first as i32, (f.w - last) as i32);
    assert!((32..=34).contains(&left), "the pad on the left: {left}");
    assert!((left - right).abs() <= 1, "off centre: {left} left, {right} right");
}

#[test]
fn the_name_s_capitals_sit_in_the_middle_of_the_ground_22_tall_and_20_in_pixel_mode() {
    let guard = classic();
    let plain = shelf_header_face("KIRBY", WIDE);
    set_pixel(true);
    let pixel = shelf_header_face("KIRBY", WIDE);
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
        let f = shelf_header_face("Terminés", WIDE);
        let (top, bottom) = ink_rows(&f, 0);
        assert!(top <= 1, "the accent is not at the top edge (pixel {pixel}): {top}");
        assert_eq!(bottom, ink_rows(&shelf_header_face("Termines", WIDE), 0).1);
    }
    set_pixel(false);
    drop(guard);
}

#[test]
// In pixel mode, where every edge is hard and a pixel is all ink or none.
fn the_name_has_a_black_shadow_two_down_and_right() {
    let guard = classic();
    set_pixel(true);
    let f = shelf_header_face("KIRBY", WIDE);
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
fn in_pixel_mode_a_name_that_has_the_room_keeps_the_largest_letters() {
    let guard = classic();
    set_pixel(true);
    let mut small = Vec::new();
    for name in ["Final Fantasy", "The Legend of Zelda", "Mario", "Game Boy Advance", "Étagère du soir"] {
        for cw in [640.0, 720.0] {
            // The largest capitals end on row 27; the next size's, 16 px tall, on row 24.
            if letter_rows(&shelf_header_face(name, cw), 33).1 != 28 {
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
    let f = shelf_header_face("Kirby", WIDE);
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
            let f = shelf_header_face(long, cw);
            assert!(f.w as f32 <= cw - 32.0, "{} wide on {cw} (pixel {pixel})", f.w);
            let shown = shelf_header_name(long, cw);
            assert!(shown.ends_with('\u{2026}'), "cut without an ellipsis: {shown}");
        }
    }
    set_pixel(false);
    drop(guard);
}

#[test]
fn the_header_is_centred_on_every_canvas_hanging_from_the_top_edge() {
    let _g = classic();
    let f = shelf_header_face("Final Fantasy", 640.0);
    for (cw, ch) in [(720.0, 480.0), (640.0, 480.0), (800.0, 600.0)] {
        let canvas = Canvas { w: cw, h: ch };
        let [x, y, w, h] = shelf_header_rect(canvas, f.w, f.h);
        assert_eq!((y, h), (0.0, 40.0), "on {cw}x{ch}");
        assert!((x - (cw - w) / 2.0).abs() <= 0.5, "off centre on {cw}x{ch}");
        assert_eq!(x, x.round(), "between pixels on {cw}x{ch}");
        let mut out = Vec::new();
        draw_shelf_header(canvas, Some((TexId::from_raw(3), f.w, f.h)), 1.0, &mut out);
        assert!(matches!(out[..], [Draw::Tex { y: 0.0, alpha, .. }] if alpha == 1.0));
    }
    let mut out = Vec::new();
    draw_shelf_header(Canvas { w: 720.0, h: 480.0 }, None, 1.0, &mut out);
    assert!(out.is_empty());
    // Dimmed with the row under the core picker.
    draw_shelf_header(Canvas { w: 720.0, h: 480.0 }, Some((TexId::from_raw(3), 9, 9)), 0.25, &mut out);
    assert!(matches!(out[..], [Draw::Tex { alpha, .. }] if alpha == 0.25));
}

#[test]
fn pixel_mode_keeps_the_frame_and_its_geometry() {
    let guard = classic();
    let plain = shelf_header_face("Final Fantasy", WIDE);
    set_pixel(true);
    let pixel = shelf_header_face("Final Fantasy", WIDE);
    set_pixel(false);
    drop(guard);
    assert_eq!(pixel.h, plain.h);
    // Pad, the name in the titles' letters, pad.
    let name = slot_ui::lettering::advance_px(slot_ui::lettering::Size::T3X2, "FINAL FANTASY");
    assert_eq!(pixel.w, 33 + name + 33);
    for (x, y) in [(0, 0), (4, 0), (10, 34), (10, 38), (10, 0)] {
        assert_eq!(px(&pixel, x, y), px(&plain, x, y), "the frame changed at {x},{y}");
    }
    // Only its gold is another: the finished check's, in shade along the bottom.
    assert_eq!(px(&pixel, 2, 0)[..3], slot_ui::CHECK_INK);
    assert_eq!(px(&pixel, 10, 36)[..3], slot_ui::CHECK_SHADE);
    let (first, _) = ink_columns(&pixel, 0);
    assert!(first >= 33);
}
