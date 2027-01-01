//! What a game looks like, as it is drawn from the shelf: its row, a title screen, a picture,
//! a zoom and the help, in both themes, both languages and at each width. `SCRATCH_PNG_DIR`
//! keeps the pictures.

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
use slot_gfx::OUT_W;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{booklet_room, cart_face, PageFace, QuickRow};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// Made up: a sky, a hill and a border that a cut would lose.
fn put(root: &Path, rel: &str, (w, h): (u32, u32), sky: [u8; 3]) {
    let mut rgb: Vec<u8> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let far = (x as f32 / w as f32 - 0.5).powi(2);
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            rgb.extend(match y as f32 / h as f32 > 0.5 + far {
                _ if edge => [236, 30, 160],
                true => [60, 140, 70],
                false => sky,
            });
        }
    }
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

fn check(lang: Lang, light: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let theme = if light { "light" } else { "dark" };
    let what = format!("{theme}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    put(d.path(), "Previews/GBA/Emerald.title.png", (240, 160), [60, 90, 200]);
    put(d.path(), "Previews/GBA/Emerald.game.png", (720, 480), [230, 150, 90]);
    put(d.path(), "Screenshots/GBA/Emerald/2026-01-02_03-04-05-678.png", (640, 480), [30, 30, 70]);
    let state = SlotState {
        clock_set: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    if light {
        let [back, front] = [slot_ui::slot_back_light(), slot_ui::slot_front_light()]
            .map(|p| r.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
        a.set_slot_faces(back, front);
    }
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
            assert!(Instant::now() < late, "{what}: {name}: the picture never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut out = Vec::new();
        for screen in [Screen::Top, Screen::Bottom] {
            if out.is_empty() {
                a.draw_screen(screen, &mut out);
            }
        }
        let px = shoot(&mut r, &out, size);
        save_png(&px, size, &format!("{name}-{what}"));
        px
    };

    a.apply(Action::QuickMenu);
    common::reach(&mut a, QuickRow::System, |a| a.quick_menu(), |a| press(a, Btn::Down));
    press(&mut a, Btn::A);
    common::reach(&mut a, QuickRow::GamePreview, |a| a.quick_menu(), |a| press(a, Btn::Down));
    let menu = shot(&mut a, "1-menu");
    press(&mut a, Btn::A);
    let mut all = vec![menu.clone()];
    let [left, top, w, h] = booklet_room(a.canvas());
    for (name, shape) in [("2-title", 1.5), ("3-game", 1.5), ("4-screenshot", 4.0 / 3.0)] {
        if all.len() > 1 {
            press(&mut a, Btn::R1);
        }
        all.push(shot(&mut a, name));
        let ([x, y, sw, sh], part) = a.booklet().unwrap().0.shown(a.canvas()).unwrap();
        assert_eq!(part, [0.0, 0.0, 1.0, 1.0], "{what}: {name}: cut");
        assert!(x >= left && y >= top && x + sw <= left + w && y + sh <= top + h, "{what}: {name}: out");
        assert!((sw / sh - shape).abs() < 0.02, "{what}: {name}: {sw} x {sh}");
        assert!(sw >= w - 2.0 || sh >= h - 2.0, "{what}: {name}: not as large as it can");
    }
    press(&mut a, Btn::A);
    all.push(shot(&mut a, "5-zoom"));
    a.apply(Action::QuickMenu);
    all.push(shot(&mut a, "6-help"));
    press(&mut a, Btn::B);
    press(&mut a, Btn::Y);
    assert!(menu == shot(&mut a, "1-menu"), "{what}: Y does not give the menu back as it was");
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

/// One test: the language is the process's.
#[test]
fn each_picture_is_whole_in_every_look() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for light in [false, true] {
                check(lang, light, panel);
            }
        }
    }
}
