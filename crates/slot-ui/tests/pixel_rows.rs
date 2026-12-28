//! Pixel mode's menu rows at 640 and 720 wide, in French and English: a value is never scaled
//! and never runs into its label, whatever value the row shows (a key's binding with its
//! clash mark included). Pixel mode and the language are one switch for the whole process,
//! so these tests have a file of their own and take turns.

use std::sync::{Mutex, PoisonError};

use slot_ui::i18n::{set_lang, Lang};
use slot_ui::lettering::{gap_px, pen_px, Size};
use slot_ui::text::set_pixel;
use slot_ui::{
    quick_label_cuts, quick_label_face, quick_list_label_cuts, quick_list_label_face,
    quick_name_cuts, quick_name_face, quick_value_face, quick_warning_value_face, AchievementSheet,
    Canvas, CheckLine, CheckList, Draw, NetLine, NetworkList, QuickMenu, QuickMenuFaces, QuickRow,
    QuickValue, SheetLine, TexId, UndoFace, MENU_PAD,
};

static TURN: Mutex<()> = Mutex::new(());

type Pair = [(TexId, u32, u32); 2];

const LABEL: usize = 10_000;
const VALUE: usize = 30_000;
const BOUND: usize = 50_000;
/// A key's bindings, the widest ones a player can make, and the word while one is recorded.
const BINDINGS: [&str; 5] = [
    "Recording",
    "START+RIGHT",
    "MENU+RIGHT",
    "SEL+START",
    "None",
];

fn id(n: usize) -> TexId {
    TexId::from_raw(n)
}

fn pair(base: usize, f: impl Fn(bool) -> UndoFace) -> Pair {
    [false, true].map(|lit| {
        let face = f(lit);
        (id(base + lit as usize), face.w, face.h)
    })
}

fn faces() -> QuickMenuFaces {
    let legend = [(id(400), 70); 8];
    QuickMenuFaces {
        labels: QuickRow::ALL
            .iter()
            .enumerate()
            .map(|(i, r)| pair(LABEL + 2 * i, |lit| quick_label_face(*r, lit)))
            .collect(),
        label_cuts: QuickRow::ALL.iter().map(|r| quick_label_cuts(*r)).collect(),
        pointer: (id(700), 18, 40),
        values: QuickValue::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| pair(VALUE + 2 * i, |lit| quick_value_face(v.text(), lit)))
            .collect(),
        legend,
        legend_light: legend,
        descriptions: [(id(410), 300, 44), (id(411), 340, 44)],
        language_heading: (id(412), 200, 40),
        name_pointer: (id(701), 32, 48),
    }
}

/// The bindings' faces, plain then with the clash mark.
fn binding_faces() -> Vec<Pair> {
    let plain = BINDINGS
        .iter()
        .enumerate()
        .map(|(i, t)| pair(BOUND + 2 * i, |lit| quick_value_face(t, lit)));
    let clash = BINDINGS
        .iter()
        .enumerate()
        .map(|(i, t)| pair(BOUND + 100 + 2 * i, |lit| quick_warning_value_face(t, lit)));
    plain.chain(clash).collect()
}

fn menu<'a>(
    faces: &'a QuickMenuFaces,
    row: QuickRow,
    value: Option<QuickValue>,
    bound: Option<&'a [Option<Pair>]>,
    w: f32,
) -> QuickMenu<'a> {
    let mut values = [None; QuickRow::ALL.len()];
    values[row.index()] = value;
    QuickMenu {
        row,
        hidden: &[],
        off: &[],
        values,
        clock: None,
        wallpaper: None,
        networks: None,
        romm: [None; 4],
        sync: [None; 3],
        kid_shelf: None,
        nickname: None,
        ra: None,
        boot_screen: None,
        faces: Some(faces),
        ground: None,
        palette: None,
        gba_bezel: None,
        gb_bezel: None,
        gbc_bezel: None,
        bezel: None,
        gba_overlay: None,
        gb_overlay: None,
        gbc_overlay: None,
        overlay: None,
        bound,
        description: None,
        over_game: false,
        footer_top: 480.0,
        canvas: Canvas { w, h: 480.0 },
    }
}

