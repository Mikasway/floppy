//! Pixel style: one gold, the finished check's, for everything yellow, and the titles' letters
//! for the headings, the clock and the counts.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use slot_ui::lettering::{self, Size};
use slot_ui::text::{label_font, set_pixel, Layout};
use slot_ui::{
    check_box_face, check_face, chosen_detail_face, chosen_heading_face, footer_ink, heading_face,
    headline_face, hud_word, menu_detail_face, quick_warning_value_face, series_header_face,
    series_emblem, series_header_name, series_header_room, sheet_header_face, sheet_mark_face,
    toast_face, trophy_badge_face, trophy_plate_face, trophy_plate_rect, Canvas, Emblem, TexId,
    Toast, TrophyLook, UndoFace,
};

/// The style is one switch for the whole process: a test holds the lock while it draws.
static STYLE: Mutex<()> = Mutex::new(());

fn styled<R>(pixel: bool, f: impl FnOnce() -> R) -> R {
    let _guard = STYLE.lock().unwrap_or_else(PoisonError::into_inner);
    set_pixel(pixel);
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    set_pixel(false);
    out.unwrap_or_else(|e| std::panic::resume_unwind(e))
}

type Rgb = [u8; 3];

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2], f.rgba[i + 3]]
}

fn colours(rgba: &[u8]) -> HashSet<Rgb> {
    rgba.chunks_exact(4)
        .filter(|p| p[3] == 255)
        .map(|p| [p[0], p[1], p[2]])
        .collect()
}

/// Anything the eye calls yellow, gold, amber or beige.
fn yellow([r, g, b]: Rgb) -> bool {
    let (r, g, b) = (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max < 0.4 || max - min < 0.2 * max || max != r {
        return false;
    }
    (25.0..=65.0).contains(&(60.0 * (g - b) / (max - min)))
}

/// The golds of a finished game's check.
fn check_golds() -> HashSet<Rgb> {
    let golds: HashSet<Rgb> = colours(&check_face(1).rgba)
        .into_iter()
        .filter(|c| yellow(*c))
        .collect();
    assert_eq!(golds.len(), 3, "light, plain, shade: {golds:?}");
    golds
}

/// Every face with something yellow on it.
fn golden() -> Vec<(String, UndoFace)> {
    let mut out: Vec<(String, UndoFace)> = Vec::new();
    for (name, word) in [("Terminés", "SUCCÈS"), ("Completed", "ACHIEVEMENTS")] {
        for cw in [640.0, 720.0] {
            let header = series_header_face(name, Some(Emblem::Finished), cw);
            out.push((format!("header {name} {cw}"), header));
        }
        for unlocked in [0, 3, 7] {
            let sheet = sheet_header_face(word, unlocked, 7);
            out.push((format!("sheet {word} {unlocked}"), sheet));
        }
    }
    out.push(("header without an emblem".into(), series_header_face("Kirby", None, 640.0)));
    for (unlocked, sparkle) in [(0, None), (3, None), (38, None), (38, Some(4)), (38, Some(8))] {
        let plate = trophy_plate_face(unlocked, 38, sparkle);
        out.push((format!("counter {unlocked} {sparkle:?}"), plate));
    }
    for look in [TrophyLook::Outline, TrophyLook::Gold, TrophyLook::Full] {
        out.push((format!("badge {look:?}"), trophy_badge_face(look)));
    }
    out.push(("unlocked mark".into(), sheet_mark_face(true)));
    for lit in [false, true] {
        out.push((format!("ticked box, lit {lit}"), check_box_face(true, lit)));
        let warning = quick_warning_value_face("Missing", lit);
        out.push((format!("warning value, lit {lit}"), warning));
    }
    out
}

#[test]
fn everything_yellow_is_in_the_finished_checks_gold() {
    styled(true, || {
        let golds = check_golds();
        let mut wrong = Vec::new();
        for (what, f) in golden() {
            let yellows: HashSet<Rgb> = colours(&f.rgba).into_iter().filter(|c| yellow(*c)).collect();
            if yellows.is_empty() {
                wrong.push(format!("{what}: no gold at all"));
            }
            let other: Vec<_> = yellows.difference(&golds).collect();
            if !other.is_empty() {
                wrong.push(format!("{what}: {other:02x?}"));
            }
        }
        assert!(wrong.is_empty(), "other golds:\n{}", wrong.join("\n"));
    });
}

/// The alert's icon has soft edges: its flat inside is what is in the check's gold.
#[test]
fn an_alerts_icon_is_in_the_finished_checks_gold() {
    styled(true, || {
        let toast = toast_face(Toast::RaSignOutFailed);
        let mut count: HashMap<Rgb, usize> = HashMap::new();
        for p in toast.rgba.chunks_exact(4).filter(|p| p[3] == 255) {
            let c = [p[0], p[1], p[2]];
            if yellow(c) {
                *count.entry(c).or_default() += 1;
            }
        }
        let most = count.iter().max_by_key(|(_, n)| **n).expect("a yellow icon").0;
        assert_eq!(*most, CHECK_INK, "{most:02x?}");
    });
}

/// `text` alone in the titles' letters: the pixels of its letters, from its first column and
/// its capitals' top row, with their colour.
fn title_letters(text: &str, ink: Rgb) -> Vec<(i32, i32, Rgb)> {
    let size = Size::T3X2;
    let layout: Layout = lettering::fit_verbatim_at(text, f32::INFINITY, size);
    let (w, h) = (lettering::advance_px(size, text) + 4, 64);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    lettering::draw(&mut rgba, w, h, &layout, size, ink, Some(0.0));
    let top = lettering::cap_top(size, h, 1);
    let mut out = Vec::new();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            let c = [rgba[i], rgba[i + 1], rgba[i + 2]];
            if rgba[i + 3] == 255 && c != [0, 0, 0] {
                out.push((x, y - top, c));
            }
        }
    }
    out
}

