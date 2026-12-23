//! Pixel style: messages, gauges, the notice, the alarm, the empty shelf and an unlock are all
//! read in the same frame. The style is the process's: every test takes the lock.

use std::sync::{Mutex, MutexGuard};

use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    alarm_face, draw_empty_shelf, draw_unlock_popup, empty_shelf_face, icon_box, launch_notice_face,
    rebuild_count_face, rebuild_title_face, toast_face, unlock_popup_face, MenuGround, RebuildScreen,
    Canvas, Draw, Hud, HudKind, LaunchNotice, TexId, Toast,
    UndoFace, BADGE_PX, HUD_ICON_PX,
};

static MODE: Mutex<()> = Mutex::new(());

fn mode(lang: Lang, pixel: bool) -> MutexGuard<'static, ()> {
    let guard = MODE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("SLOT_LANG");
    set_lang(lang);
    set_pixel(pixel);
    guard
}

const NARROW: Canvas = Canvas { w: 640.0, h: 480.0 };
const CANVASES: [Canvas; 2] = [NARROW, Canvas::FRAMED];
const LANGS: [Lang; 2] = [Lang::Fr, Lang::En];
/// What stays clear between a frame and the sides of the screen.
const MARGIN: f32 = 8.0;

/// What an empty shelf says, as slot::empty_shelf has it.
const EMPTY: [[&str; 3]; 3] = [
    ["No games found", "Copy some to Games/GBA, GB...", "or open Gamebit (Tools)"],
    ["All games are hidden", "Hold SELECT", "to show them again"],
    ["No collections", "Change Shelf Mode", "in Settings"],
];

type Box4 = [f32; 4];

fn grey(c: [f32; 4], want: u32) -> bool {
    let of = |v: f32| (v * 255.0).round() as u32;
    (of(c[0]) << 16 | of(c[1]) << 8 | of(c[2])) == want
}

/// The frames drawn: a black outline of 2 px, right inside it a grey edge of 2 px, right inside
/// that the plate.
fn frames(out: &[Draw]) -> Vec<Box4> {
    let rects: Vec<(Box4, [f32; 4])> = out
        .iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, y, w, h, colour } => Some(([x, y, w, h], colour)),
            _ => None,
        })
        .collect();
    let has = |want: Box4, colour: u32| rects.iter().any(|(r, c)| *r == want && grey(*c, colour));
    let sides = |[x, y, w, h]: Box4| {
        [[x, y, w, 2.0], [x, y + h - 2.0, w, 2.0], [x, y + 2.0, 2.0, h - 4.0], [x + w - 2.0, y + 2.0, 2.0, h - 4.0]]
    };
    rects
        .iter()
        .map(|([x, y, w, h], _)| [x - 4.0, y - 4.0, w + 8.0, h + 8.0])
        .filter(|[x, y, w, h]| {
            sides([*x, *y, *w, *h]).into_iter().all(|s| has(s, 0x000000))
                && sides([x + 2.0, y + 2.0, w - 4.0, h - 4.0]).into_iter().all(|s| has(s, 0x4d4d57))
        })
        .collect()
}

/// Its only frame, with nothing across the whole screen, clear of the sides.
fn only_frame(what: &str, canvas: Canvas, out: &[Draw]) -> Box4 {
    let across = out.iter().any(|d| matches!(d, Draw::Rect { w, .. } if *w == canvas.w));
    assert!(!across, "{what}: a band across the screen");
    let found = frames(out);
    assert_eq!(found.len(), 1, "{what}: {} frames", found.len());
    let [x, y, w, h] = found[0];
    assert!(x >= MARGIN && x + w <= canvas.w - MARGIN, "{what}: {x} to {} of {}", x + w, canvas.w);
    assert!(y >= 0.0 && y + h <= canvas.h, "{what}: out of the screen");
    assert!((x + w / 2.0 - canvas.w / 2.0).abs() <= 1.0, "{what}: off centre");
    found[0]
}