/// The space a value keeps from its label (`QUICK_VALUE_GAP`).
const VALUE_GAP: f32 = 24.0;

#[test]
fn contrast_makes_the_settings_panel_opaque() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    for pixel in [false, true] {
        set_pixel(pixel);
        let faces = faces();
        let mut m = menu(&faces, QuickRow::HighContrast, Some(QuickValue::On), None, 640.0);
        let mut draw = Vec::new();
        for over_game in [false, true] {
            m.over_game = over_game;
            m.footer_top = 428.0;
            draw.clear();
            m.draw_with_accessibility(true, true, &mut draw);
            assert!(matches!(draw.first(), Some(Draw::Rect {
                x: 0.0, y: 0.0, w: 640.0, h: 428.0, colour: [0.0, 0.0, 0.0, 1.0]
            })));
        }
    }
    set_pixel(false);
}

#[test]
fn larger_text_enlarges_the_label_and_value_without_colliding() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    for pixel in [false, true] {
        set_pixel(pixel);
        for lang in [Lang::En, Lang::Fr] {
            set_lang(lang);
            let faces = faces();
            let m = menu(&faces, QuickRow::LargeText, Some(QuickValue::On), None, 640.0);
            let [label, value] = [faces.labels[QuickRow::LargeText.index()][1], faces.values[QuickValue::On.index()][1]];
            let mut draw = Vec::new();
            m.draw_with_large_text(true, &mut draw);
            let bounds = |face: (TexId, u32, u32)| {
                draw.iter().find_map(|d| match *d {
                    Draw::Tex { x, w, h, tex, .. } if tex == face.0 => Some((x, w, h)),
                    _ => None,
                }).unwrap()
            };
            let (x, w, h) = bounds(label);
            let (value_x, _, value_h) = bounds(value);
            assert!(h > label.2 as f32 && value_h > value.2 as f32);
            assert!(x + w <= value_x);
        }
    }
    set_lang(Lang::En);
    set_pixel(false);
}

/// Where the row in hand's label ends on screen (its ink, its cut or its last dot, shadows
/// included) and where its value's ink starts, and whether the value is drawn at its face's
/// own size.
fn measure(out: &[Draw], label: TexId, value: (TexId, u32, u32)) -> Option<(f32, f32, bool)> {
    let pad = MENU_PAD as f32;
    let (mut end, mut start, mut row) = (None, None, None);
    for d in out {
        match *d {
            Draw::Tex {
                x, y, w, h, tex, ..
            } if tex == label => {
                end = Some(x + w - pad);
                row = Some((x, y, h));
            }
            Draw::Part {
                x, y, w, h, tex, ..
            } if tex == label => {
                end = Some(x + w);
                row = Some((x, y, h));
            }
            Draw::Tex { x, w, h, tex, .. } if tex == value.0 => {
                start = Some((x + pad, w == value.1 as f32 && h == value.2 as f32));
            }
            _ => {}
        }
    }
    let (start, whole) = start?;
    let dots = row.map_or(0.0, |(lx, ly, lh)| dots_end(out, lx, ly, lh, start));
    Some((end?.max(dots), start, whole))
}

/// The right edge of the dots drawn in the label's band, between its left edge and `before`.
fn dots_end(out: &[Draw], left: f32, top: f32, h: f32, before: f32) -> f32 {
    dot_rects(out, left, top, h, before)
        .map(|[x, _, w, _]| x + w)
        .fold(0.0, f32::max)
}

/// The font pixels of the dots in the label's band: `[x, y, w, h]`, shadows included.
fn dot_rects<'a>(
    out: &'a [Draw],
    left: f32,
    top: f32,
    h: f32,
    before: f32,
) -> impl Iterator<Item = [f32; 4]> + 'a {
    out.iter().filter_map(move |d| match *d {
        Draw::Rect { x, y, w, h: rh, .. }
            if w == 2.0 && rh == 2.0 && x >= left && x < before && y >= top && y < top + h =>
        {
            Some([x, y, w, rh])
        }
        _ => None,
    })
}

