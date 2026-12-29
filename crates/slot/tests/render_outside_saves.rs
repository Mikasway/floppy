//! What is said of a game that saves by itself on a card that refuses, as it is drawn: the notice
//! before it and the alarm after it, in both styles, both languages, both bars and at each width.
//! On its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot::own_saves::Writer;
use slot_gfx::{Draw, TexId, OUT_H, OUT_W};
use slot_store::{write_slot_state, Appearance, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{alarm_face, launch_notice_face, CartFace, LaunchNotice, Toast};

/// The bar's own pictures and the ground, as the frontend hands them.
fn dress(a: &mut App, raster: &mut Raster, w: u32, pixel: bool, light: bool) {
    let ground = slot_ui::blur_background_at(w, OUT_H).expect("a ground");
    let ground = raster.tex(w, OUT_H, ground);
    a.set_ground(ground);
    a.set_blur(ground);
    a.set_wallpaper(ground);
    a.set_ground_width(w);
    let (back, front) = match (pixel, light) {
        (true, false) => (slot_ui::slot_back_pixel(), slot_ui::slot_front_pixel()),
        (true, true) => (slot_ui::slot_back_light_pixel(), slot_ui::slot_front_light_pixel()),
        (false, false) => (slot_ui::slot_back(), slot_ui::slot_front()),
        (false, true) => (slot_ui::slot_back_light(), slot_ui::slot_front_light()),
    };
    let back = raster.tex(OUT_W, back.len() as u32 / 4 / OUT_W, back.to_vec());
    let front = raster.tex(OUT_W, front.len() as u32 / 4 / OUT_W, front.to_vec());
    a.set_slot_faces(back, front);
}

fn save_png(raster: &Raster, w: u32, path: &Path) {
    let px = raster.rgba8();
    let rows = px.chunks_exact(OUT_W as usize * 4).flat_map(|r| &r[..w as usize * 4]);
    let px: Vec<u8> = rows.copied().collect();
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}

/// The first and last columns with ink.
fn ink(f: &CartFace) -> (f32, f32) {
    let lit = |x: &u32| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x60);
    let all: Vec<u32> = (0..f.w).filter(lit).collect();
    (all[0] as f32, all[all.len() - 1] as f32 + 1.0)
}

const LONG: &str = "Final Fantasy VII - Crisis Core (Europe) (Collector's Edition)";

/// A Neo Geo save the core cut as it closed.
fn after_cut(a: &mut App, root: &Path) {
    let save = root.join("Saves/NEOGEO/Metal Slug 3.nv");
    std::fs::create_dir_all(save.parent().unwrap()).unwrap();
    std::fs::write(&save, [1; 64]).unwrap();
    a.outside_saves_mut().begin(root, Some(Writer::Geolith), "Metal Slug 3");
    std::fs::write(&save, [1; 16]).unwrap();
    a.core_closed();
}

/// What a run before this one left: the PC game's settings refused, as `port.sh` says it.
fn after(run: &Path, stem: &str, word: &str) {
    std::fs::write(run.join("slot-outside-saves"), format!("PORTS\n{stem}\n?\n")).unwrap();
    std::fs::write(run.join("slot-unsaved"), word).unwrap();
}

/// A PSP save left empty.
fn after_empty(run: &Path, root: &Path, stem: &str) {
    std::fs::write(run.join("slot-outside-saves"), format!("PSP\n{stem}\n")).unwrap();
    let save = root.join("Saves/PSP/SAVEDATA/ULES1");
    std::fs::create_dir_all(&save).unwrap();
    std::fs::write(save.join("DATA.BIN"), b"").unwrap();
}

fn check(case: &str, lang: Lang, pixel: bool, light: bool, w: u32) {
    let what = format!(
        "{case}-{}-{}-{}-{w}",
        if pixel { "pixel" } else { "normal" },
        if lang == Lang::Fr { "fr" } else { "en" },
        if light { "light" } else { "dark" },
    );
    let (d, run) = (tmp_root_with_carts(&["Emerald"]), tempfile::tempdir().unwrap());
    std::env::set_var("SLOT_RUN", run.path());
    std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
    let appearance = if light { Appearance::Light } else { Appearance::Dark };
    let state = SlotState { clock_set: true, language_picked: true, pixel_ui: pixel, appearance, ..SlotState::default() };
    write_slot_state(d.path(), &state).unwrap();
    match case {
        "after-full" => after(run.path(), "Blobby Volley 2", "full"),
        "after-locked-long" => after(run.path(), LONG, "read-only"),
        "after-empty" => after_empty(run.path(), d.path(), "Lumines"),
        _ => {}
    }
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    set_pixel(pixel);
    set_lang(lang);
    match case {
        "before-full" => a.say_launch_notice(LaunchNotice::card_full("Lumines")),
        "patch-full" => a.say_launch_notice(LaunchNotice::patch_card_full("FR v1.0.bps")),
        "patch-locked" => a.say_launch_notice(LaunchNotice::patch_card_locked("FR v1.0.bps")),
        "after-cut" => after_cut(&mut a, d.path()),
        "before-locked-long" => a.say_launch_notice(LaunchNotice::card_locked(LONG)),
        _ => {}
    }
    for _ in 0..2 {
        let now = a.now();
        a.tick_ms(now + 20);
    }
    let face = match a.launch_notice() {
        Some(notice) => launch_notice_face(notice),
        None => {
            assert_eq!(a.alarm_toast(), Some(Toast::SaveMissing), "{what}");
            let (game, cause) = a.failing_save().expect("no game is named");
            alarm_face(Toast::SaveMissing, Some((&game, cause)))
        }
    };
    let (left, right) = ink(&face);
    let pictures = std::env::var_os("SCRATCH_PNG_DIR");
    let mut raster = Raster::new();
    a.set_panel((w, OUT_H));
    // Slow, and nothing here reads the pixels.
    if pictures.is_some() {
        dress(&mut a, &mut raster, w, pixel, light);
    }
    let (wide, tall) = (face.w as f32, face.h as f32);
    let tex: TexId = raster.tex(face.w, face.h, face.rgba);
    a.set_launch_notice_face(tex);
    a.set_toast_faces(vec![tex; Toast::all().len()]);
    let mut out = Vec::new();
    a.draw(&mut out);
    let at = out.iter().find_map(|d| match *d {
        Draw::Tex { x, y, w, h, tex: t, .. } if t == tex => Some((x, y, w, h)),
        _ => None,
    });
    let (x, y, dw, dh) = at.unwrap_or_else(|| panic!("{what}: nothing drawn"));
    assert_eq!((dw, dh), (wide, tall), "{what}: not at its own size");
    assert!(x + left >= 24.0 && x + right <= w as f32 - 24.0, "{what}: off the screen");
    assert!(y >= 0.0 && y + dh <= OUT_H as f32 - 60.0, "{what}: over the slot bar");
    println!("{what}: drawn from {} to {}", x + left, x + right);
    if let Some(dir) = pictures {
        raster.draw(&out);
        save_png(&raster, w, &Path::new(&dir).join(format!("{what}.png")));
    }
}

#[test]
fn what_is_said_of_a_card_that_refuses_fits_the_screen() {
    let _alone = common::core_lock();
    for case in [
        "before-full",
        "before-locked-long",
        "patch-full",
        "patch-locked",
        "after-full",
        "after-locked-long",
        "after-empty",
        "after-cut",
    ] {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                for (light, w) in [(false, 640), (true, 640), (false, 720), (true, 720)] {
                    check(case, lang, pixel, light, w);
                }
            }
        }
    }
    std::env::remove_var("SLOT_RUN");
    set_pixel(false);
}
