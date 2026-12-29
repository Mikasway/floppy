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
    for face in [Face::Title, Face::Small, Face::Tall] {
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

/// The string literals of a Rust source, comments and characters left out, `\u{..}` read.
fn literals(src: &str) -> Vec<String> {
    let c: Vec<char> = src.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        match (c[i], c.get(i + 1)) {
            ('/', Some('/')) => i += c[i..].iter().take_while(|&&x| x != '\n').count(),
            ('\'', Some('\\')) => i += 3 + c[i + 3..].iter().take_while(|&&x| x != '\'').count(),
            ('\'', Some(_)) if c.get(i + 2) == Some(&'\'') => i += 2,
            ('"', _) => {
                let mut s = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' && c[i + 1] == 'u' {
                        let hex: String = c[i + 3..].iter().take_while(|&&x| x != '}').collect();
                        s.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                        i += 3 + hex.len();
                    } else if c[i] == '\\' {
                        i += 1;
                    } else {
                        s.push(c[i]);
                    }
                    i += 1;
                }
                out.push(s);
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Words put together in the code are in no table: the shelf's « GAME BOY \u{b7} 1/1 TERMINÉS »
/// was drawn with a question mark. Every letter outside ASCII written in a string is in the fonts.
#[test]
fn every_face_draws_the_letters_written_in_the_code() {
    // A core option's own value, and the sticker's copyright line, printed in the label font.
    const NOT_IN_PIXELS: [&str; 2] = ["GBC Dark Green \u{2192}A", "\u{a9} 2026 BRANDON T. KOWALSKI"];
    // Read at the head of a text file, never drawn.
    const BYTE_ORDER_MARK: char = '\u{feff}';
    let mut files = Vec::new();
    for krate in ["slot", "slot-ui"] {
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(krate).join("src"), &mut files);
    }
    let mut wrong = Vec::new();
    let mut seen = 0;
    for file in files {
        for s in literals(&std::fs::read_to_string(&file).unwrap()) {
            if NOT_IN_PIXELS.contains(&s.as_str()) {
                continue;
            }
            for c in s.to_uppercase().chars().filter(|c| !c.is_ascii() && !c.is_whitespace() && *c != BYTE_ORDER_MARK) {
                seen += 1;
                for face in [Face::Title, Face::Small, Face::Tall] {
                    if !lettering::has_glyph(face, c) {
                        wrong.push(format!("{face:?} lacks {c:?} of {s:?} ({})", file.display()));
                    }
                }
            }
        }
    }
    assert!(seen > 100, "only {seen} letters read");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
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
fn a_title_takes_t3_x2_then_t2_x2_then_two_lines_of_t2_x2() {
    pixel_mode(true, || {
        let font = label_font().unwrap();
        let fit = |s: &str| lettering::fit_title(font, s, 560.0, 24.0, 14.0);
        let short = fit("Metroid Fusion");
        assert_eq!((short.lettering, short.lines.len()), (Some(Size::T3X2), 1));
        let long = fit("Final Fantasy IV Advance - Special Edition");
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
        for (word, over) in [("\u{c9}cran", 4), ("R\u{e9}glages", 4), ("\u{c0} propos", 3)] {
            let face = menu_face(word);
            let inked =
                |y: &u32| (0..face.w).any(|x| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0);
            let rows: Vec<u32> = (0..face.h).filter(inked).collect();
            // T3 x2: the accent's three rows and the row under it (none on the A), the capitals,
            // the shadow.
            let whole = over * 2 + 10 * 2 + 2;
            assert_eq!(rows.last().unwrap() - rows[0] + 1, whole, "{word}: cut");
        }
    });
}

// ----- the base's renders -----------------------------------------------------------------
// FNV-1a digests of faces drawn by console-build at 44974a3 (before pixel mode's lettering),
// SLOT_LANG=en as .cargo/config.toml sets it.

fn digest_face(h: &mut u64, w: u32, hh: u32, rgba: &[u8]) {
    for b in w
        .to_le_bytes()
        .iter()
        .chain(hh.to_le_bytes().iter())
        .chain(rgba.iter())
    {
        *h ^= *b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn digest(faces: &[(u32, u32, &[u8])], extra: &[f32]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for (w, hh, rgba) in faces {
        digest_face(&mut h, *w, *hh, rgba);
    }
    for f in extra {
        for b in f.to_bits().to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn one(f: &slot_ui::UndoFace) -> u64 {
    digest(&[(f.w, f.h, &f.rgba)], &[])
}

/// The label mode's faces at the sites pixel mode letters anew.
fn label_mode_cases() -> Vec<(&'static str, u64)> {
    use slot_ui::*;
    let toast = toast_face(Toast::StateSaved);
    vec![
        ("menu", one(&menu_face("Repair the SD card?"))),
        (
            "detail",
            one(&menu_detail_face("Floppy restarts when it is done.")),
        ),
        ("label-lit", one(&quick_label_face(QuickRow::General, true))),
        (
            "label-dim",
            one(&quick_label_face(QuickRow::Game, false)),
        ),
        ("value", one(&quick_value_face("5 min", true))),
        (
            "description",
            one(&quick_description_face(&[
                "Supports single button and MENU+button.",
            ])),
        ),
        ("toast", digest(&[(toast.w, toast.h, &toast.rgba)], &[])),
        ("title", one(&title_line_face("Metroid Fusion"))),
    ]
}

/// The keyboard's keys, field, caret stops and subtitle in pixel mode.
fn keyboard_cases() -> Vec<(&'static str, u64)> {
    use slot_ui::*;
    let kb = Keyboard::new(
        Layout::General,
        "Network Name",
        Some("Home Wi-Fi \u{df}"),
        "Livebox-2C8f \u{df}",
    );
    let f = keyboard_faces(&kb, Canvas::FRAMED, false);
    let caps: Vec<(u32, u32, &[u8])> = f
        .caps
        .iter()
        .flatten()
        .flatten()
        .map(|c| (c.w, c.h, &c.rgba[..]))
        .collect();
    let sub = f.subtitle.as_ref().unwrap();
    vec![
        ("caps", digest(&caps, &[])),
        (
            "field",
            digest(&[(f.text.w, f.text.h, &f.text.rgba)], &f.stops),
        ),
        ("subtitle", one(sub)),
    ]
}

const BASE_LABEL_MODE: [(&str, u64); 8] = [
    ("menu", 0x4086252524919551),
    ("detail", 0xe331c9f1fb6a7d2b),
    ("label-lit", 0x193370dcb3867e95),
    ("label-dim", 0x6950afec68a41acd),
    ("value", 0xea64e3e3cda220a2),
    ("description", 0x8ae32cdaac27f57c),
    ("toast", 0xc88d51dd33e794b1),
    ("title", 0x9976845db34a1716),
];

const BASE_PIXEL_KEYBOARD: [(&str, u64); 3] = [
    ("caps", 0x34d1527f07ae4be5),
    ("field", 0xa94698b4f0e9e00a),
    ("subtitle", 0xdf951d3107504e8e),
];

/// The sites the lettering reaches draw in the label mode exactly as the base did, but for the
/// title: it has since been given a dark edge.
#[test]
fn the_label_mode_draws_as_the_base_did() {
    pixel_mode(false, || assert_eq!(label_mode_cases(), BASE_LABEL_MODE));
}

/// The keyboard keeps the old pixel font: its letters, the typed text with its caret stops and
/// the subtitle are the base's, small letters and an \u{df} included, each at a whole number of
/// the font's own size. Its icons and its "#+=" have since been drawn as bold as the letters.
#[test]
fn the_keyboard_keeps_its_letters_and_their_case_in_pixel_mode() {
    pixel_mode(true, || assert_eq!(keyboard_cases(), BASE_PIXEL_KEYBOARD));
}

/// A shelf title in pixel mode, on one line (T2 x3) and on two (T2 x2): every pixel of its
/// accents, its tails (comma, cedilla) and their shadow is in the face. The face is checked
/// against the same lines drawn with room to spare.
#[test]
fn a_title_keeps_its_accents_tails_and_shadow() {
    pixel_mode(true, || {
        let font = label_font().unwrap();
        for (title, size, lines) in [
            ("Fran\u{e7}ais, \u{e7}a marche", Size::T3X2, 1),
            (
                "\u{c9}dition fran\u{e7}aise : \u{e7}a, The Legend of Zelda, A Link to the Past",
                Size::T2X2,
                2,
            ),
        ] {
            let face = title_line_face(title);
            let layout = lettering::fit_title(font, title, 560.0, 24.0, 14.0);
            assert_eq!(
                (layout.lettering, layout.lines.len()),
                (Some(size), lines),
                "{title}"
            );
            let (w, h) = (face.w, face.h + 64);
            let mut roomy = vec![0u8; (w * h * 4) as usize];
            lettering::draw(&mut roomy, w, h, &layout, size, [0xff, 0xff, 0xff], None);
            let count = |rgba: &[u8], black: bool| {
                rgba.chunks_exact(4)
                    .filter(|p| p[3] == 255 && (p[..3] == [0, 0, 0]) == black)
                    .count()
            };
            for black in [false, true] {
                assert_eq!(
                    count(&face.rgba, black),
                    count(&roomy, black),
                    "{title}: {} cut in a face {} tall",
                    if black { "shadow" } else { "letters" },
                    face.h
                );
            }
        }
    });
}

/// A value beside its label is T2 x2 in pixel mode: 16 px capitals, under the labels' 20.
#[test]
fn a_value_is_sixteen_pixels_tall_at_a_whole_scale() {
    pixel_mode(true, || {
        for text in ["5 min", "LCD", "1.5\u{d7}", "10"] {
            let face = slot_ui::quick_value_face(text, true);
            let rows: Vec<u32> = (0..face.h)
                .filter(|y| {
                    (0..face.w).any(|x| {
                        let i = ((y * face.w + x) * 4) as usize;
                        face.rgba[i + 3] == 255 && face.rgba[i..i + 3] != [0, 0, 0]
                    })
                })
                .collect();
            assert_eq!(rows.len(), 16, "{text}: {rows:?}");
            assert_eq!(rows[15] - rows[0], 15, "{text}: a gap in {rows:?}");
        }
    });
}

/// An unchosen row reads apart from the chosen one: its lightest pixel is darker than the
/// chosen row's darkest (shadow left out).
#[test]
fn an_unchosen_row_is_darker_than_the_chosen_one_throughout() {
    pixel_mode(true, || {
        // Light as the eye gets it: the gold's shade is a dark orange, bright only in its red.
        let lum = |p: &[u8]| {
            let [r, g, b] = [0, 1, 2].map(|i| (f64::from(p[i]) / 255.0).powf(2.2));
            (1e6 * (0.2126 * r + 0.7152 * g + 0.0722 * b)) as u32
        };
        let face = |lit| slot_ui::quick_label_face(slot_ui::QuickRow::MAIN[1], lit);
        let range = |lit| {
            let f = face(lit);
            let l: Vec<u32> = f
                .rgba
                .chunks_exact(4)
                .filter(|p| p[3] == 255 && p[..3] != [0, 0, 0])
                .map(lum)
                .collect();
            (*l.iter().min().unwrap(), *l.iter().max().unwrap())
        };
        let ((lit_min, _), (_, dim_max)) = (range(true), range(false));
        assert!(
            dim_max < lit_min,
            "unchosen up to {dim_max}, chosen from {lit_min}"
        );
    });
}

/// T3, the labels' face in pixel mode.
const T3_FACES: [Face; 1] = [Face::Tall];

/// T3 draws exactly the characters T2 draws.
#[test]
fn t3_draws_what_t2_draws() {
    for face in T3_FACES {
        for c in (0x20u32..0x2800).filter_map(char::from_u32) {
            assert_eq!(
                lettering::has_glyph(face, c),
                lettering::has_glyph(Face::Title, c),
                "{face:?} {c:?}"
            );
        }
    }
}

/// Every T3 glyph sits on ten rows: a capital or a digit from the top row to the tenth, an
/// accent above in the four rows over it, a tail or a cedilla in the three under.
#[test]
fn every_t3_glyph_sits_on_ten_rows() {
    for face in T3_FACES {
        let chars = (0x21u32..0x2800)
            .filter_map(char::from_u32)
            .filter(|c| lettering::has_glyph(face, *c));
        for c in chars {
            let px = lettering::glyph_pixels(face, c);
            assert!(!px.is_empty(), "{face:?} {c:?} is empty");
            let (top, bottom) = px
                .iter()
                .fold((i32::MAX, i32::MIN), |(t, b), p| (t.min(p.1), b.max(p.1)));
            assert!(
                top >= -4 && bottom <= 12,
                "{face:?} {c:?} runs over rows {top} to {bottom}"
            );
            if c.is_ascii_alphanumeric() && c != 'Q' {
                assert_eq!((top, bottom), (0, 9), "{face:?} {c:?}");
            }
        }
    }
}

/// No T3 glyph reaches past its advance, so two letters side by side keep a clear column
/// between them in every word the menus print.
#[test]
fn t3_letters_never_touch_their_neighbours() {
    let mut chars: Vec<char> = every_word().concat().chars().collect();
    chars.sort();
    chars.dedup();
    for face in T3_FACES {
        let one = Size { face, scale: 1 };
        for c in chars.iter().filter(|c| !c.is_whitespace()) {
            let w = lettering::pen_px(one, &c.to_string()) as i32;
            for (x, _) in lettering::glyph_pixels(face, *c) {
                assert!(
                    (0..w).contains(&x),
                    "{face:?} {c:?} has a pixel at {x}, its advance is {w}"
                );
            }
        }
    }
}

/// An accented capital keeps a free row between its accent and the letter, and its accent
/// three rows tall (É, È, Ê told apart at a glance). The À's stands on the letter: over its
/// rounded top a free row read as a gap.
#[test]
fn a_t3_accent_is_three_rows_over_a_free_one() {
    for face in T3_FACES {
        for (c, want) in [('\u{c9}', -2), ('\u{c8}', -2), ('\u{ca}', -2), ('\u{c0}', -1), ('\u{d4}', -2)] {
            let rows: Vec<i32> = lettering::glyph_pixels(face, c)
                .into_iter()
                .map(|p| p.1)
                .filter(|&y| y < 0)
                .collect();
            let (top, bottom) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
            assert_eq!((top, bottom), (want - 2, want), "{face:?} {c:?}");
        }
    }
}

/// The À's accent stands on its letter in every face, the small ones' values included.
#[test]
fn the_grave_of_an_a_stands_on_its_letter() {
    for face in [Face::Title, Face::Small, Face::Tall] {
        let lowest = lettering::glyph_pixels(face, '\u{c0}').into_iter().map(|p| p.1).filter(|&y| y < 0).max();
        assert_eq!(lowest, Some(-1), "{face:?}");
    }
}

/// T3 at scale 2 is 20 px: capitals 20 px tall, every pixel a whole 2 by 2 square.
#[test]
fn t3_at_scale_two_is_twenty_pixels() {
    pixel_mode(true, || {
        for size in [Size::T3X2] {
            assert_eq!(size.cap_px(), 20);
            let layout = lettering::fit_at("Mode \u{c9}tag\u{e8}re", 720.0, size);
            let (w, h) = (lettering::advance_px(size, &layout.lines[0]), 48);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            lettering::draw(&mut rgba, w, h, &layout, size, [0xff; 3], None);
            let lit = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize] == 255;
            let top = (0..h).find(|&y| (0..w).any(|x| lit(x, y))).unwrap();
            for y in (top..h).step_by(2) {
                for x in (0..w).step_by(2) {
                    let n = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .iter()
                        .filter(|(dx, dy)| x + dx < w && y + dy < h && lit(x + dx, y + dy))
                        .count();
                    assert!(n == 0 || n == 4 || x + 1 >= w, "a broken pixel at {x}, {y}");
                }
            }
        }
    });
}