/// Where `f` shows `text` in the titles' letters, every pixel of them.
fn title_at(f: &UndoFace, text: &str, ink: Rgb) -> Option<(i32, i32)> {
    let letters = title_letters(text, ink);
    let shown = |x: i32, y: i32, c: Rgb| {
        (0..f.w as i32).contains(&x)
            && (0..f.h as i32).contains(&y)
            && px(f, x as u32, y as u32) == [c[0], c[1], c[2], 255]
    };
    (0..f.h as i32)
        .flat_map(|y| (0..f.w as i32).map(move |x| (x, y)))
        .find(|(dx, dy)| letters.iter().all(|(x, y, c)| shown(x + dx, y + dy, *c)))
}

const WHITE: Rgb = [0xff, 0xff, 0xff];
/// The finished check's own gold.
const CHECK_INK: Rgb = [0xff, 0xd2, 0x3f];

#[test]
fn headings_the_clock_and_the_counts_are_in_the_titles_letters() {
    styled(true, || {
        let mut wrong = Vec::new();
        let mut check = |what: &str, f: &UndoFace, text: &str, inks: &[Rgb]| {
            if !inks.iter().any(|ink| title_at(f, text, *ink).is_some()) {
                wrong.push(what.to_string());
            }
        };
        // The status bar's ink on a dark ground and on a light one.
        for ink in [footer_ink(false), footer_ink(true)] {
            for text in ["20:41", "8:41 PM", "68%", "100%"] {
                check(&format!("{text} in {ink:02x?}"), &hud_word(text, ink), text, &[ink]);
            }
        }
        let whites = [WHITE, [0xf6, 0xf4, 0xef], [0xf5, 0xf2, 0xef]];
        for (name, upper) in [("Terminés", "TERMINÉS"), ("Completed", "COMPLETED"), ("Kirby", "KIRBY")] {
            for cw in [640.0, 720.0] {
                check(name, &series_header_face(name, None, cw), upper, &whites);
            }
        }
        for text in ["12", "/", "38"] {
            check(&format!("counter's {text}"), &trophy_plate_face(12, 38, None), text, &whites);
        }
        for word in ["SUCCÈS", "ACHIEVEMENTS"] {
            let f = sheet_header_face(word, 3, 7);
            check(word, &f, word, &whites);
            check(&format!("{word}'s count"), &f, "3 / 7", &whites);
        }
        for title in ["MISES À JOUR DISPONIBLES", "UPDATE AVAILABLE"] {
            check(title, &headline_face(title), title, &whites);
        }
        assert!(wrong.is_empty(), "not in the titles' letters: {wrong:?}");
    });
}