/// The bounds of the ink on a face, in its own pixels.
fn ink(rgba: &[u8], w: u32, h: u32) -> Box4 {
    let lit = |x: u32, y: u32| {
        let at = ((y * w + x) * 4) as usize;
        rgba[at + 3] > 0x80 && rgba[at..at + 3].iter().any(|c| *c > 0x60)
    };
    let xs: Vec<u32> = (0..w).filter(|x| (0..h).any(|y| lit(*x, y))).collect();
    let ys: Vec<u32> = (0..h).filter(|y| (0..w).any(|x| lit(x, *y))).collect();
    let (x, y) = (xs[0], ys[0]);
    [x as f32, y as f32, (xs[xs.len() - 1] + 1 - x) as f32, (ys[ys.len() - 1] + 1 - y) as f32]
}

/// The ink of `face` inside the plate, wherever it is drawn as `tex`.
fn reads_inside(what: &str, frame: Box4, out: &[Draw], tex: TexId, (rgba, w, h): (&[u8], u32, u32)) {
    let at = out.iter().find_map(|d| match *d {
        Draw::Tex { x, y, tex: t, .. } if t == tex => Some((x, y)),
        _ => None,
    });
    let (x, y) = at.unwrap_or_else(|| panic!("{what}: its words are not drawn"));
    let [ix, iy, iw, ih] = ink(rgba, w, h);
    let [fx, fy, fw, fh] = frame;
    let (left, right) = (x + ix - fx, fx + fw - (x + ix + iw));
    let (above, below) = (y + iy - fy, fy + fh - (y + iy + ih));
    assert!(left >= 12.0 && right >= 12.0, "{what}: {left} left, {right} right");
    assert!((left - right).abs() <= 6.0, "{what}: {left} left, {right} right");
    assert!(above >= 6.0 && below >= 6.0, "{what}: {above} above, {below} below");
    assert!((above - below).abs() <= 8.0, "{what}: {above} above, {below} below");
}

fn drawn(hud: &Hud, canvas: Canvas, now: u64) -> Vec<Draw> {
    let mut out = Vec::new();
    hud.draw(canvas, now, &mut out);
    out
}

#[test]
fn every_message_is_read_in_the_frame() {
    for lang in LANGS {
        let _mode = mode(lang, true);
        let mut hud = Hud::new();
        hud.set_toasts((0..Toast::all().len()).map(TexId::from_raw).collect());
        for canvas in CANVASES {
            for toast in Toast::all().into_iter().filter(|t| !t.alarm() && !t.text().is_empty()) {
                let what = format!("{toast:?} {lang:?} {}", canvas.w);
                hud.toast(toast, 0);
                let out = drawn(&hud, canvas, 0);
                let frame = only_frame(&what, canvas, &out);
                let face = toast_face(toast);
                let tex = TexId::from_raw(toast.index());
                reads_inside(&what, frame, &out, tex, (&face.rgba, face.w, face.h));
            }
        }
    }
}

#[test]
fn the_alarm_and_the_notice_are_in_the_frame() {
    for lang in LANGS {
        let _mode = mode(lang, true);
        for canvas in CANVASES {
            for toast in Toast::all().into_iter().filter(|t| t.alarm()) {
                for failing in [None, Some(("Pokemon - Version Emeraude (France).sav", "card full"))] {
                    let mut hud = Hud::new();
                    hud.set_toasts((0..Toast::all().len()).map(TexId::from_raw).collect());
                    hud.set_alarm(true, 0);
                    hud.set_alarm_toast(toast);
                    hud.set_alarm_file(failing.is_some());
                    let what = format!("{toast:?} {lang:?} {} {failing:?}", canvas.w);
                    let out = drawn(&hud, canvas, 100);
                    let frame = only_frame(&what, canvas, &out);
                    let face = alarm_face(toast, failing);
                    let tex = TexId::from_raw(toast.index());
                    reads_inside(&what, frame, &out, tex, (&face.rgba, face.w, face.h));
                    let [x, y, w, h] = frame;
                    let red = out.iter().any(|d| matches!(*d, Draw::Rect { x: a, y: b, w: c, h: e, colour }
                        if [a, b, c, e] == [x + 4.0, y + 4.0, w - 8.0, h - 8.0]
                            && colour[0] > 0.35 && colour[1] < 0.2 && colour[3] == 1.0));
                    assert!(red, "{what}: the alarm is no longer red");
                }
            }
            let notice = LaunchNotice {
                title: "A file is missing".into(),
                named: "Final Fantasy VII - International Edition (France) (Track 02).bin".into(),
                advice: "Put it in Games/PS1/".into(),
            };
            let mut hud = Hud::new();
            hud.set_notice_face(TexId::from_raw(7));
            hud.notify(0);
            let what = format!("notice {lang:?} {}", canvas.w);
            let out = drawn(&hud, canvas, 100);
            let frame = only_frame(&what, canvas, &out);
            let face = launch_notice_face(&notice);
            reads_inside(&what, frame, &out, TexId::from_raw(7), (&face.rgba, face.w, face.h));
        }
    }
}

