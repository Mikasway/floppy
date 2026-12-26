//! The small line under a game's title, measured by its ink. On its own: the style is the process's.

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_store::Platform;
use slot_ui::text::set_pixel;
use slot_ui::{
    band_y, cart_box, draw_title_over_reason, foot_y, reason_face, title_line_face, title_over_reason_face,
    Canvas, Draw, Printed, TexId, UndoFace,
};

const LONG: &str = "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two";
/// Accents over the reason's capitals, a cedilla under the title's.
const TITLES: [&str; 3] = ["Zelda", "Garçon Ç", LONG];
const REASONS: [&str; 5] = [
    "Joué hier",
    "Déjà joué",
    "Moins d'une minute de jeu",
    "Joué le 30 septembre 2026",
    "Played September 30, 2026",
];

fn turn() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Its rows and columns with something in them: left, right, top, bottom, the right and the bottom
/// past the end.
fn ink(f: &UndoFace) -> [i32; 4] {
    bounds(f, |px| px[3] > 0)
}

/// [`ink`] of the letters alone, without their dark edge or shadow.
fn letters(f: &UndoFace) -> [i32; 4] {
    bounds(f, |px| px[3] > 128 && px[0] > 100)
}

fn bounds(f: &UndoFace, holds: impl Fn(&[u8]) -> bool) -> [i32; 4] {
    let mut b = [i32::MAX, 0, i32::MAX, 0];
    for y in 0..f.h as i32 {
        for x in 0..f.w as i32 {
            let at = ((y * f.w as i32 + x) * 4) as usize;
            if holds(&f.rgba[at..at + 4]) {
                b = [b[0].min(x), b[1].max(x + 1), b[2].min(y), b[3].max(y + 1)];
            }
        }
    }
    b
}

/// Where the ink of the title and of the reason stands on the screen, the reason last.
fn stood(canvas: Canvas, title: Option<&str>, reason: &str, of: fn(&UndoFace) -> [i32; 4]) -> Vec<[f32; 4]> {
    let title = title.map(title_over_reason_face);
    let reason = reason_face(reason);
    let on = |id, f: &UndoFace| (Printed::new(TexId::from_raw(id), f.w), f.h);
    let mut out = Vec::new();
    draw_title_over_reason(canvas, title.as_ref().map(|t| on(1, t)), on(2, &reason), 1.0, &mut out);
    out.iter()
        .map(|d| {
            let Draw::Tex { x, y, w, h, tex, .. } = *d else {
                panic!("{d:?}");
            };
            let face = match tex == TexId::from_raw(1) {
                true => title.as_ref().unwrap(),
                false => &reason,
            };
            assert_eq!((w, h), (face.w as f32, face.h as f32), "a face was stretched");
            let [l, r, t, b] = of(face).map(|v| v as f32);
            [x + l, x + r, y + t, y + b]
        })
        .collect()
}

#[test]
fn the_title_and_the_reason_hold_between_the_cart_and_the_bar() {
    let _turn = turn();
    for pixel in [false, true] {
        set_pixel(pixel);
        for w in [640.0, 720.0] {
            let canvas = Canvas { w, h: 480.0 };
            // The Game Boy's cart is the tallest the title clears today, but for its two lines.
            let foot = foot_y(canvas, cart_box(Platform::Gb).1 as f32);
            for title in TITLES {
                for reason in REASONS {
                    let what = format!("{title} / {reason}, pixel {pixel}, {w}");
                    let at = stood(canvas, Some(title), reason, ink);
                    let [t, r] = at[..] else {
                        panic!("{what}: {} faces drawn", at.len());
                    };
                    assert!(r[3] <= band_y(canvas), "{what}: on the bar, {r:?}");
                    let bare = stood(canvas, Some(title), reason, letters);
                    // One pixel of the font is 2: a cedilla may come down to the height of an accent.
                    assert!(bare[0][3] <= bare[1][2] + 2.0, "{what}: the title is on the reason, {bare:?}");
                    let two = pixel && title == LONG;
                    let over = if two { 9.0 } else { 0.0 };
                    assert!(t[2] >= foot - over - 1.0, "{what}: on the cart, {t:?}, foot {foot}");
                    for one in [t, r] {
                        assert!(one[0] >= 20.0 && one[1] <= w - 20.0, "{what}: too wide, {one:?}");
                        let off = (one[0] + one[1] - w) / 2.0;
                        assert!(off.abs() <= 1.0, "{what}: {off} off the centre");
                    }
                }
            }
        }
    }
    set_pixel(false);
}

#[test]
fn the_reason_stands_at_the_same_place_without_a_title() {
    let _turn = turn();
    for pixel in [false, true] {
        set_pixel(pixel);
        let canvas = Canvas { w: 640.0, h: 480.0 };
        let with = stood(canvas, Some("Zelda"), "Joué hier", ink);
        assert_eq!(with.len(), 2);
        assert_eq!(stood(canvas, None, "Joué hier", ink), with[1..]);
    }
    set_pixel(false);
}

#[test]
fn the_reason_is_smaller_than_the_title() {
    let _turn = turn();
    for pixel in [false, true] {
        set_pixel(pixel);
        let tall = |f: UndoFace| ink(&f)[3] - ink(&f)[2];
        assert!(tall(reason_face("HIER")) + 4 <= tall(title_over_reason_face("HIER")), "pixel {pixel}");
        // One line of title is the same picture as without a reason.
        assert_eq!(title_over_reason_face("Zelda").rgba, title_line_face("Zelda").rgba);
    }
    set_pixel(false);
}

#[test]
fn no_word_of_a_long_pixel_title_is_lost() {
    let _turn = turn();
    set_pixel(true);
    let (over, alone) = (title_over_reason_face(LONG), title_line_face(LONG));
    set_pixel(false);
    assert!(over.h < alone.h, "two lines take as much room over the reason");
    assert!(ink(&over)[1] - ink(&over)[0] > 300, "it does not hold both lines");
}
