use slot_store::Platform;
use slot_ui::{
    draw_shelf_header, shelf_header_face, shelf_header_name, shelf_header_rect, shelf_header_room, Canvas, Draw, Emblem,
    TexId, UndoFace, HEART_INK,
};

const LONG: &str = "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";

/// Every shelf with a drawing, and its name.
fn shelves() -> Vec<(Emblem, &'static str)> {
    let name = |p: Platform| if p == Platform::Psp { "PSP" } else { p.name() };
    let mut all: Vec<_> = Platform::ALL.into_iter().map(|p| (Emblem::Console(p), name(p))).collect();
    all.extend([
        (Emblem::Music, "Musique"),
        (Emblem::Collections, "Collections"),
        (Emblem::Recents, "Récents"),
        (Emblem::Favorites, "Favoris"),
    ]);
    all
}

/// One pixel of two.
fn cell(f: &UndoFace, x: i32, y: i32) -> [u8; 4] {
    if !(0..f.w as i32 / 2).contains(&x) || !(0..f.h as i32 / 2).contains(&y) {
        return [0; 4];
    }
    let i = ((y as u32 * 2 * f.w + x as u32 * 2) * 4) as usize;
    f.rgba[i..i + 4].try_into().unwrap()
}

fn cells(f: &UndoFace) -> impl Iterator<Item = (i32, i32)> + '_ {
    (0..f.h as i32 / 2).flat_map(|y| (0..f.w as i32 / 2).map(move |x| (x, y)))
}

/// It reads on any wallpaper: nothing but the white edge ever touches what is behind.
#[test]
fn the_drawing_and_the_name_are_edged_in_white_all_round() {
    for (emblem, name) in shelves() {
        let f = shelf_header_face(name, Some(emblem), 720.0);
        for (x, y) in cells(&f) {
            let c = cell(&f, x, y);
            if c[3] != 255 || c[..3] == [0xff; 3] {
                continue;
            }
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                assert_eq!(cell(&f, nx, ny)[3], 255, "{name}: bare at ({nx}, {ny})");
            }
        }
    }
}

#[test]
fn every_shelf_is_said_whole_on_both_widths_and_the_faces_are_all_as_tall() {
    for (emblem, name) in shelves() {
        for cw in [640.0, 720.0] {
            assert_eq!(shelf_header_name(name, Some(emblem), cw), name.to_uppercase(), "on {cw}");
            let f = shelf_header_face(name, Some(emblem), cw);
            assert!(f.w as f32 <= cw - 32.0, "{name}: {} wide on {cw}", f.w);
            assert_eq!(f.h, 50, "{name}");
        }
    }
}

/// A drawing before the name, and not twice the same.
#[test]
fn every_shelf_has_a_drawing_of_its_own() {
    let bare = |name| shelf_header_face(name, None, 720.0);
    let mut seen = Vec::new();
    for (emblem, _) in shelves() {
        let f = shelf_header_face("Kirby", Some(emblem), 720.0);
        assert!(f.w > bare("Kirby").w + 20, "{emblem:?}: no drawing");
        // The videos are played on the same console, and TIC-80 borrows the PC's drawing.
        if !matches!(emblem, Emblem::Console(Platform::Gbav | Platform::Tic80)) {
            assert!(!seen.contains(&f.rgba), "{emblem:?} looks like another");
            seen.push(f.rgba);
        }
    }
    let red = |f: UndoFace| f.rgba.chunks_exact(4).any(|p| p[..3] == HEART_INK);
    assert!(red(shelf_header_face("Favoris", Some(Emblem::Favorites), 720.0)));
    assert!(!red(bare("Favoris")));
}

#[test]
fn a_name_too_long_for_the_canvas_is_cut_with_an_ellipsis_never_wider_than_the_room() {
    for cw in [640.0, 720.0, shelf_header_room(640.0, Some(90.0))] {
        for emblem in [None, Some(Emblem::Favorites)] {
            let f = shelf_header_face(LONG, emblem, cw);
            assert!(f.w as f32 <= cw - 32.0, "{} wide on {cw}", f.w);
            let shown = shelf_header_name(LONG, emblem, cw);
            assert!(shown.ends_with('\u{2026}'), "cut without an ellipsis: {shown}");
        }
    }
    assert_eq!(shelf_header_room(640.0, None), 640.0);
}

#[test]
fn the_header_is_centred_on_every_canvas_from_the_top_edge() {
    let f = shelf_header_face("Final Fantasy", None, 640.0);
    for (cw, ch) in [(720.0, 480.0), (640.0, 480.0), (720.0, 720.0)] {
        let canvas = Canvas { w: cw, h: ch };
        let [x, y, w, h] = shelf_header_rect(canvas, f.w, f.h);
        assert_eq!((y, h), (0.0, f.h as f32), "on {cw}x{ch}");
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
