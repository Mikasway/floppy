// Pixel mode is one switch for the whole process: the tests here take turns.
mod table {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/i18n_fr.rs"));
}

use std::sync::{Mutex, PoisonError};

use slot_ui::lettering::{self, Face, Size};
use slot_ui::text::{self, label_font, set_pixel};
use slot_ui::{menu_face, title_line_face, TITLE_LINE_H};

static TYPE: Mutex<()> = Mutex::new(());

fn pixel_mode<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let _turn = TYPE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(on);
    let r = f();
    set_pixel(false);
    r
}

const SIZES: [Size; 4] = [Size::T2X3, Size::T2X2, Size::S2X3, Size::S2X2];

fn every_word() -> Vec<String> {
    table::EXACT
        .iter()
        .chain(table::TEMPLATES)
        .flat_map(|(en, fr)| [en.to_uppercase(), fr.to_uppercase()])
        .map(|s| s.replace("{}", ""))
        .collect()
}

#[test]
fn both_faces_draw_every_letter_slot_says() {
    for face in [Face::Title, Face::Small] {
        let mut missing: Vec<char> = every_word()
            .iter()
            .flat_map(|s| s.chars().collect::<Vec<_>>())
            .filter(|c| !c.is_whitespace() && !lettering::has_glyph(face, *c))
            .collect();
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{face:?} lacks {missing:?}");
    }
    // The keyboard's keys are T2.
    for c in "1234567890QWERTYUIOPASDFGHJKLZXCVBNM!@#$%^&*()`~[]\\|{};:'\"<>?/+=_,.-\u{20ac}\u{a3}\u{a5}\u{a2}".chars() {
        assert!(lettering::has_glyph(Face::Title, c), "T2 lacks {c}");
    }
}

/// Each lit pixel of the font is a whole square of `scale` screen pixels on the font's grid:
/// nothing between two of its pixels, nothing soft.
#[test]
fn every_glyph_is_drawn_at_a_whole_scale() {
    pixel_mode(true, || {
        let chars: String = every_word().concat();
        let mut chars: Vec<char> = chars.chars().filter(|c| !c.is_whitespace()).collect();
        chars.extend("Q,;\u{c7}\u{c9}\u{c8}\u{ca}\u{c0}\u{c2}\u{d4}\u{152}\u{2212}@#$*".chars());
        chars.sort();
        chars.dedup();
        for size in SIZES {
            let k = size.scale as i32;
            for &ch in &chars {
                let layout = text::Layout {
                    lines: vec![ch.to_string()],
                    px: size.cap_px() as f32,
                    tracking: 0.0,
                    lettering: Some(size),
                };
                let (w, h) = (64u32, 64u32);
                let mask = lettering::mask(w, h, &layout, size, Some(8.0));
                let top = lettering::cap_top(size, h, 1);
                let mut want = vec![0u8; (w * h) as usize];
                for (x, y) in lettering::glyph_pixels(size.face, ch) {
                    for dy in 0..k {
                        for dx in 0..k {
                            let (px, py) = (8 + x * k + dx, top + y * k + dy);
                            want[(py as u32 * w + px as u32) as usize] = 255;
                        }
                    }
                }
                assert!(want.contains(&255), "{ch} draws nothing");
                assert_eq!(mask, want, "{ch} at {size:?}");

                let mut rgba = vec![0u8; (w * h * 4) as usize];
                lettering::draw(
                    &mut rgba,
                    w,
                    h,
                    &layout,
                    size,
                    [0xf6, 0xf4, 0xef],
                    Some(8.0),
                );
                assert!(
                    rgba.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255),
                    "{ch} at {size:?} has soft edges"
                );
            }
        }
    });
}

#[test]
fn a_title_takes_t2_x3_then_x2_then_two_lines_of_x2() {
    pixel_mode(true, || {
        let font = label_font().unwrap();
        let fit = |s: &str| lettering::fit_title(font, s, 560.0, 24.0, 14.0);
        let short = fit("Metroid Fusion");
        assert_eq!((short.lettering, short.lines.len()), (Some(Size::T2X3), 1));
        let long = fit("Final Fantasy I & II - Dawn of Souls");
        assert_eq!((long.lettering, long.lines.len()), (Some(Size::T2X2), 1));
        let longest = fit("The Legend of Zelda - A Link to the Past & Four Swords");
        assert_eq!(
            (longest.lettering, longest.lines.len()),
            (Some(Size::T2X2), 2)
        );
        for l in [&short, &long, &longest] {
            for line in &l.lines {
                assert!(lettering::width(font, l, line) <= 560.0, "{line} overflows");
            }
        }
        // The face grows for the second line; one line sits low in it, as in the label mode.
        let face = title_line_face("The Legend of Zelda - A Link to the Past & Four Swords");
        assert!(face.h > TITLE_LINE_H);
    });
}

#[test]
fn every_fit_lands_on_a_whole_size() {
    pixel_mode(true, || {
        let font = label_font().unwrap();
        for s in every_word() {
            for (max_px, min_px) in [(30.0, 18.0), (20.0, 12.0), (16.0, 10.0), (24.0, 14.0)] {
                for max_w in [120.0, 400.0, 700.0] {
                    for l in [
                        lettering::fit(font, &s, max_w, 1, max_px, min_px),
                        lettering::fit_even(font, &s, max_w, max_px, min_px),
                    ] {
                        let size = l.lettering.expect("pixel mode letters in the bitmap fonts");
                        assert!(size.scale == 2 || size.scale == 3, "{s}: {size:?}");
                    }
                }
            }
        }
    });
}

#[test]
fn an_accent_over_a_menu_line_is_never_cut() {
    pixel_mode(true, || {
        for word in ["\u{c9}cran", "R\u{e9}glages", "\u{c0} propos"] {
            let face = menu_face(word);
            let inked =
                |y: &u32| (0..face.w).any(|x| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0);
            let rows: Vec<u32> = (0..face.h).filter(inked).collect();
            // T2 x3: the accent's two rows and the row under it, the capitals, the shadow.
            let whole = 3 * 3 + 8 * 3 + 3;
            assert_eq!(rows.last().unwrap() - rows[0] + 1, whole, "{word}: cut");
        }
    });
}

/// In the label mode every entry point is the label font's, untouched.
#[test]
fn the_label_mode_is_unchanged() {
    pixel_mode(false, || {
        let font = label_font().unwrap();
        let same = |a: text::Layout, b: text::Layout| {
            assert_eq!(
                (a.lines, a.px, a.tracking, a.lettering),
                (b.lines, b.px, b.tracking, None)
            );
        };
        for s in [
            "Metroid Fusion",
            "Repair the SD card?",
            "The Legend of Zelda - A Link to the Past & Four Swords",
        ] {
            same(
                lettering::fit(font, s, 300.0, 1, 30.0, 18.0),
                text::fit(font, s, 300.0, 1, 30.0, 18.0),
            );
            same(
                lettering::fit_verbatim(font, s, 300.0, 2, 20.0, 12.0),
                text::fit_verbatim(font, s, 300.0, 2, 20.0, 12.0),
            );
            same(
                lettering::fit_even(font, s, 300.0, 20.0, 12.0),
                text::fit_even(font, s, 300.0, 20.0, 12.0),
            );
            same(
                lettering::fit_title(font, s, 560.0, 24.0, 14.0),
                text::fit(font, s, 560.0, 1, 24.0, 14.0),
            );
        }
        assert_eq!(title_line_face("Metroid Fusion").h, TITLE_LINE_H);
    });
}
