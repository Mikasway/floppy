use slot_ui::{
    draw_slot_title, slot_name_y, title_line_face, word_face, Canvas, Draw, Printed, TexId, HINT_H,
    TITLE_LINE_H,
};

fn ink_rows(face: &slot_ui::UndoFace) -> usize {
    (0..face.h as usize)
        .filter(|y| {
            (0..face.w as usize).any(|x| face.rgba[(y * face.w as usize + x) * 4 + 3] > 128)
        })
        .count()
}

#[test]
fn a_title_is_set_larger_than_the_rack_name() {
    let title = title_line_face("POKEMON EMERALD VERSION");
    let rack = word_face("POKEMON EMERALD VERSION");
    assert_eq!(title.h, TITLE_LINE_H);
    assert!(
        ink_rows(&title) > ink_rows(&rack) + 4,
        "the title letters are {} rows tall, the rack name's {}",
        ink_rows(&title),
        ink_rows(&rack)
    );
}

#[test]
fn a_long_title_stays_inside_the_screen() {
    let face = title_line_face(&"MEGA MAN BATTLE NETWORK 6 CYBEAST GREGAR ".repeat(2));
    assert!(face.w <= 560, "the title is {} wide", face.w);
}

#[test]
fn the_title_sits_on_the_rack_names_baseline_and_grows_upward() {
    let canvas = Canvas { w: 640.0, h: 480.0 };
    let mut out = Vec::new();
    draw_slot_title(canvas, Printed::new(TexId::from_raw(7), 300), TITLE_LINE_H, 1.0, &mut out);
    let Some(Draw::Tex { x, y, w, h, .. }) = out.first() else {
        panic!("no title drawn");
    };
    assert_eq!(*h, TITLE_LINE_H as f32);
    assert_eq!(y + h, slot_name_y(slot_ui::Canvas::FRAMED) + HINT_H as f32);
    assert_eq!(x + w / 2.0, 320.0);
}

/// The title stands on the wallpaper: a white letter has a dark edge all round, or it is lost on
/// a light one.
#[test]
fn a_title_is_edged_so_it_reads_on_a_white_wallpaper() {
    let face = title_line_face("The Legend of Zelda");
    let at = |x: i64, y: i64| -> [u8; 4] {
        if x < 0 || y < 0 || x >= face.w as i64 || y >= face.h as i64 {
            return [0; 4];
        }
        let i = ((y * face.w as i64 + x) * 4) as usize;
        face.rgba[i..i + 4].try_into().unwrap()
    };
    let mut lost = 0;
    for y in 0..face.h as i64 {
        for x in 0..face.w as i64 {
            let [r, _, _, a] = at(x, y);
            if a < 250 || r < 250 {
                continue;
            }
            // A full white pixel never touches the wallpaper.
            let around = [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| at(x + dx, y + dy)[3]);
            lost += usize::from(around.iter().any(|a| *a < 250));
        }
    }
    assert_eq!(lost, 0, "white pixels right against the wallpaper");
}

/// The lines of the empty shelf wear one dark edge, like a title: a second one round the first
/// would make them two pixels wider.
#[test]
fn the_empty_shelf_is_edged_once() {
    let line = "Copy games into the Games folder";
    let face = slot_ui::empty_shelf_face(&["No games", line]);
    assert_eq!(face.w, title_line_face(line).w);
}