/// Every pen width where `text`, as `size` draws it, ends after a whole letter.
fn letter_ends(text: &str, size: Size) -> Vec<u32> {
    let line = text
        .to_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    line.char_indices()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(at, ch)| pen_px(size, &line[..at + ch.len_utf8()]))
        .collect()
}

/// The rows whose value comes from a face of its own rather than a [`QuickValue`].
const FIELD_ROWS: [QuickRow; 27] = [
    QuickRow::DateTime,
    QuickRow::Wallpaper,
    QuickRow::Wifi,
    QuickRow::Networks,
    QuickRow::Romm,
    QuickRow::RommServer,
    QuickRow::RommPairedServer,
    QuickRow::RommPort,
    QuickRow::RommStatus,
    QuickRow::SyncLink,
    QuickRow::SyncPeers,
    QuickRow::SyncNow,
    QuickRow::KidShelf,
    QuickRow::Nickname,
    QuickRow::Ra,
    QuickRow::RaAccount,
    QuickRow::BootScreen,
    QuickRow::Palette,
    QuickRow::GbPalette,
    QuickRow::GbaBezel,
    QuickRow::GbBezel,
    QuickRow::GbcBezel,
    QuickRow::Bezel,
    QuickRow::GbaOverlay,
    QuickRow::GbOverlay,
    QuickRow::GbcOverlay,
    QuickRow::Overlay,
];

/// `menu` with `value` in every face-of-its-own slot and as the row's binding.
fn every_slot<'a>(mut menu: QuickMenu<'a>, value: Pair) -> QuickMenu<'a> {
    let v = Some(value);
    menu.clock = v;
    menu.wallpaper = v;
    menu.networks = v;
    menu.romm = [v; 4];
    menu.sync = [v; 3];
    menu.kid_shelf = v;
    menu.nickname = v;
    menu.ra = v;
    menu.boot_screen = v;
    menu.palette = v;
    menu.gba_bezel = v;
    menu.gb_bezel = v;
    menu.gbc_bezel = v;
    menu.bezel = v;
    menu.gba_overlay = v;
    menu.gb_overlay = v;
    menu.gbc_overlay = v;
    menu.overlay = v;
    menu
}

