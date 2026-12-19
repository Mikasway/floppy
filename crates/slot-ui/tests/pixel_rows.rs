//! Pixel mode's menu rows at 640 and 720 wide, in French and English: a value is never scaled
//! and never runs into its label, whatever value the row shows (a key's binding with its
//! clash mark included). Pixel mode and the language are one switch for the whole process,
//! so these tests have a file of their own and take turns.

use std::sync::{Mutex, PoisonError};

use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    quick_label_face, quick_list_label_face, quick_value_face, quick_warning_value_face,
    AchievementSheet, Canvas, Draw, NetLine, NetworkList, QuickMenu, QuickMenuFaces, QuickRow,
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
        pointer: (id(700), 18, 40),
        values: QuickValue::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| pair(VALUE + 2 * i, |lit| quick_value_face(v.text(), lit)))
            .collect(),
        legend,
        legend_light: legend,
        descriptions: [(id(410), 300, 44), (id(411), 340, 44)],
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

/// Where the row in hand's label ends on screen (its ink, or its cut) and where its value's
/// ink starts, and whether the value is drawn at its face's own size.
fn measure(out: &[Draw], label: TexId, value: (TexId, u32, u32)) -> Option<(f32, f32, bool)> {
    let pad = MENU_PAD as f32;
    let (mut end, mut start) = (None, None);
    for d in out {
        match *d {
            Draw::Tex { x, w, tex, .. } if tex == label => end = Some(x + w - pad),
            Draw::Part { x, w, tex, .. } if tex == label => end = Some(x + w),
            Draw::Tex { x, w, h, tex, .. } if tex == value.0 => {
                start = Some((x + pad, w == value.1 as f32 && h == value.2 as f32));
            }
            _ => {}
        }
    }
    let (start, whole) = start?;
    Some((end?, start, whole))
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
        let bindings = binding_faces();
        for w in [640.0, 720.0] {
            for (i, &row) in QuickRow::ALL.iter().enumerate() {
                if row.opens() || row.centred() {
                    continue;
                }
                let label = id(LABEL + 2 * i + 1);
                let mut check = |out: &[Draw], value: (TexId, u32, u32), what: &str| {
                    let Some((end, start, whole)) = measure(out, label, value) else {
                        if row.binds() {
                            faults.push(format!("{lang:?} {w} {row:?} [{what}]: missing face"));
                        }
                        return;
                    };
                    checked += 1;
                    if !whole || start - end < 16.0 {
                        faults.push(format!(
                            "{lang:?} {w} {row:?} [{what}]: {} px, {}",
                            start - end,
                            if whole { "whole" } else { "scaled" }
                        ));
                    }
                };
                if row.binds() {
                    for (k, b) in bindings.iter().enumerate() {
                        let mut bound = vec![None; QuickRow::ALL.len()];
                        bound[i] = Some(*b);
                        let mut out = Vec::new();
                        menu(&faces, row, None, Some(&bound), w).draw(&mut out);
                        let what = format!("{}{}", ["", "! "][k / 5], BINDINGS[k % 5]);
                        check(&out, b[1], &what);
                    }
                } else {
                    for (k, v) in QuickValue::ALL.iter().enumerate() {
                        let mut out = Vec::new();
                        menu(&faces, row, Some(*v), None, w).draw(&mut out);
                        let f = faces.values[k][1];
                        check(&out, f, v.text());
                    }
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
            Draw::Rect { x, w, h, .. } if x >= end && w == 4.0 && h <= 4.0 => Some(x + w),
            _ => None,
        })
        .reduce(f32::max)
        .expect("ellipsis");
    assert!(whole && start - right_dot >= 24.0);
}
