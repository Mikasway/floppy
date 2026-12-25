//! The style is the process's: one test, in a file of its own.

use slot_ui::{result_row_face, text, UndoFace, MENU_PAD};

const LONG: &str =
    "Un titre de quatre-vingts lettres, bien trop long pour tenir sur une ligne, encore";

/// The rows of the face that hold ink, and the ink's right edge.
fn ink(f: &UndoFace) -> (Vec<u32>, u32) {
    let lit = |x: u32, y: u32| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0;
    let rows = (0..f.h).filter(|y| (0..f.w).any(|x| lit(x, *y))).collect();
    let right = (0..f.w).rev().find(|x| (0..f.h).any(|y| lit(*x, y)));
    (rows, right.unwrap_or(0) + 1)
}

/// The lightest ink of those rows, among the whole pixels.
fn brightest(f: &UndoFace, rows: std::ops::Range<u32>) -> u8 {
    let row = |y: u32| &f.rgba[(y * f.w * 4) as usize..((y + 1) * f.w * 4) as usize];
    let whole = rows.flat_map(|y| row(y).chunks(4)).filter(|p| p[3] == 255);
    whole.map(|p| p[0]).max().unwrap_or(0)
}

#[test]
fn both_lines_stay_whole_apart_and_in_their_room() {
    for pixel in [false, true] {
        text::set_pixel(pixel);
        for title in ["Zelda", "Ga, j; Qg", LONG] {
            for room in [555.0, 635.0] {
                let face = result_row_face(title, "Super Nintendo \u{b7} Europe", room, true);
                let (rows, right) = ink(&face);
                let at = format!("{title}, pixel {pixel}, {room}");
                assert!(
                    right as f32 <= MENU_PAD as f32 + room + 1.0,
                    "{at}: {right}"
                );
                assert!(
                    rows[0] > 0 && rows[rows.len() - 1] < face.h - 1,
                    "{at}: {rows:?}"
                );
                let gaps = rows.windows(2).filter(|r| r[1] > r[0] + 2).count();
                assert_eq!(gaps, 1, "{at}: the lines touch: {rows:?}");
            }
        }
        let accented = result_row_face("\u{c9}\u{c7}\u{d1}", "Game Boy", 555.0, false);
        assert!(
            ink(&accented).0[0] > 0,
            "pixel {pixel}: the accents are cut"
        );
        // Two versions of a game differ by the second line only: its letters must be read.
        for title in ["Zelda", LONG] {
            let face = result_row_face(title, "Super Nintendo \u{b7} Europe", 555.0, false);
            let (rows, _) = ink(&face);
            let gap = rows.windows(2).find(|r| r[1] > r[0] + 2).unwrap()[1];
            let [title_ink, place_ink] = [0..gap, gap..face.h].map(|rows| brightest(&face, rows));
            assert!(place_ink >= 0x9a, "pixel {pixel}: {place_ink:x}");
            let apart = title != LONG || !pixel || title_ink > place_ink + 0x20;
            assert!(apart, "the title is lost in its console: {title_ink:x} {place_ink:x}");
        }
    }
}
