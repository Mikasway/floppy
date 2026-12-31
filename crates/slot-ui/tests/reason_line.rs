//! The small line under a game's title, measured by its ink. On its own: the style is the process's.

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_ui::{
    draw_slot_title, draw_title_over_gauge, draw_title_over_reason, reason_face, title_line_face, title_over_reason_face, words_foot,
    words_over_games, Canvas, Draw, Printed, TexId, UndoFace,
};

/// Where the shelf's name ends.
const NAME_FOOT: f32 = 46.0;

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
    words_over_games(canvas, &mut out);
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
fn the_title_and_the_reason_hold_between_the_shelf_s_name_and_the_cart() {
    let _turn = turn();
    for w in [640.0, 720.0] {
        let canvas = Canvas { w, h: 480.0 };
        for title in TITLES {
            for reason in REASONS {
                let what = format!("{title} / {reason}, {w}");
                let at = stood(canvas, Some(title), reason, ink);
                let [t, r] = at[..] else {
                    panic!("{what}: {} faces drawn", at.len());
                };
                assert!(r[3] < words_foot(canvas) + 8.0, "{what}: on the game, {r:?}");
                let bare = stood(canvas, Some(title), reason, letters);
                // One pixel of the font is 2: a cedilla may come down to the height of an accent.
                assert!(bare[0][3] <= bare[1][2] + 2.0, "{what}: the title is on the reason, {bare:?}");
                assert!(t[2] >= NAME_FOOT, "{what}: on the shelf's name, {t:?}");
                for one in [t, r] {
                    assert!(one[0] >= 20.0 && one[1] <= w - 20.0, "{what}: too wide, {one:?}");
                    let off = (one[0] + one[1] - w) / 2.0;
                    assert!(off.abs() <= 1.0, "{what}: {off} off the centre");
                }
            }
        }
    }

}

/// The largest title, on two lines, over the gauge or alone.
#[test]
fn a_long_title_stays_under_the_shelf_s_name() {
    let _turn = turn();
    let face = title_line_face(LONG);
    let printed = Printed::new(TexId::from_raw(1), face.w);
    for size in [(640, 480), (720, 480), (720, 720)] {
        let canvas = Canvas::of(size);
        let mut out = Vec::new();
        draw_title_over_gauge(canvas, printed, face.h, 1.0, &mut out);
        draw_slot_title(canvas, printed, face.h, 1.0, &mut out);
        words_over_games(canvas, &mut out);
        for (d, what) in out.iter().zip(["over the gauge", "alone"]) {
            let Draw::Tex { y, .. } = *d else { panic!("{d:?}") };
            let top = y + ink(&face)[2] as f32;
            assert!(top >= NAME_FOOT, "{what} at {size:?}: {top}");
        }
    }
}

#[test]
fn the_reason_stands_at_the_same_place_without_a_title() {
    let _turn = turn();

    let canvas = Canvas { w: 640.0, h: 480.0 };
    let with = stood(canvas, Some("Zelda"), "Joué hier", ink);
    assert_eq!(with.len(), 2);
    assert_eq!(stood(canvas, None, "Joué hier", ink), with[1..]);

}

#[test]
fn the_reason_is_smaller_than_the_title() {
    let _turn = turn();

    let tall = |f: UndoFace| ink(&f)[3] - ink(&f)[2];
    assert!(tall(reason_face("HIER")) + 4 <= tall(title_over_reason_face("HIER")));
    // One line of title is the same picture as without a reason.
    assert_eq!(title_over_reason_face("Zelda").rgba, title_line_face("Zelda").rgba);

}

#[test]
fn no_word_of_a_long_pixel_title_is_lost() {
    let _turn = turn();

    let (over, alone) = (title_over_reason_face(LONG), title_line_face(LONG));

    assert!(over.h < alone.h, "two lines take as much room over the reason");
    assert!(ink(&over)[1] - ink(&over)[0] > 300, "it does not hold both lines");
}
