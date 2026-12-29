//! The mystery box's two screens as they are drawn, in both styles, both languages, on both
//! screens: every line is inside and over the bar. On its own: the style and the language are the
//! process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::time::{Duration, Instant};

use common::{boot, reach, tmp_root_with_carts, StubSnapshot};
use raster::Raster;
use slot::app::mystery::{mystery_faces, TRY_SECS};
use slot::app::App;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{QuickRow, UndoFace};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn run(a: &mut App, ms: u64) {
    for _ in 0..ms / 10 {
        a.update(0.01);
    }
}

fn ink(f: &UndoFace) -> (f32, f32) {
    let lit = |x: &u32| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x60);
    let all: Vec<u32> = (0..f.w).filter(lit).collect();
    (all[0] as f32, all[all.len() - 1] as f32 + 1.0)
}

fn save_png(raster: &Raster, w: u32, name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let px = raster.rgba8();
    let px: Vec<u8> =
        px.chunks_exact(OUT_W as usize * 4).flat_map(|r| &r[..w as usize * 4]).copied().collect();
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}

fn check(empty: bool, lang: Lang, pixel: bool, w: u32) {
    let what = format!(
        "{}-{}-{}-{w}",
        if empty { "empty" } else { "question" },
        if pixel { "pixel" } else { "normal" },
        if lang == Lang::Fr { "fr" } else { "en" },
    );
    std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
    let d = tmp_root_with_carts(if empty { &[] } else { &["Emerald"] });
    let mut a = boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    run(&mut a, 3000);
    a.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::MysteryBox] {
        reach(&mut a, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    if !empty {
        a.on_core_ready();
        run(&mut a, 3000);
        let mut at = Instant::now();
        for _ in 0..=TRY_SECS {
            a.count_play(at);
            at += Duration::from_secs(1);
        }
        run(&mut a, 10);
    }
    assert_eq!((a.mystery_asks(), a.mystery_empty()), (!empty, empty), "{what}");

    set_pixel(pixel);
    set_lang(lang);
    let mut raster = Raster::new();
    let ground = slot_ui::blur_background_at(w, OUT_H).expect("a ground");
    let ground = raster.tex(w, OUT_H, ground);
    a.set_panel((w, OUT_H));
    a.set_ground(ground);
    a.set_blur(ground);
    a.set_wallpaper(ground);
    a.set_ground_width(w);
    let (back, front) = match pixel {
        true => (slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel()),
        false => (slot_ui::slot_back(), slot_ui::slot_front()),
    };
    let back = raster.tex(OUT_W, back.len() as u32 / 4 / OUT_W, back.to_vec());
    let front = raster.tex(OUT_W, front.len() as u32 / 4 / OUT_W, front.to_vec());
    a.set_slot_faces(back, front);
    let faces = mystery_faces();
    let up = [0, 1].map(|i| -> Vec<_> {
        faces[i].iter().map(|f| (raster.tex(f.w, f.h, f.rgba.clone()), f.w, f.h)).collect()
    });
    a.set_mystery_faces(up.clone());

    let mut out = Vec::new();
    a.draw(&mut out);
    let (faces, up) = (&faces[usize::from(empty)], &up[usize::from(empty)]);
    let at = |i: usize| {
        out.iter().find_map(|d| match *d {
            Draw::Tex { x, y, tex, .. } if tex == up[i].0 => Some((x, y)),
            _ => None,
        })
    };
    let lines = faces.len() - 4;
    let mut below = 0.0;
    for (i, face) in faces.iter().enumerate().take(lines) {
        let (x, y) = at(i).unwrap_or_else(|| panic!("{what}: line {i} is missing"));
        let (left, right) = ink(face);
        assert!(x + left >= 24.0 && x + right <= w as f32 - 24.0, "{what}: line {i} from {} to {}", x + left, x + right);
        assert!(y >= below, "{what}: line {i} over the one above");
        below = y + face.h as f32;
    }
    assert!(below <= OUT_H as f32 - 60.0, "{what}: over the slot bar");
    let legends = (lines..faces.len()).filter(|i| at(*i).is_some()).count();
    assert_eq!(legends, if empty { 1 } else { 2 }, "{what}");
    if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
        raster.draw(&out);
        save_png(&raster, w, &what);
    }
}

#[test]
fn both_screens_hold_in_every_style_and_language() {
    for empty in [false, true] {
        for lang in [Lang::En, Lang::Fr] {
            for pixel in [false, true] {
                for w in [640, 720] {
                    check(empty, lang, pixel, w);
                }
            }
        }
    }
    set_pixel(false);
}