#[test]
fn no_row_in_hand_runs_its_value_into_its_label_in_pixel_mode() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_pixel(true);
    let mut faults = Vec::new();
    let mut checked = 0;
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        let faces = faces();
        let mut others = binding_faces();
        // A name the player gave: the longest a value can be.
        others.push(pair(BOUND + 300, |lit| {
            quick_value_face(&"M".repeat(60), lit)
        }));
        for w in [640.0, 720.0] {
            for (i, &row) in QuickRow::ALL.iter().enumerate() {
                let label = id(LABEL + 2 * i + 1);
                let ends = letter_ends(&slot_ui::i18n::tr(row.label()), Size::T3X2);
                let mut check = |out: &[Draw], value: Pair, what: &str| {
                    let Some((end, start, whole)) = measure(out, label, value[1]) else {
                        faults.push(format!("{lang:?} {w} {row:?} [{what}]: missing face"));
                        return;
                    };
                    checked += 1;
                    if !whole || start - end < VALUE_GAP {
                        faults.push(format!(
                            "{lang:?} {w} {row:?} [{what}]: {} px, {}",
                            start - end,
                            if whole { "whole" } else { "scaled" }
                        ));
                    }
                    let cut = out.iter().find_map(|d| match *d {
                        Draw::Part { w, tex, .. } if tex == label => Some(w),
                        _ => None,
                    });
                    let kept = cut.map(|c| (c - MENU_PAD as f32) as u32);
                    if kept.is_some_and(|k| !ends.contains(&k)) {
                        faults.push(format!("{lang:?} {w} {row:?} [{what}]: cut in a letter"));
                    }
                };
                for (k, v) in QuickValue::ALL.iter().enumerate() {
                    let f = faces.values[k];
                    let mut bound = vec![None; QuickRow::ALL.len()];
                    bound[i] = Some(f);
                    let mut out = Vec::new();
                    every_slot(menu(&faces, row, Some(*v), Some(&bound), w), f).draw(&mut out);
                    check(&out, f, v.text());
                }
                if !row.binds() && !FIELD_ROWS.contains(&row) {
                    // Its value is only ever one of the menu's own words, all measured above.
                    continue;
                }
                for (k, b) in others.iter().enumerate() {
                    let mut bound = vec![None; QuickRow::ALL.len()];
                    bound[i] = Some(*b);
                    let mut out = Vec::new();
                    every_slot(menu(&faces, row, None, Some(&bound), w), *b).draw(&mut out);
                    let what = match k {
                        10 => "player's name".to_string(),
                        k => format!("{}{}", ["", "! "][k / 5], BINDINGS[k % 5]),
                    };
                    check(&out, *b, &what);
                }
            }
        }
    }
    set_pixel(false);
    assert!(checked > 10_000, "only {checked} rows measured");
    assert!(
        faults.is_empty(),
        "{} rows:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

#[test]
fn narrow_french_lists_scroll_the_name_and_keep_the_value_at_its_size() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_lang(Lang::Fr);
    set_pixel(true);
    let title = "Échapper au dernier gardien et réveiller le château oublié";
    let label = pair(LABEL, |lit| quick_list_label_face(title, lit));
    let points = pair(VALUE, |lit| quick_value_face("25", lit));
    let flag = pair(VALUE, |lit| quick_value_face("On", lit));
    let mark = (id(700), 26, 26);
    let canvas = Canvas { w: 640.0, h: 480.0 };
    let mut achievements = Vec::new();
    let sheet = AchievementSheet {
        header: None,
        lines: &[SheetLine {
            badge: Some(mark),
            title: label,
            cuts: quick_list_label_cuts(title),
            points,
            unlocked: true,
        }],
        marks: Some([mark; 2]),
        selected: 0,
        description: None,
        pointer: None,
        ground: None,
        over_game: false,
        canvas,
    };
    sheet.draw_at(&mut achievements, 0);

    let mut cheats = Vec::new();
    let list = NetworkList {
        lines: &[NetLine {
            label,
            cuts: quick_list_label_cuts(title),
            value: Some(flag),
            lock: false,
            bars: None,
        }],
        icons: None,
        selected: 0,
        message: None,
        pointer: None,
        ground: None,
        canvas,
    };
    list.draw_with_scrolling_label(&mut cheats, 0);
    let mut later_achievements = Vec::new();
    let mut later_cheats = Vec::new();
    sheet.draw_at(&mut later_achievements, 2000);
    list.draw_with_scrolling_label(&mut later_cheats, 2000);
    set_pixel(false);

    for (out, later, value, gap) in [
        (&achievements, &later_achievements, points[1], 12.0),
        (&cheats, &later_cheats, flag[1], 24.0),
    ] {
        let (end, start, whole) = measure(out, label[1].0, value).expect("label and value");
        assert!(whole && start - end >= gap);
        assert!(out
            .iter()
            .any(|d| matches!(*d, Draw::Part { tex, w, h, uv, .. }
            if tex == label[1].0 && h == label[1].2 as f32
                && w.fract() == 0.0 && (w - uv[2] * label[1].1 as f32).abs() < 0.001)));
        assert_eq!(measure(later, label[1].0, value), Some((end, start, whole)));
        let source = |draws: &[Draw]| {
            draws
                .iter()
                .find_map(|d| match d {
                    Draw::Part { tex, uv, .. } if *tex == label[1].0 => Some(uv[0]),
                    _ => None,
                })
                .expect("scrollable label")
        };
        assert!(source(later) > source(out));
    }
}

