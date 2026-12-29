//! The colours of the menus: none by default, and every one of them readable. In one test: the
//! colours and the style are the process's.

use slot_store::MenuColors;
use slot_ui::readable::{self, Readable};
use slot_ui::text::set_pixel;
use slot_ui::{draw_menu_ground, quick_pointer_face, quick_value_face, tone, Canvas, Draw, MenuGround, TexId};

fn luminance(c: [f32; 3]) -> f32 {
    let [r, g, b] = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colours of a face's solid pixels, its shadow left out.
fn inks(face: &slot_ui::UndoFace) -> Vec<[f32; 3]> {
    let solid = face.rgba.chunks_exact(4).filter(|p| p[3] == 255 && p[..3] != [0, 0, 0]);
    let inks: Vec<_> = solid.map(|p| [p[0], p[1], p[2]].map(|c| f32::from(c) / 255.0)).collect();
    assert!(!inks.is_empty());
    inks
}

fn ground(wallpaper: bool) -> Vec<Draw> {
    let ground = wallpaper.then_some(MenuGround { tex: TexId::from_raw(1), w: 640, tint: 0.0 });
    let mut out = Vec::new();
    draw_menu_ground(Canvas::of((640, 480)), ground, &mut out);
    out
}

fn veil(drawn: &[Draw]) -> [f32; 4] {
    match drawn.last() {
        Some(Draw::Rect { colour, .. }) => *colour,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_menu_colour_is_readable_and_the_original_ones_change_nothing() {
    for pixel in [false, true] {
        set_pixel(pixel);
        readable::set(Readable::default());
        tone::set(MenuColors::Original);
        let scrim = if pixel { 0.8 } else { 0.65 };
        assert_eq!(veil(&ground(true)), [0.0, 0.0, 0.0, scrim]);
        assert_eq!(tone::veil(0.3), [0.0, 0.0, 0.0, 0.3]);
        let first = if pixel { slot_ui::CHECK_INK } else { [0xf6, 0xf4, 0xef] };
        assert_eq!(tone::lit_ink(MenuColors::Original), first);
        let (word, arrow) = (quick_value_face("Off", true), quick_pointer_face());
        let grey = quick_value_face("Off", false);

        for colors in MenuColors::ALL.into_iter().skip(1) {
            tone::set(colors);
            let [r, g, b, a] = veil(&ground(true));
            // The worst there can be behind the rows: a white wallpaper.
            let behind = [r, g, b].map(|c| c * a + (1.0 - a));
            let (lit, pointer) = (quick_value_face("Off", true), quick_pointer_face());
            assert_ne!(lit.rgba, word.rgba, "{colors:?}");
            assert_ne!(pointer.rgba, arrow.rgba, "{colors:?}");
            let grey_now = quick_value_face("Off", false);
            assert_eq!(grey_now.rgba, grey.rgba, "the rows not chosen stay grey");
            for ink in inks(&lit).into_iter().chain(inks(&pointer)) {
                let (c, black) = (contrast(ink, behind), contrast(ink, [0.0; 3]));
                assert!(c >= 4.5, "{colors:?}, pixel {pixel}: {c} for {ink:?}");
                assert!(black >= 7.0, "{colors:?}, pixel {pixel}: {black} on High Contrast's black");
            }
            let dim = inks(&grey_now).into_iter().map(|i| contrast(i, behind)).fold(0.0, f32::max);
            assert!(dim >= 4.5, "{colors:?}, pixel {pixel}: {dim} for the grey rows");
            assert!(matches!(veil(&ground(false)), [_, _, _, 1.0]));

            readable::set(Readable { opaque: true, ..Readable::default() });
            assert_eq!(veil(&ground(true)), [0.0, 0.0, 0.0, 1.0], "High Contrast keeps its black");
            assert_eq!(tone::veil(0.3), [0.0, 0.0, 0.0, 1.0]);
            readable::set(Readable::default());
        }
        tone::set(MenuColors::Original);
        assert_eq!(quick_value_face("Off", true).rgba, word.rgba);
    }
    set_pixel(false);
}
