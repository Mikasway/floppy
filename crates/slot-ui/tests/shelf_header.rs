use slot_ui::lettering::{self, Face};
use slot_ui::{
    draw_shelf_header, favorites_header_face, shelf_header_face, shelf_header_name, shelf_header_rect,
    shelf_header_room, trophy_plate_face, trophy_plate_rect, Canvas, Draw, TexId, UndoFace, HEADER_H,
};

const WIDE: f32 = 720.0;
const LONG: &str = "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";
/// The slot bar's own grey and black.
const BARS: [(bool, [u8; 3]); 2] = [(true, [0xa8, 0xaa, 0xaa]), (false, [0x24, 0x24, 0x29])];

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

/// The box of the dark letters of a grey plate: left, top, right, bottom, past the last two.
fn letters(f: &UndoFace) -> [u32; 4] {
    let ink = |x: u32, y: u32| [[0x3c, 0x3c, 0x42], [0x27, 0x27, 0x2b], [0x1b, 0x1b, 0x1e]].contains(&px(f, x, y)[..3].try_into().unwrap());
    let at: Vec<(u32, u32)> = (0..f.h).flat_map(|y| (0..f.w).map(move |x| (x, y))).filter(|(x, y)| ink(*x, *y)).collect();
    let (xs, ys) = (at.iter().map(|p| p.0), at.iter().map(|p| p.1));
    [xs.clone().min().unwrap(), ys.clone().min().unwrap(), xs.max().unwrap() + 1, ys.max().unwrap() + 1]
}

#[test]
fn the_plate_is_of_the_bar_s_own_stuff_with_no_gold() {
    for (light, bar) in BARS {
        let f = shelf_header_face("Kirby", WIDE, light);
        assert_eq!(f.h, HEADER_H);
        assert_eq!(px(&f, 8, 20), [bar[0], bar[1], bar[2], 0xff], "light {light}");
        // The sides run up to the top edge; the black line is under, its corners cut.
        assert_eq!(px(&f, 0, 0), [0, 0, 0, 0xff]);
        assert_eq!(px(&f, f.w / 2, f.h - 1), [0, 0, 0, 0xff]);
        assert_eq!((px(&f, 0, f.h - 1)[3], px(&f, f.w - 1, f.h - 1)[3]), (0, 0));
        let gold = |p: &[u8]| p[0] > 0x90 && p[2] < 0x60;
        assert!(!f.rgba.chunks_exact(4).any(gold), "gold on the plate, light {light}");
    }
}

#[test]
fn the_name_sits_in_the_middle_of_its_plate() {
    for name in ["Kirby", "Game Boy", "Nintendo Entertainment System", "Récents", "The Legend of Zelda"] {
        for cw in [640.0, 720.0] {
            let f = shelf_header_face(name, cw, true);
            let [left, top, right, bottom] = letters(&f);
            assert!((left as i32 - (f.w - right) as i32).abs() <= 2, "{name} on {cw}: {left}, {}", f.w - right);
            // An accent aside. The letters stand out by two pixels under them.
            if name.is_ascii() {
                assert_eq!(top, f.h - 2 - (bottom + 2), "{name} on {cw}");
            }
        }
    }
}

#[test]
fn a_name_has_the_largest_letters_that_hold() {
    let tall = |name: &str, cw: f32| {
        let [_, top, _, bottom] = letters(&shelf_header_face(name, cw, true));
        bottom - top
    };
    for name in ["Mega Drive", "Super Nintendo", "Game Boy", "Collections"] {
        assert_eq!(tall(name, 720.0), 32, "{name}");
    }
    // The tail of its Q hangs one pixel lower, still clear of the plate's edge.
    assert_eq!(tall("Musique", 720.0), 36);
    assert!(letters(&shelf_header_face("Musique", 720.0, true))[3] <= HEADER_H - 6);
    assert_eq!(tall("Super Nintendo", shelf_header_room(640.0, Some(140.0))), 20);
    // Twice as large an accent would be off the screen: the name is whole, one size down.
    let f = shelf_header_face("Récents", 720.0, true);
    let [_, top, _, bottom] = letters(&f);
    let accent = lettering::glyph_pixels(Face::Tall, 'É').iter().map(|p| p.1).min().unwrap();
    assert_eq!(bottom - top, 20 + 2 * accent.unsigned_abs());
}

/// The longest name of a console, beside the counter, on both widths.
#[test]
fn the_nintendo_entertainment_system_is_said_whole_beside_the_counter() {
    let name = "Nintendo Entertainment System";
    for cw in [640.0, 720.0] {
        let canvas = Canvas { w: cw, h: 480.0 };
        for count in [(0, 74), (112, 112), (999, 999)] {
            let plate = trophy_plate_face(count.0, count.1, None, true);
            let [x, ..] = trophy_plate_rect(canvas, (TexId::from_raw(1), plate.w, plate.h));
            let room = shelf_header_room(cw, Some(cw - x));
            assert_eq!(shelf_header_name(name, room), name.to_uppercase(), "{count:?} on {cw}");
            let f = shelf_header_face(name, room, true);
            let [hx, _, hw, _] = shelf_header_rect(canvas, f.w, f.h);
            assert!(hx + hw < x, "{count:?} on {cw}");
        }
    }
}

#[test]
fn a_name_too_long_for_the_canvas_is_cut_with_an_ellipsis_never_wider_than_the_room() {
    for cw in [640.0, 720.0] {
        for f in [shelf_header_face(LONG, cw, true), favorites_header_face(LONG, cw, true)] {
            assert!(f.w as f32 <= cw - 32.0, "{} wide on {cw}", f.w);
        }
        let shown = shelf_header_name(LONG, cw);
        assert!(shown.ends_with('\u{2026}'), "cut without an ellipsis: {shown}");
    }
}

#[test]
fn the_header_is_centred_on_every_canvas_hanging_from_the_top_edge() {
    let f = shelf_header_face("Final Fantasy", 640.0, false);
    for (cw, ch) in [(720.0, 480.0), (640.0, 480.0), (720.0, 720.0)] {
        let canvas = Canvas { w: cw, h: ch };
        let [x, y, w, h] = shelf_header_rect(canvas, f.w, f.h);
        assert_eq!((y, h), (0.0, HEADER_H as f32), "on {cw}x{ch}");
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