/// The accent of SUCCÈS, measured: three rows of the font's pixels, all of them in the face,
/// and a free one between it and its letter.
#[test]
fn the_accent_of_succes_stands_clear_of_its_letter() {
    styled(true, || {
        let with = sheet_header_face("SUCCÈS", 3, 7);
        let without = sheet_header_face("SUCCES", 3, 7);
        assert_eq!((with.w, with.h), (without.w, without.h));
        let light = |f: &UndoFace, x: u32, y: u32| {
            let p = px(f, x, y);
            p[3] == 255 && p[..3].iter().all(|c| *c > 0xa0)
        };
        // What the accent alone adds.
        let accent: Vec<(u32, u32)> = (0..with.h)
            .flat_map(|y| (0..with.w).map(move |x| (x, y)))
            .filter(|&(x, y)| light(&with, x, y) && !light(&without, x, y))
            .collect();
        let rows: HashSet<u32> = accent.iter().map(|p| p.1).collect();
        let cols: HashSet<u32> = accent.iter().map(|p| p.0).collect();
        assert!(rows.len() >= 6, "the accent is {} rows tall", rows.len());
        assert!(cols.len() >= 8, "the accent is {} columns wide", cols.len());
        // Down from the accent's last row to its letter's first: two rows without a light pixel.
        let last = *rows.iter().max().unwrap();
        let letter = (last + 1..with.h)
            .find(|y| cols.iter().any(|x| light(&with, *x, *y)))
            .expect("the letter under the accent");
        assert_eq!(letter - last - 1, 2, "between the accent and its letter");
    });
}

/// A title on two lines is cut where the lines come out closest, never with one word left over.
#[test]
fn a_long_title_is_cut_in_the_middle() {
    styled(true, || {
        let font = label_font().unwrap();
        for title in [
            "Teenage Mutant Ninja Turtles IV Turtles in Time",
            "The Legend of Zelda - A Link to the Past & Four Swords",
            "Castlevania - Aria of Sorrow & Harmony of Dissonance",
            "Mario & Luigi - Superstar Saga et les sbires de Bowser",
        ] {
            let layout = lettering::fit_title(font, title, 560.0, 24.0, 14.0);
            assert_eq!(layout.lines.len(), 2, "{title}: {:?}", layout.lines);
            let size = layout.lettering.unwrap();
            let words: Vec<String> = title.to_uppercase().split_whitespace().map(String::from).collect();
            let longer = |i: usize| {
                let of = |w: &[String]| lettering::advance_px(size, &w.join(" "));
                of(&words[..i]).max(of(&words[i..]))
            };
            let best = (1..words.len() - 1).map(longer).min().unwrap();
            let shown = layout.lines[0].split_whitespace().count();
            assert_eq!(longer(shown), best, "{:?}", layout.lines);
        }
        let tmnt = "Teenage Mutant Ninja Turtles IV Turtles in Time";
        let layout = lettering::fit_title(font, tmnt, 560.0, 24.0, 14.0);
        assert_eq!(layout.lines, ["TEENAGE MUTANT NINJA", "TURTLES IV TURTLES IN TIME"]);
    });
}

