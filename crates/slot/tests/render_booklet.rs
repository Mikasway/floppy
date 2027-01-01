//! The booklet as it is drawn over a game and from the shelf: its row, a page whole then enlarged,
//! the pages that can't be shown and the help, in both styles, both languages and at each width.
//! `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{tmp_root_with_carts, StubSnapshot};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::booklet::BookletSync;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};

use slot_ui::{booklet_room, cart_face, menu_detail_face, title_face, Draw, PageFace, QuickRow};

/// The style and the language are the process's.
static TURN: Mutex<()> = Mutex::new(());

const PAPER: [u8; 3] = [250, 244, 228];
const PAGE: (u32, u32) = (1000, 1400);

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn png(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgb).unwrap();
    out
}

/// A page as a booklet has them: a band of colour, a title, lines of small letters.
fn page(fr: bool) -> Vec<u8> {
    let (w, h) = PAGE;
    let mut rgb = PAPER.repeat((w * h) as usize);
    for px in rgb[(80 * w * 3) as usize..(240 * w * 3) as usize].chunks_mut(3) {
        px.copy_from_slice(&[40, 90, 150]);
    }
    let mut write = |face: slot_ui::UndoFace, x: u32, y: u32, ink: [u8; 3]| {
        for (i, px) in face.rgba.chunks(4).enumerate() {
            let (px_x, px_y) = (x + i as u32 % face.w, y + i as u32 / face.w);
            if px[3] > 127 && px_x < w && px_y < h {
                let at = ((px_y * w + px_x) * 3) as usize;
                rgb[at..at + 3].copy_from_slice(&ink);
            }
        }
    };
    let (title, line) = match fr {
        true => ("Commandes", "Appuyer sur A pour parler, sur B pour courir"),
        false => ("Controls", "Press A to talk, press B to run"),
    };
    write(title_face(title), 80, 130, [255; 3]);
    for n in 0..20 {
        write(menu_detail_face(line), 80, 300 + n * 50, [30, 30, 40]);
    }
    png(w, h, &rgb)
}