#[test]
fn a_long_wallpaper_name_stays_inside_the_narrow_pixel_menu() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_lang(Lang::Fr);
    set_pixel(true);
    let faces = faces();
    let row = QuickRow::Wallpaper;
    let wallpaper = pair(BOUND, |lit| quick_value_face(&"M".repeat(60), lit));
    let nickname = "W".repeat(29);
    let nickname_face = quick_value_face(&nickname, true);
    assert_eq!(
        nickname_face.w,
        2 * MENU_PAD + slot_ui::lettering::advance_px(slot_ui::lettering::Size::T2X2, &nickname)
    );
    let mut menu = menu(&faces, row, None, None, 640.0);
    menu.wallpaper = Some(wallpaper);
    let mut out = Vec::new();
    menu.draw(&mut out);
    set_pixel(false);
    let (end, start, whole) = measure(&out, id(LABEL + 2 * row.index() + 1), wallpaper[1])
        .expect("wallpaper label and value");
    assert!(start > 52.0 && start - end >= 24.0 && whole);
}

#[test]
fn recording_at_640_leaves_room_for_the_entire_ellipsis() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_lang(Lang::Fr);
    set_pixel(true);
    let faces = faces();
    let row = QuickRow::ScFastForwardToggle;
    let binding = pair(BOUND, |lit| quick_warning_value_face("Recording", lit));
    let mut bound = vec![None; QuickRow::ALL.len()];
    bound[row.index()] = Some(binding);
    let mut out = Vec::new();
    menu(&faces, row, None, Some(&bound), 640.0).draw(&mut out);
    set_pixel(false);
    let label = id(LABEL + 2 * row.index() + 1);
    let (end, start, whole) = measure(&out, label, binding[1]).expect("label and recording");
    let right_dot = out
        .iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, w, h, .. } if x >= end - 8.0 && w == 2.0 && h == 2.0 => Some(x + w),
            _ => None,
        })
        .reduce(f32::max)
        .expect("ellipsis");
    assert!(whole && start - right_dot >= 24.0);
}

/// Checks a name drawn cut short: its face keeps whole letters only, on the font's grid, and
/// three dots follow it, drawn whole, `gap` short of its value. Returns what is wrong.
fn cut_short(
    out: &[Draw],
    label: (TexId, u32, u32),
    text: &str,
    size: Size,
    value_start: f32,
    gap: f32,
) -> Result<(), String> {
    let pad = MENU_PAD as f32;
    let (x, y, w) = out
        .iter()
        .find_map(|d| match *d {
            Draw::Part { x, y, w, tex, .. } if tex == label.0 => Some((x, y, w)),
            _ => None,
        })
        .ok_or("the name is not cut")?;
    let k = size.scale as f32;
    let kept = w - pad;
    if w.fract() != 0.0 || kept % k != 0.0 {
        return Err(format!("cut off the font's grid: {w} px shown"));
    }
    if !letter_ends(text, size).contains(&(kept as u32)) {
        return Err(format!("cut inside a letter: {kept} px kept"));
    }
    let dots: Vec<[f32; 4]> = dot_rects(out, x, y, label.2 as f32, value_start).collect();
    // A dot is four font pixels and, under the light inks, four shadow pixels.
    if dots.len() != 3 * 8 {
        return Err(format!("{} dot pixels instead of 24", dots.len()));
    }
    let first = dots.iter().map(|r| r[0]).fold(f32::INFINITY, f32::min);
    let gap_end = x + w + gap_px(size) as f32;
    if first != gap_end {
        return Err(format!("dots start at {first}, the gap ends at {gap_end}"));
    }
    let last = dots.iter().map(|r| r[0] + r[2]).fold(0.0, f32::max);
    if value_start - last < gap {
        return Err(format!("dots {} px from the value", value_start - last));
    }
    Ok(())
}

/// What is drawn, the name's faces, their size, the value's faces, the name and the
/// space the value keeps.
type Case<'a> = (String, Vec<Draw>, Pair, Size, Pair, &'a str, f32);

