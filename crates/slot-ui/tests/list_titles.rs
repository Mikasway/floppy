//! The titles of a shelf shown as a list, in both styles. Alone in its binary: the style is the
//! process's.

use slot_ui::text::set_pixel;
use slot_ui::{chosen_row_faces, shelf_list_rooms, shelf_row_face, Canvas, UndoFace, MENU_PAD};

/// The first and the last row of the title's ink, and its brightest ink.
fn title(face: &UndoFace) -> (u32, u32, u8) {
    let at = |x: u32, y: u32| &face.rgba[((y * face.w + x) * 4) as usize..][..4];
    let rows: Vec<u32> = (0..25.min(face.h)).filter(|&y| (0..face.w).any(|x| at(x, y)[3] > 200)).collect();
    let bright = rows.iter().flat_map(|&y| (0..face.w).map(move |x| at(x, y)[0])).max();
    (rows[0], rows[rows.len() - 1], bright.unwrap())
}

/// Short, long or cut, and the chosen one too.
#[test]
fn the_titles_of_a_list_are_of_one_size_and_one_grey() {
    let canvas = Canvas::FRAMED;
    let room = shelf_list_rooms(canvas).0 as u32 + 2 * MENU_PAD;
    for pixel in [false, true] {
        set_pixel(pixel);
        let short = title(&shelf_row_face("TETRIS", "", canvas));
        for long in ["HARRIET AND THE HAT FACTORY", "THE LONGEST TITLE EVER PRINTED ON A LARGE CARTRIDGE, THE THIRD"] {
            let face = shelf_row_face(long, "", canvas);
            assert_eq!(title(&face).2, short.2, "pixel {pixel}: {long}");
            assert_eq!(title(&face).0, short.0, "pixel {pixel}: {long}");
            assert!(face.w <= room, "pixel {pixel}: {long}: {} of {room}", face.w);
        }
        let [chosen, _] = chosen_row_faces("TETRIS", "", canvas, true);
        let (top, bottom, _) = title(&chosen);
        assert_eq!(bottom - top, short.1 - short.0, "pixel {pixel}: the chosen title");
    }
    set_pixel(false);
}
