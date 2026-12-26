//! The word of a row that is off: the outline of the grey one, in the same place.

use slot_ui::text::set_pixel;
use slot_ui::{quick_hollow_face, quick_label_face, QuickRow, UndoFace};

const DIM: [u8; 3] = [0x9a, 0x9a, 0xa4];

fn alpha(f: &UndoFace, x: i32, y: i32) -> u8 {
    match x >= 0 && y >= 0 && x < f.w as i32 && y < f.h as i32 {
        true => f.rgba[((y as u32 * f.w + x as u32) * 4 + 3) as usize],
        false => 0,
    }
}

fn dots(f: &UndoFace) -> impl Iterator<Item = (i32, i32)> + '_ {
    (0..f.h as i32).flat_map(|y| (0..f.w as i32).map(move |x| (x, y)))
}

fn ink_box(f: &UndoFace, on: impl Fn(i32, i32) -> bool) -> [i32; 4] {
    dots(f).filter(|&(x, y)| on(x, y)).fold([i32::MAX, i32::MAX, 0, 0], |b, (x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    })
}

/// Of the first letter's upright, halfway up `full`: how thick each of the two lines `hollow`
/// keeps of it is, in dots, and the least ink left between them.
fn upright(full: &UndoFace, hollow: &UndoFace) -> (f32, f32) {
    let [left, top, _, bottom] = ink_box(full, |x, y| alpha(full, x, y) > 0);
    let y = (top + bottom) / 2;
    let line = (left..).take_while(|&x| alpha(full, x, y) > 0);
    let inks: Vec<f32> = line.map(|x| f32::from(alpha(hollow, x, y)) / 255.0).collect();
    let inner = inks[1..inks.len() - 1].iter().copied().fold(1.0, f32::min);
    (inks.iter().sum::<f32>() / 2.0, inner)
}

/// One test for both styles: the style is the process's.
#[test]
fn a_hollow_word_is_the_outline_of_the_grey_one_in_the_same_place() {
    for row in QuickRow::CAN_BE_OFF {
        set_pixel(false);
        let (full, hollow) = (quick_label_face(row, false), quick_hollow_face(row));
        assert_eq!((full.w, full.h), (hollow.w, hollow.h), "{row:?}");
        let inked = |f: &UndoFace| ink_box(f, |x, y| alpha(f, x, y) > 127);
        assert_eq!(inked(&full), inked(&hollow), "{row:?} moved");
        let sum = |f: &UndoFace| dots(f).map(|(x, y)| alpha(f, x, y) as u64).sum::<u64>();
        assert!(sum(&hollow) * 10 < sum(&full) * 9, "{row:?} is not hollow");
        for (x, y) in dots(&full) {
            assert!(alpha(&hollow, x, y) <= alpha(&full, x, y), "{row:?} grew at {x}, {y}");
        }
        // The L of Load: any thinner, the word fades into the game.
        if row == QuickRow::Load {
            let (line, inner) = upright(&full, &hollow);
            assert!((1.3..=1.6).contains(&line), "a straight line is {line} dots thick");
            assert!(inner < 0.4, "{inner} of the ink is left inside");
        }

        set_pixel(true);
        let (full, hollow) = (quick_label_face(row, false), quick_hollow_face(row));
        assert_eq!((full.w, full.h), (hollow.w, hollow.h), "{row:?} pixel");
        // The letters without their shadow, which is the only near-black ink.
        let letter = |x: i32, y: i32| {
            let at = ((y as u32 * full.w + x as u32) * 4) as usize;
            alpha(&full, x, y) > 0 && full.rgba[at] > 0x40
        };
        for (x, y) in dots(&full) {
            let edge = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (x, y) = (x + dx, y + dy);
                    x < 0 || y < 0 || x >= full.w as i32 || y >= full.h as i32 || !letter(x, y)
                })
            });
            let want = letter(x, y) && edge;
            assert_eq!(alpha(&hollow, x, y), if want { 255 } else { 0 }, "{row:?} at {x}, {y}");
            if want {
                let at = ((y as u32 * hollow.w + x as u32) * 4) as usize;
                assert_eq!(hollow.rgba[at..at + 3], DIM, "{row:?} is shaded at {x}, {y}");
            }
        }
        assert!(
            dots(&full).any(|(x, y)| letter(x, y) && alpha(&hollow, x, y) == 0),
            "{row:?} pixel is not hollow"
        );
    }
    set_pixel(false);
}
