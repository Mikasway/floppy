use slot_ui::{title_face, UndoFace, TITLE_H, TITLE_W};

fn ink(face: &UndoFace, x: u32, y: u32) -> bool {
    let i = ((y * face.w + x) * 4) as usize;
    face.rgba[i] > 128 && face.rgba[i + 3] > 128
}

#[test]
fn the_title_is_drawn_and_stays_inside_its_face() {
    for text in [
        "just now",
        "4 min ago",
        "2026-08-08 20:00",
        "2026-08-09_14-32-05",
    ] {
        let face = title_face(text);
        assert_eq!((face.w, face.h), (TITLE_W, TITLE_H));
        assert!(
            (0..face.h).any(|y| (0..face.w).any(|x| ink(&face, x, y))),
            "{text} was never drawn"
        );
        for y in 0..face.h {
            assert!(!ink(&face, face.w - 1, y), "{text} overran its face");
        }
    }
}