fn put_pages(root: &Path, fr: bool) {
    let dir = root.join("Guides/GBA/Emerald");
    std::fs::create_dir_all(&dir).unwrap();
    let mut huge = png(1, 1, &PAPER);
    huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    for (name, bytes) in [("1.png", &page(fr)[..]), ("2.png", b"x"), ("3.png", &huge)] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

/// A bright game, the hard case for the words over it, in the place of the core's picture.
fn over_a_game(out: Vec<Draw>, (w, h): (u32, u32)) -> Vec<Draw> {
    let (tw, th) = (w as f32 / 8.0, h as f32 / 6.0);
    let tiles: Vec<Draw> = (0..48)
        .map(|i| Draw::Rect {
            x: (i % 8) as f32 * tw,
            y: (i / 8) as f32 * th,
            w: tw,
            h: th,
            colour: [[0.55, 0.85, 1.0, 1.0], [1.0; 4]][(i % 8 + i / 8) % 2],
        })
        .collect();
    let game = |d| match d {
        Draw::Game => tiles.clone(),
        d => vec![d],
    };
    out.into_iter().flat_map(game).collect()
}

/// Left, top, right and bottom of the paper on screen, the last two past the end.
fn paper(px: &[u8], w: u32) -> [f32; 4] {
    let near = |p: &[u8]| (0..3).all(|c| p[c].abs_diff(PAPER[c]) < 4);
    let mut at = [f32::MAX, f32::MAX, 0.0, 0.0];
    for (i, _) in px.chunks(4).enumerate().filter(|(_, p)| near(p)) {
        let (x, y) = ((i as u32 % w) as f32, (i as u32 / w) as f32);
        at = [at[0].min(x), at[1].min(y), at[2].max(x + 1.0), at[3].max(y + 1.0)];
    }
    at
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32), over_game: bool) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let from = if over_game { "game" } else { "shelf" };
    let what = format!("{from}-{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    put_pages(d.path(), fr);
    let state = SlotState {
        cart: over_game.then(|| "Emerald".into()),
        clock_set: true,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    if over_game {
        a.set_snapshot(StubSnapshot::boxed());
        a.on_core_ready();
        for _ in 0..120 {
            a.update(1.0 / 60.0);
        }
        a.set_game_ready(true);
    }
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);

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
        faces.sync(a, &mut r);
        // Enlarged, the page is a blur of the one before until its own comes.
        let sharp = |a: &App| match a.booklet() {
            Some((b, _)) => match b.face() {
                PageFace::Coming => false,
                PageFace::Picture((_, w, h)) => {
                    let room = b.wants(a.canvas()).room;
                    w == room.0 || h == room.1 || (w, h) == PAGE
                }
                PageFace::Said(_) => true,
            },
            None => true,
        };
        let late = Instant::now() + Duration::from_secs(30);
        while !sharp(a) {
            assert!(Instant::now() < late, "{what}: {name}: the page never came");
            faces.sync(a, &mut r);
            std::thread::sleep(Duration::from_millis(5));
        }
        faces.sync(a, &mut r);
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(&mut r, &over_a_game(out, size), size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    a.apply(Action::QuickMenu);
    let rows = match over_game {
        true => [QuickRow::More, QuickRow::Booklet],
        false => [QuickRow::System, QuickRow::GameBooklet],
    };
    for (i, row) in rows.into_iter().enumerate() {
        let at = |a: &App| if over_game { a.in_game_menu() } else { a.quick_menu() };
        common::reach(&mut a, row, at, |a| press(a, Btn::Down));
        if i == 0 {
            press(&mut a, Btn::A);
        }
    }
    let menu = shot(&mut a, "1-menu");
    press(&mut a, Btn::A);
    let whole = shot(&mut a, "2-page");
    // On the panel that has it: whole, in the middle, inside its room.
    let [left, top, w, h] = booklet_room(a.canvas());
    let seen: Vec<[f32; 4]> =
        whole.iter().map(|px| paper(px, size.0)).filter(|p| p[2] - p[0] > 100.0).collect();
    let [l, t, right, b] = seen[0];
    assert!((l + right - size.0 as f32).abs() <= 2.0, "{what}: off centre, {l} to {right}");
    assert!(l >= left && t >= top && right <= left + w && b <= top + h, "{what}: {seen:?}");
    let ratio = (b - t) / (right - l);
    assert!((ratio - 1.4).abs() < 0.02, "{what}: {ratio} tall for its width");
    println!("{what}: page {l} {t} {right} {b}, room {left} {top} {w} {h}");
    for _ in 0..2 {
        press(&mut a, Btn::A);
    }
    let large = shot(&mut a, "3-enlarged");
    for _ in 0..40 {
        press(&mut a, Btn::Down);
        press(&mut a, Btn::Right);
    }
    let corner = shot(&mut a, "4-its-corner");
    press(&mut a, Btn::R1);
    let damaged = shot(&mut a, "5-damaged");
    press(&mut a, Btn::R1);
    let huge = shot(&mut a, "6-too-big");
    a.apply(Action::QuickMenu);
    let help = shot(&mut a, "7-help");
    // Under the help as under the menu, the slot in the middle of its bar.
    let slot = |px: &[u8]| -> Vec<u8> {
        let (w, h, half) = (size.0 as usize, size.1 as usize, slot_ui::MOUTH_W as usize / 2);
        let row = |y: usize| px[(y * w + w / 2 - half) * 4..(y * w + w / 2 + half) * 4].to_vec();
        (h - slot_ui::MOUTH_H as usize..h).flat_map(row).collect()
    };
    let under: Vec<_> = menu.iter().map(|px| slot(px)).collect();
    assert!(help.iter().any(|px| under.contains(&slot(px))), "{what}: no slot under the help");
    press(&mut a, Btn::B);
    press(&mut a, Btn::Y);
    let back = shot(&mut a, "1-menu");
    assert!(menu == back, "{what}: Y does not give the menu back as it was");

    let all = [menu, whole, large, corner, damaged, huge, help];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

fn every_look(over_game: bool) {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var("SLOT_LANG");
    // On two screens the pictures of a running game are on the other one: see render_guide_below.
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") && !over_game {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            let pixel = true;
            check(lang, pixel, panel, over_game);
        }
    }
}

#[test]
fn each_page_of_the_booklet_is_drawn_over_a_game() {
    every_look(true);
}

#[test]
fn each_page_of_the_booklet_is_drawn_from_the_shelf() {
    every_look(false);
}