#[test]
fn a_long_name_in_a_list_ends_after_a_whole_letter_with_three_dots() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_lang(Lang::Fr);
    set_pixel(true);
    let short = "Premier pas";
    let long = "Échapper au dernier gardien et réveiller le château oublié";
    let canvas = Canvas { w: 640.0, h: 480.0 };
    let mark = (id(700), 26, 26);
    let face = |base, text: &str| pair(base, |lit| quick_list_label_face(text, lit));
    let (short_face, long_face) = (face(LABEL, short), face(LABEL + 2, long));
    let points = pair(VALUE, |lit| quick_value_face("25", lit));
    let flag = pair(VALUE + 2, |lit| quick_value_face("On", lit));
    let sheet_line = |title: Pair, text: &str| SheetLine {
        badge: Some(mark),
        title,
        cuts: quick_list_label_cuts(text),
        points,
        unlocked: true,
    };
    let net_line = |label: Pair, text: &str| NetLine {
        label,
        cuts: quick_list_label_cuts(text),
        value: Some(flag),
        lock: false,
        bars: None,
    };
    let sheet_lines = [sheet_line(short_face, short), sheet_line(long_face, long)];
    let net_lines = [net_line(short_face, short), net_line(long_face, long)];
    let sheet = |selected| AchievementSheet {
        header: None,
        lines: &sheet_lines,
        marks: Some([mark; 2]),
        selected,
        description: None,
        pointer: None,
        ground: None,
        over_game: false,
        canvas,
    };
    let list = |selected| NetworkList {
        lines: &net_lines,
        icons: None,
        selected,
        message: None,
        pointer: None,
        ground: None,
        canvas,
    };
    // The collections' names are values' words, a size smaller.
    let name = "Jeux de rôle et d'aventure des années quatre-vingt-dix sur cartouche";
    let name_face = pair(LABEL + 4, |lit| quick_name_face(name, lit));
    let count = pair(VALUE + 4, |lit| quick_name_face("12", lit));
    let check_lines = [CheckLine {
        label: name_face,
        cuts: quick_name_cuts(name),
        count: Some(count),
        on: Some(true),
    }];
    let mut cases: Vec<Case> = Vec::new();
    for (when, ms) in [
        ("still", None),
        ("at 0 ms", Some(0)),
        ("at 2 s", Some(2000)),
    ] {
        let mut out = Vec::new();
        match ms {
            None => sheet(0).draw(&mut out),
            Some(ms) => sheet(0).draw_at(&mut out, ms),
        }
        cases.push((
            format!("unselected achievement {when}"),
            out,
            long_face,
            Size::T3X2,
            points,
            long,
            12.0,
        ));
        let mut out = Vec::new();
        match ms {
            None => list(0).draw(&mut out),
            Some(ms) => list(0).draw_with_scrolling_label(&mut out, ms),
        }
        cases.push((
            format!("unselected cheat {when}"),
            out,
            long_face,
            Size::T3X2,
            flag,
            long,
            24.0,
        ));
    }
    let mut out = Vec::new();
    sheet(1).draw(&mut out);
    cases.push((
        "selected achievement, still".into(),
        out,
        long_face,
        Size::T3X2,
        points,
        long,
        12.0,
    ));
    let mut out = Vec::new();
    list(1).draw(&mut out);
    cases.push((
        "selected cheat, still".into(),
        out,
        long_face,
        Size::T3X2,
        flag,
        long,
        24.0,
    ));
    for selected in [0, 1] {
        let mut out = Vec::new();
        let lines = [check_lines[0].clone(), check_lines[0].clone()];
        CheckList {
            lines: &lines[..],
            boxes: [[mark; 2]; 2],
            selected,
            pointer: None,
            ground: None,
            canvas,
        }
        .draw(&mut out);
        cases.push((
            ["collection", "selected collection"][selected].to_string(),
            out,
            name_face,
            Size::T2X2,
            count,
            name,
            24.0,
        ));
    }
    set_pixel(false);
    let mut faults = Vec::new();
    for (what, out, face, size, value, text, gap) in &cases {
        let lit = what.starts_with("selected") as usize;
        let face = face[lit];
        let Some(start) = out.iter().find_map(|d| match *d {
            Draw::Tex { x, tex, .. } if tex == value[lit].0 => Some(x + MENU_PAD as f32),
            _ => None,
        }) else {
            faults.push(format!("{what}: no value"));
            continue;
        };
        if let Err(e) = cut_short(out, face, text, *size, start, *gap) {
            faults.push(format!("{what}: {e}"));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
