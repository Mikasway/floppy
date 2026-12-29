//! The Accessibility page's three settings, on the lists and the panels they reach.

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot_gfx::{Canvas, Draw, TexId};
use slot_ui::readable::{set, Readable};
use slot_ui::{
    draw_menu_ground, net_row_top, net_window, visible_rows, LabelCuts, MenuGround, NetLine, NetworkList, MENU_PAD,
};

/// The style is the whole process's: one test at a time.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

const CANVAS: Canvas = Canvas { w: 640.0, h: 480.0 };
const LARGE: Readable = Readable { large: true, opaque: false, still: false };
const STILL: Readable = Readable { large: false, opaque: false, still: true };

fn id(n: u32) -> TexId {
    TexId::from_raw(n as _)
}

/// A row whose name's letters are `ink` wide.
fn line(at: u32, ink: u32, cuts: LabelCuts, value: bool) -> NetLine {
    let face = |n, w| (id(n), w + 2 * MENU_PAD, 40);
    NetLine {
        label: [face(at * 10 + 1, ink), face(at * 10 + 2, ink)],
        cuts,
        value: value.then(|| [face(at * 10 + 3, 40), face(at * 10 + 4, 40)]),
        lock: false,
        bars: None,
    }
}

fn drawn(lines: &[NetLine], selected: usize, focused_ms: u64) -> Vec<Draw> {
    let pointer = Some((id(9000), 20, 40));
    let list = NetworkList { lines, icons: None, selected, message: None, pointer, ground: None, canvas: CANVAS };
    let mut out = Vec::new();
    list.draw_with_scrolling_label(&mut out, focused_ms);
    out
}

fn of(out: &[Draw], n: u32) -> (f32, f32, f32, f32) {
    out.iter()
        .find_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } | Draw::Part { x, y, w, h, tex, .. } if tex == id(n) => Some((x, y, w, h)),
            _ => None,
        })
        .expect("drawn")
}

#[test]
fn larger_words_grow_in_the_lists_without_touching_each_other() {
    let _turn = turn();
    let lines: Vec<_> = (0..12).map(|at| line(at, 200, LabelCuts::default(), true)).collect();
    let (small, few) = (drawn(&lines, 6, 0), visible_rows(CANVAS));
    assert_eq!(net_window(CANVAS, 12, 6).1, few);
    set(LARGE);
    let out = drawn(&lines, 6, 0);
    let (start, len) = net_window(CANVAS, 12, 6);
    assert!(len < few && len >= 4);
    assert!(net_row_top(CANVAS, 12, 6, start) >= 0.0);
    let (name, value) = (of(&out, 62), of(&out, 64));
    assert_eq!((name.2, name.3), (of(&small, 62).2 * 1.25, 50.0));
    assert_eq!(value.3, 50.0);
    assert!(name.0 + name.2 < value.0 + value.2 / 2.0);
    let under = of(&out, 71);
    assert!(name.1 + name.3 <= under.1, "{name:?} {under:?}");
}

#[test]
fn a_name_too_long_to_grow_whole_grows_as_far_as_it_can() {
    let _turn = turn();
    set(LARGE);
    let out = drawn(&[line(0, 500, LabelCuts::default(), false)], 0, 0);
    let name = of(&out, 2);
    assert!(name.3 > 40.0 && name.3 < 50.0, "{name:?}");
}

#[test]
fn the_pointer_is_in_the_middle_of_its_row_whatever_the_words_size() {
    let _turn = turn();
    for large in [false, true] {
        set(Readable { large, ..Readable::default() });
        for ink in [200, 555] {
            let out = drawn(&[line(0, ink, LabelCuts::default(), false)], 0, 0);
            let (name, pointer) = (of(&out, 2), of(&out, 9000));
            let off = (name.1 + name.3 / 2.0) - (pointer.1 + pointer.3 / 2.0);
            // The pointer bleeds four dots over its row.
            assert!((off - 4.0).abs() <= 0.5, "{large} {ink}: {off}");
        }
    }
}

#[test]
fn without_movement_a_note_turns_its_pages_and_never_glides() {
    let _turn = turn();
    let lines = [line(0, 1400, LabelCuts::typed(), false)];
    let from = |ms| {
        let out = drawn(&lines, 0, ms);
        out.iter().find_map(|d| match d { Draw::Part { uv, .. } => Some((uv[0], uv[0] + uv[2])), _ => None }).unwrap()
    };
    assert_ne!(from(1000), from(2000), "it glides");
    set(STILL);
    assert_eq!(from(0).0, from(2999).0);
    let (mut seen, mut ends) = (from(0).1, 0.0f32);
    for page in 1..4 {
        let (start, end) = from(page * 3000);
        assert!(start <= seen, "words are skipped before page {page}");
        assert_eq!((start, end), from(page * 3000 + 2999));
        seen = end;
        ends = ends.max(end);
    }
    let last = (1400 + MENU_PAD) as f32 / (1400 + 2 * MENU_PAD) as f32;
    assert!((ends - last).abs() < 0.002, "the end is never shown: {ends}");
}

/// Two cheats that begin alike are told apart by their ends.
#[test]
fn without_movement_a_long_pixel_name_is_still_read_to_its_end() {
    let _turn = turn();
    slot_ui::text::set_pixel(true);
    set(STILL);
    let lines = [line(0, 800, LabelCuts::default(), true)];
    let ends = |ms| {
        let out = drawn(&lines, 0, ms);
        out.iter().find_map(|d| match d { Draw::Part { uv, .. } => Some(uv[0] + uv[2]), _ => None })
    };
    let seen: Vec<_> = (0..3).map(|page| ends(page * 3000)).collect();
    slot_ui::text::set_pixel(false);
    let last = (800 + MENU_PAD) as f32 / (800 + 2 * MENU_PAD) as f32;
    assert!(seen.iter().flatten().any(|end| (end - last).abs() < 0.003), "{seen:?}");
}

#[test]
fn more_contrast_leaves_nothing_of_the_wallpaper_under_the_words() {
    let _turn = turn();
    let ground = Some(MenuGround { tex: id(7), w: 640, tint: 0.0 });
    let mut out = Vec::new();
    draw_menu_ground(CANVAS, ground, &mut out);
    assert!(matches!(out[0], Draw::Part { .. }));
    set(Readable { opaque: true, ..Readable::default() });
    out.clear();
    draw_menu_ground(CANVAS, ground, &mut out);
    assert_eq!(out, [Draw::Rect { x: 0.0, y: 0.0, w: 640.0, h: 480.0, colour: [0.0, 0.0, 0.0, 1.0] }]);
}