fn digest(f: &UndoFace) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let bytes = f.w.to_le_bytes().into_iter().chain(f.h.to_le_bytes());
    for b in bytes.chain(f.rgba.iter().copied()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The normal style's faces, as the code before the one gold drew them.
const NORMAL_BEFORE: u64 = 0x5f0f038d63caf728;

#[test]
fn the_normal_style_keeps_its_faces() {
    styled(false, || {
        let mut faces = golden();
        for text in ["20:41", "68%"] {
            faces.push((text.into(), hud_word(text, WHITE)));
        }
        faces.push(("update".into(), headline_face("MISES À JOUR DISPONIBLES")));
        let mut all = 0u64;
        for (what, f) in &faces {
            println!("{what}: {:#018x}", digest(f));
            all = all.rotate_left(5) ^ digest(f);
        }
        assert_eq!(all, NORMAL_BEFORE, "{all:#018x}");
    });
}

/// The Studio list's chosen row: its name and its value in the check's gold in the pixel style,
/// and the same faces as the other rows' in the normal one.
#[test]
fn the_studios_chosen_row_is_in_the_finished_checks_gold() {
    type Drawn = fn(&str) -> UndoFace;
    let rows: [(Drawn, Drawn); 2] = [
        (chosen_heading_face, heading_face),
        (chosen_detail_face, menu_detail_face),
    ];
    for (chosen, plain) in rows {
        for text in ["Shell Color", "Automatic"] {
            styled(true, || {
                let mut inks = colours(&chosen(text).rgba);
                inks.remove(&[0, 0, 0]);
                assert_eq!(inks, check_golds(), "{text}");
                assert!(!colours(&plain(text).rgba).iter().any(|c| yellow(*c)), "{text}");
            });
            styled(false, || assert_eq!(chosen(text).rgba, plain(text).rgba, "{text}"));
        }
    }
}

/// The columns and rows of the pixels `hit`: left, top, right, bottom, all of them inside.
fn bounds(f: &UndoFace, hit: impl Fn(u32, u32, [u8; 4]) -> bool) -> [u32; 4] {
    let at: Vec<(u32, u32)> = (0..f.h)
        .flat_map(|y| (0..f.w).map(move |x| (x, y)))
        .filter(|&(x, y)| hit(x, y, px(f, x, y)))
        .collect();
    let (xs, ys) = (at.iter().map(|p| p.0), at.iter().map(|p| p.1));
    [xs.clone().min().unwrap(), ys.clone().min().unwrap(), xs.max().unwrap(), ys.max().unwrap()]
}

/// 20:53 must never read 28:53: the 0 is open where the 8 has its bar, and is not the O.
#[test]
fn a_zero_is_neither_an_eight_nor_an_o() {
    let of = |c: char| -> HashSet<(i32, i32)> {
        lettering::glyph_pixels(lettering::Face::Tall, c).into_iter().collect()
    };
    let (zero, eight, o) = (of('0'), of('8'), of('O'));
    assert!((3..7).all(|y| (2..4).all(|x| !zero.contains(&(x, y)))), "the 0 is not open");
    assert!(zero.symmetric_difference(&eight).count() >= 12);
    assert_ne!(zero, o);
}

/// The clock ends on its own shadow: nothing pushes it off the footer's margin.
#[test]
fn the_clocks_face_ends_with_its_shadow() {
    styled(true, || {
        let f = hud_word("20:53", WHITE);
        let [left, _, right, _] = bounds(&f, |_, _, p| p[3] == 255 && p[..3] != [0, 0, 0]);
        assert_eq!((left, f.w - 1 - right), (0, 2));
    });
}

/// The counter: as much ground before the trophy as after the count, the two on one middle.
#[test]
fn the_counter_sits_in_the_middle_of_its_frame() {
    styled(true, || {
        for (unlocked, total) in [(3, 7), (38, 38), (0, 112)] {
            let f = trophy_plate_face(unlocked, total, None);
            let inside = |x: u32, y: u32| (6..f.w - 6).contains(&x) && y < 34;
            let [left, top, _, bottom] = bounds(&f, |x, y, p| {
                inside(x, y) && yellow([p[0], p[1], p[2]])
            });
            let light = |p: [u8; 4]| p[..3].iter().all(|c| *c > 0xa0);
            let [_, digits_top, right, digits_bottom] =
                bounds(&f, |x, y, p| inside(x, y) && x > 40 && light(p));
            // The trophy has its rim, two wide, and the count its shadow, as wide.
            assert_eq!(left, f.w - 1 - right, "{unlocked}/{total}");
            assert_eq!(top + bottom, digits_top + digits_bottom, "{unlocked}/{total}");
        }
    });
}

/// A series' emblem and its name are on one middle.
#[test]
fn an_emblem_is_on_its_names_middle() {
    styled(true, || {
        for name in ["Terminés", "Completed"] {
            let f = series_header_face(name, Some(Emblem::Finished), 640.0);
            let without = series_header_face("Completed", None, 640.0);
            let inside = |x: u32, y: u32| (8..f.w - 8).contains(&x) && y < 34;
            let ground = |p: [u8; 4]| p[..3] == [0x1a, 0x1a, 0x1d];
            let [_, top, _, bottom] = bounds(&f, |x, y, p| inside(x, y) && x < 33 + 28 && !ground(p));
            let light = |p: [u8; 4]| p[..3].iter().all(|c| *c > 0xa0);
            let [_, cap, _, base] = bounds(&without, |x, y, p| x > 8 && y < 34 && light(p));
            assert_eq!(top + bottom, cap + base, "{name}");
        }
    });
}

/// SUCCÈS and its count are two groups: more room between them than around the slash.
#[test]
fn the_sheets_count_stands_apart_from_its_word() {
    styled(true, || {
        for word in ["SUCCÈS", "ACHIEVEMENTS"] {
            let f = sheet_header_face(word, 3, 7);
            let inks = [[0xf6, 0xf4, 0xef]];
            let word_x = title_at(&f, word, inks[0]).expect(word).0;
            let count_x = title_at(&f, "3 / 7", inks[0]).expect("the count").0;
            let word_end = word_x + lettering::pen_px(Size::T3X2, word) as i32;
            let slash = lettering::pen_px(Size::T3X2, "3 /") - lettering::pen_px(Size::T3X2, "3")
                - lettering::pen_px(Size::T3X2, "/");
            assert!(count_x - word_end >= slash as i32 + 6, "{word}: {}", count_x - word_end);
        }
    });
}

/// The heading's trophy keeps its rim whole, under its foot as above its cup.
#[test]
fn the_sheets_trophy_keeps_its_rim() {
    styled(true, || {
        for unlocked in [0, 3, 7] {
            let f = sheet_header_face("SUCCÈS", unlocked, 7);
            let of = |ink: Rgb| bounds(&f, |x, _, p| x < 30 && p[..3] == ink && p[3] == 255);
            let gold = bounds(&f, |x, _, p| x < 30 && yellow([p[0], p[1], p[2]]));
            let rim = of([0x2b, 0x1d, 0x00]);
            assert_eq!((rim[1] + 2, rim[3]), (gold[1], gold[3] + 2), "{unlocked}");
            assert_eq!((rim[0] + 2, rim[2]), (gold[0], gold[2] + 2), "{unlocked}");
        }
    });
}

/// Beside the trophy counter, on the narrowest canvas, the header still names every series but
/// the longest one, and Zelda beside two totals of three wide figures.
#[test]
fn the_counter_leaves_the_series_names_whole() {
    let table = include_str!("../../slot-store/data/series.txt");
    let mut names: Vec<&str> = table
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(name, _)| name.trim()))
        .filter(|name| !name.is_empty())
        .collect();
    names.extend(["Completed", "Terminés"]);
    assert!(names.len() >= 98);
    styled(true, || {
        let mut cut = Vec::new();
        for (unlocked, total) in [(0, 40), (12, 112), (100, 112), (200, 200), (200, 250)] {
            let plate = trophy_plate_face(unlocked, total, None);
            for cw in [640.0, 720.0] {
                let canvas = Canvas { w: cw, h: 480.0 };
                let at = trophy_plate_rect(canvas, (TexId::from_raw(1), plate.w, plate.h))[0];
                let room = series_header_room(cw, Some(cw - at));
                for name in &names {
                    let emblem = match *name {
                        "Completed" | "Terminés" => Some(Emblem::Finished),
                        n => series_emblem(n),
                    };
                    if series_header_name(name, emblem, room).ends_with('\u{2026}') {
                        cut.push(format!("{name}, {unlocked}/{total} on {cw}"));
                    }
                }
            }
        }
        cut.retain(|c| {
            let longest = c.starts_with("Teenage Mutant") && !c.contains("/40 ");
            let zelda = c.starts_with("The Legend of Zelda") && c.contains(", 200/");
            !(c.ends_with("on 640") && (longest || zelda))
        });
        assert!(cut.is_empty(), "cut: {cut:#?}");
    });
}