const GAUGES: [(HudKind, u8); 5] = [
    (HudKind::Volume, 100),
    (HudKind::Brightness, 15),
    (HudKind::BlueLight, 9),
    (HudKind::Sunlight, 10),
    (HudKind::Rewind, 100),
];

/// The cubes lit and all of them, as they are drawn.
fn cubes(kind: HudKind, value: u8, canvas: Canvas) -> (Vec<Box4>, Vec<Box4>) {
    let mut hud = Hud::new();
    hud.show(kind, value, false, 0);
    let out = drawn(&hud, canvas, 0);
    let of = |ink: u32| -> Vec<Box4> {
        out.iter()
            .filter_map(|d| match *d {
                Draw::Rect { x, y, w, h, colour } if h > 2.0 && grey(colour, ink) => Some([x, y, w, h]),
                _ => None,
            })
            .collect()
    };
    let lit = of(0xf5f2ef);
    let all = lit.iter().copied().chain(of(0x3a3a42)).collect();
    (lit, all)
}

#[test]
fn every_gauge_is_the_same_frame_with_a_cube_a_step() {
    let _mode = mode(Lang::Fr, true);
    for canvas in CANVASES {
        let mut seen: Vec<Box4> = Vec::new();
        for (kind, max) in GAUGES {
            let mut hud = Hud::new();
            hud.set_icons((0..64).map(TexId::from_raw).collect());
            hud.show(kind, max / 2, false, 0);
            let out = drawn(&hud, canvas, 0);
            let what = format!("{kind:?} {}", canvas.w);
            let frame = only_frame(&what, canvas, &out);
            seen.push(frame);
            let (_, all) = cubes(kind, max / 2, canvas);
            for [x, y, w, h] in all {
                assert_eq!([x.fract(), y.fract(), w.fract()], [0.0; 3], "{what}: off the grid");
                assert!(x >= frame[0] + 20.0 && x + w <= frame[0] + frame[2] - 20.0, "{what}: out");
                assert_eq!(y + h / 2.0, frame[1] + frame[3] / 2.0, "{what}: off the middle");
            }
            let (_, icon_h) = icon_box(HUD_ICON_PX);
            let icon = out.iter().any(|d| matches!(*d, Draw::Tex { x, y, h, .. }
                if x == frame[0] + 20.0 && h == icon_h as f32
                    && (y + h / 2.0 - frame[1] - frame[3] / 2.0).abs() <= 0.5));
            assert!(icon, "{what}: its icon is not in the frame");
            if kind != HudKind::Rewind {
                assert!(cubes(kind, 0, canvas).0.is_empty(), "{what}: lit at zero");
                let (lit, all) = cubes(kind, max, canvas);
                assert_eq!(lit.len(), all.len(), "{what}: a dark cube at the top");
                assert_eq!(cubes(kind, 1, canvas).0.len(), 1, "{what}: the first step");
            }
        }
        assert!(seen.windows(2).all(|p| p[0] == p[1]), "frames of several sizes: {seen:?}");
        assert_eq!(cubes(HudKind::Volume, 50, canvas).0.len(), 10);
        assert_eq!(cubes(HudKind::Volume, 100, canvas).1.len(), 20);
        assert_eq!(cubes(HudKind::Brightness, 9, canvas).0.len(), 9);
        assert_eq!(cubes(HudKind::Rewind, 50, canvas).0[0][2], 89.0);
    }
}

