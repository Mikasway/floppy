//! The box of a game as it is drawn from the shelf: its row, each side whole, a side that is
//! missing, one that can't be read and the help, in both styles, both languages and at each
//! width. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::booklet::BookletSync;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{booklet_room, cart_face, menu_detail_face, title_face, PageFace, QuickRow};

/// All around each side: a side cut on any edge would lose it.
const EDGE: [u8; 3] = [236, 30, 160];
/// Made up: upright, wide and thin, as the three sides of a box are.
const FRONT: (u32, u32) = (700, 960);
const BACK: (u32, u32) = (1400, 960);
const SPINE: (u32, u32) = (90, 960);

type State = (&'static str, &'static [(&'static str, Option<(u32, u32)>)]);
const STATES: [State; 5] = [
    ("missing", &[]),
    ("three", &[("front", Some(FRONT)), ("back", Some(BACK)), ("spine", Some(SPINE))]),
    ("front-alone", &[("front", Some(FRONT))]),
    ("no-spine", &[("front", Some(FRONT)), ("back", Some(BACK))]),
    ("damaged", &[("front", Some(FRONT)), ("back", None)]),
];

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn side(name: &str, (w, h): (u32, u32)) -> Vec<u8> {
    let ground = match name {
        "front" => [40, 96, 150],
        "back" => [58, 64, 78],
        _ => [150, 104, 32],
    };
    let mut rgb: Vec<u8> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let edge = x < 12 || y < 12 || x >= w - 12 || y >= h - 12;
            rgb.extend(if edge { EDGE } else { ground });
        }
    }
    let mut write = |face: slot_ui::UndoFace, x: u32, y: u32| {
        for (i, px) in face.rgba.chunks(4).enumerate() {
            let (px_x, px_y) = (x + i as u32 % face.w, y + i as u32 / face.w);
            if px[3] > 127 && px_x < w - 12 && px_y < h - 12 {
                let at = ((px_y * w + px_x) * 3) as usize;
                rgb[at..at + 3].copy_from_slice(&[245; 3]);
            }
        }
    };
    if name != "spine" {
        write(title_face("EMERALD"), 60, 80);
        for n in 0..12 {
            write(menu_detail_face("A made-up box, for the tests"), 60, 260 + n * 50);
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
    out
}

fn put_box(root: &Path, platform: &str, sides: &[(&str, Option<(u32, u32)>)]) {
    let dir = root.join("Boxes").join(platform);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, size) in sides {
        let bytes = size.map_or(b"x".to_vec(), |size| side(name, size));
        std::fs::write(dir.join(format!("Emerald.{name}.png")), bytes).unwrap();
    }
}

/// The side on screen, by its edge: left, top, right and bottom, and how much of each of the
/// four is there.
fn seen(px: &[u8], w: u32) -> Option<([f32; 4], f32)> {
    let near = |x: u32, y: u32| {
        let at = ((y * w + x) * 4) as usize;
        (0..3).all(|c| px[at + c].abs_diff(EDGE[c]) < 40)
    };
    let h = px.len() as u32 / 4 / w;
    let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| near(x, y));
    let mut at: Option<[u32; 4]> = None;
    for (x, y) in all {
        let [l, t, r, b] = at.unwrap_or([x, y, x, y]);
        at = Some([l.min(x), t.min(y), r.max(x), b.max(y)]);
    }
    let [l, t, r, b] = at?;
    let part = |n: usize, of: u32| n as f32 / (of + 1) as f32;
    let edges = [
        part((t..=b).filter(|&y| near(l, y)).count(), b - t),
        part((t..=b).filter(|&y| near(r, y)).count(), b - t),
        part((l..=r).filter(|&x| near(x, t)).count(), r - l),
        part((l..=r).filter(|&x| near(x, b)).count(), r - l),
    ];
    let least = edges.into_iter().fold(1.0, f32::min);
    Some(([l, t, r + 1, b + 1].map(|v| v as f32), least))
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32), (state, sides): State, crystal: bool) {
    let fr = lang == Lang::Fr;
    let (style, tongue) = (if pixel { "pixel" } else { "normal" }, if fr { "fr" } else { "en" });
    let what = format!("{state}-{style}-{tongue}-{}", panel.0);
    let d = if crystal {
        let d = tmp_root_with_carts(&[]);
        let games = d.path().join("Games/PS1");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("Emerald.iso"), b"fixture").unwrap();
        d
    } else {
        tmp_root_with_carts(&["Emerald"])
    };
    // The same pictures in every look: only the screens around them differ.
    set_pixel(false);
    set_lang(Lang::En);
    put_box(d.path(), if crystal { "PS1" } else { "GBA" }, sides);
    let kept = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &kept).unwrap();
    let mut a = App::boot(d.path());
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
    a.set_faces(carts);
    let mut faces = BookletSync::default();
    let mut shot = |a: &mut App, name: &str| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
        let late = Instant::now() + Duration::from_secs(30);
        loop {
            faces.sync(a, &mut r);
            if a.booklet().is_none_or(|(b, _)| b.face() != PageFace::Coming) {
                break;
            }
            assert!(Instant::now() < late, "{what}: {name}: the side never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if !out.is_empty() {
                let px = shoot(&mut r, &out, size);
                save_png(&px, size, &format!("{name}{tag}-{what}"));
                frames.push(px);
            }
        }
        frames
    };

    a.apply(Action::QuickMenu);
    common::reach(&mut a, QuickRow::System, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    common::reach(&mut a, QuickRow::GameBox, |a| a.quick_menu(), |a| press(a, Btn::Down));
    let menu = shot(&mut a, "1-menu");
    press(&mut a, Btn::A);
    let [left, top, w, h] = booklet_room(a.canvas());
    let mut all = vec![menu.clone()];
    if sides.is_empty() {
        let frames = shot(&mut a, "2-missing");
        let PageFace::Said((_, mw, mh)) = a.booklet().unwrap().0.face() else {
            panic!("missing box instructions");
        };
        assert!((mw as f32) <= w && (mh as f32) <= h);
        all.push(frames);
    }
    for (i, (name, made)) in sides.iter().enumerate() {
        if i > 0 {
            press(&mut a, Btn::R1);
        }
        let frames = shot(&mut a, &format!("{}-{name}", i + 2));
        let on_screen = frames.iter().find_map(|px| seen(px, size.0));
        all.push(frames);
        let Some((mw, mh)) = made else {
            assert!(on_screen.is_none(), "{what}: {name}: a side that can't be read is drawn");
            continue;
        };
        let ([l, t, right, b], edges) = on_screen.expect("no side on screen");
        println!("{what}: {name} {l} {t} {right} {b}, room {left} {top} {w} {h}, edges {edges}");
        assert!(edges > 0.95, "{what}: {name}: an edge is cut, {edges} of it there");
        assert!((l + right - size.0 as f32).abs() <= 2.0, "{what}: {name}: {l} to {right}");
        assert!(l >= left && t >= top && right <= left + w && b <= top + h, "{what}: {name}: out");
        // Its own shape, to a point, and as large as the room lets it.
        let scale = (w / *mw as f32).min(h / *mh as f32);
        let off = [(right - l) - *mw as f32 * scale, (b - t) - *mh as f32 * scale];
        assert!(off.iter().all(|v| v.abs() <= 2.0), "{what}: {name}: {off:?} away");
    }
    if crystal {
        let old = all[1].clone();
        assert!(a.booklet().is_some_and(|(book, _)| book.crystal_available));
        press(&mut a, Btn::X);
        let frames = shot(&mut a, "3-crystal");
        assert_ne!(frames, old);
        let ([l, t, right, b], edges) = frames.iter().find_map(|px| seen(px, size.0)).expect("crystal artwork");
        assert!(edges > 0.95);
        assert!(l >= left && t >= top && right <= left + w && b <= top + h);
        assert!(((t + b) / 2.0 - (top + h / 2.0)).abs() <= 2.0);
        let ratio = (right - l) / (b - t);
        assert!((ratio - FRONT.0 as f32 / FRONT.1 as f32).abs() <= 0.01);
        press(&mut a, Btn::X);
        assert!(shot(&mut a, "2-front") == old);
    }
    if state == "three" {
        a.apply(Action::QuickMenu);
        all.push(shot(&mut a, "5-help"));
        press(&mut a, Btn::B);
    }
    press(&mut a, Btn::Y);
    assert!(menu == shot(&mut a, "1-menu"), "{what}: Y does not give the menu back as it was");
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

#[test]
fn each_side_of_the_box_is_drawn_whole() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel, ("playstation", &[("front", Some(FRONT))]), true);
                for state in STATES {
                    check(lang, pixel, panel, state, false);
                }
            }
        }
    }
}