#[test]
fn the_empty_shelf_and_an_unlock_are_in_the_frame() {
    let tex = TexId::from_raw(3);
    for lang in LANGS {
        let _mode = mode(lang, true);
        for canvas in CANVASES {
            for words in EMPTY {
                let what = format!("{} {lang:?} {}", words[0], canvas.w);
                for said in words {
                    assert!(lang == Lang::En || tr(said) != said, "{said}: not in the table");
                }
                let face = empty_shelf_face(&words);
                let mut out = Vec::new();
                draw_empty_shelf(canvas, (tex, face.w, face.h), &mut out);
                let frame = only_frame(&what, canvas, &out);
                reads_inside(&what, frame, &out, tex, (&face.rgba, face.w, face.h));
            }

            let badge = UndoFace {
                rgba: vec![0xff; (BADGE_PX * BADGE_PX * 4) as usize],
                w: BADGE_PX,
                h: BADGE_PX,
            };
            let face = unlock_popup_face(&badge, "Lamplighter", "+5 points", 480);
            let mut out = Vec::new();
            draw_unlock_popup(canvas, Some((tex, face.w, face.h)), 1.0, &mut out);
            let [x, y, ..] = only_frame("unlock", canvas, &out);
            assert!(y >= 2.0 && x > 0.0, "the unlock touches the top");
            let corner = face.rgba[3];
            assert_eq!(corner, 0, "the unlock still has a plate of its own");
            let mut out = Vec::new();
            draw_unlock_popup(canvas, Some((tex, face.w, face.h)), 0.001, &mut out);
            let [_, y, _, h] = frames(&out)[0];
            assert!(y + h <= 1.0, "the unlock pops in: {} px at once", y + h);
        }
    }
}

/// The label cache's screen, whose title is the widest of the messages.
#[test]
fn the_label_caches_screen_is_in_the_frame() {
    for lang in LANGS {
        let _mode = mode(lang, true);
        for canvas in CANVASES {
            let title = rebuild_title_face("Caching New Labels");
            let count = rebuild_count_face("12 / 340");
            let (a, b) = (TexId::from_raw(1), TexId::from_raw(2));
            let ground = MenuGround { tex: TexId::from_raw(9), w: 720, tint: 0.0 };
            let screen = RebuildScreen {
                title: Some((a, title.w, title.h)),
                count: Some((b, count.w, count.h)),
                fraction: 0.4,
            };
            let mut out = Vec::new();
            screen.draw(canvas, Some(ground), &mut out);
            assert!(matches!(out[0], Draw::Part { tex, .. } if tex == TexId::from_raw(9)), "no ground");
            let found = frames(&out);
            assert_eq!(found.len(), 1, "{lang:?} {}", canvas.w);
            let [x, y, w, h] = found[0];
            assert!(x >= MARGIN && x + w <= canvas.w - MARGIN);
            assert!(title.w as f32 <= w - 40.0, "{lang:?} {}: title {} in {w}", canvas.w, title.w);
            for d in &out {
                if let Draw::Tex { y: ty, h: th, .. } = *d {
                    assert!(ty >= y + 12.0 && ty + th <= y + h - 12.0, "a line leaves the frame");
                }
            }
        }
    }
}

#[test]
fn a_frame_fades_whole_and_the_normal_style_has_none() {
    let _mode = mode(Lang::Fr, true);
    let mut hud = Hud::new();
    hud.show(HudKind::Volume, 50, false, 0);
    let out = drawn(&hud, NARROW, 1_400);
    assert_eq!(frames(&out).len(), 1);
    assert!(out.iter().all(|d| matches!(d, Draw::Rect { colour, .. } if colour[3] < 0.5)));
    // The plate a screen lays over its top has no band of the HUD's to leave its place to.
    for now in [0, 1_400, 3_000] {
        assert_eq!(hud.plate_under(now), slot_ui::PLATE, "at {now} ms");
    }
    set_pixel(false);
    let out = drawn(&hud, NARROW, 0);
    assert!(frames(&out).is_empty());
    assert!(matches!(out[0], Draw::Rect { w, h, .. } if (w, h) == (640.0, 40.0)));
}
