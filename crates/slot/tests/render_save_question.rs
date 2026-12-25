//! The question between two saves as it is drawn, in both styles, both languages, on both
//! screens: nothing leaves the frame and no date is cut. On its own: the style and the language
//! are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot::save_choice::{store, Aside, Choice};
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{save_question_faces, UndoFace};

const LONG: &str = "Console du salon de Mimi";
const WHOLE: &str = "WWWWWWWWWWWWWWWWWWWWWWWW";

struct Case {
    name: &'static str,
    from: &'static str,
    title: Option<&'static str>,
    dated: bool,
}

const CASES: [Case; 5] = [
    Case { name: "simple", from: "Salon", title: None, dated: true },
    Case { name: "long", from: LONG, title: None, dated: true },
    Case { name: "undated", from: "", title: None, dated: false },
    Case { name: "psp", from: "Salon", title: Some("Lumines"), dated: true },
    Case { name: "widest", from: WHOLE, title: Some("Metal Gear Solid: Portable Ops Plus - The Whole Story"), dated: true },
];

fn put(root: &std::path::Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A `PARAM.SFO` that holds a title alone.
fn sfo(title: &str) -> Vec<u8> {
    let long = |n: usize| (n as u32).to_le_bytes();
    let mut out = b"\0PSF\x01\x01\0\0".to_vec();
    out.extend([long(36), long(42), long(1)].concat());
    out.extend([0, 0, 4, 2]);
    out.extend([long(title.len() + 1), long(title.len() + 1), long(0)].concat());
    out.extend(b"TITLE\0");
    out.extend(title.bytes().chain([0]));
    out
}

fn asked(root: &std::path::Path, case: &Case, state: SlotState) -> App {
    let (game, path) = match case.title {
        Some(_) => ("Saves/PSP/SAVEDATA/ULES00001", "Saves/PSP/SAVEDATA/ULES00001/PARAM.SFO"),
        None => ("Saves/GBA/Game.sav", "Saves/GBA/Game.sav"),
    };
    let rom = if case.title.is_some() { "Games/PSP/Game.iso" } else { "Games/GBA/Game.gba" };
    put(root, rom, &[0; 0x8000]);
    put(root, path, &case.title.map(sfo).unwrap_or_default());
    let at = std::time::Duration::from_secs(if case.dated { 1_798_150_500 } else { 9 });
    let file = std::fs::File::options().write(true).open(root.join(path)).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + at).unwrap();
    drop(file);
    let copy = format!("Backups/sync/2026-12-24/{path}");
    put(root, &copy, b"here");
    let note = Choice {
        game: game.into(),
        from: "bbbb0002".into(),
        from_name: case.from.into(),
        mine_time: 1_798_148_400,
        files: vec![Aside { path: path.into(), copy }],
        ..Choice::default()
    };
    store::save(root, &[note]).unwrap();
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    a
}

/// The first and last columns with ink.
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
    let rows = px.chunks_exact(OUT_W as usize * 4).flat_map(|r| &r[..w as usize * 4]);
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let px: Vec<u8> = rows.copied().collect();
    e.write_header().unwrap().write_image_data(&px).unwrap();
}

/// The bar's own pictures and the ground, as the frontend hands them.
fn dress(a: &mut App, raster: &mut Raster, w: u32, pixel: bool, light: bool) {
    let ground = slot_ui::blur_background_at(w, OUT_H).expect("a ground");
    let ground = raster.tex(w, OUT_H, ground);
    a.set_panel((w, OUT_H));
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
    let h = back.len() as u32 / 4 / OUT_W;
    let back = raster.tex(OUT_W, h, back.to_vec());
    let front = raster.tex(OUT_W, front.len() as u32 / 4 / OUT_W, front.to_vec());
    a.set_slot_faces(back, front);
}

fn check(case: &Case, lang: Lang, pixel: bool, light: bool, clock_12h: bool, w: u32) {
    let what = format!(
        "{}-{}-{}-{}{}-{w}",
        case.name,
        if pixel { "pixel" } else { "normal" },
        if lang == Lang::Fr { "fr" } else { "en" },
        if light { "light" } else { "dark" },
        if clock_12h { "-12h" } else { "" },
    );
    let d = tmp_root_with_carts(&[]);
    let appearance = if light { Appearance::Light } else { Appearance::Dark };
    let state = SlotState { pixel_ui: pixel, appearance, clock_24h: !clock_12h, ..SlotState::default() };
    std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
    let mut a = asked(d.path(), case, state);
    set_pixel(pixel);
    set_lang(lang);
    let mut raster = Raster::new();
    dress(&mut a, &mut raster, w, pixel, light);
    let words = a.save_question().unwrap_or_else(|| panic!("{what}: nothing asked")).words().clone();
    let faces = save_question_faces(&words);
    let texes: Vec<_> = faces.iter().map(|f| (raster.tex(f.w, f.h, f.rgba.clone()), f.w, f.h)).collect();
    a.set_save_question_faces(texes.clone());
    for state in ["there", "mine", "working"] {
        match state {
            "mine" => a.apply(Action::GbaDown(Btn::Down)),
            "working" => a.apply(Action::GbaDown(Btn::A)),
            _ => {}
        }
        let mut out = Vec::new();
        a.draw(&mut out);
        let at = |i: usize| {
            out.iter().find_map(|d| match *d {
                Draw::Tex { x, y, tex, .. } if tex == texes[i].0 => Some((x, y)),
                _ => None,
            })
        };
        let rows = if state == "there" { [2, 3] } else { [1, 4] };
        let game = words.game.as_ref().map(|_| 10);
        let lines: Vec<usize> = [Some(0), game, Some(rows[0]), Some(rows[1]), Some(5)].into_iter().flatten().collect();
        let mut below = 0.0;
        for i in lines {
            let (x, y) = at(i).unwrap_or_else(|| panic!("{what} {state}: face {i} is missing"));
            let (left, right) = ink(&faces[i]);
            assert!(x + left >= 24.0 && x + right <= w as f32 - 24.0, "{what} {state}: face {i} from {} to {}", x + left, x + right);
            assert!(y >= below, "{what} {state}: face {i} over the line above");
            below = y + faces[i].h as f32;
        }
        assert!(below <= OUT_H as f32 - 60.0, "{what} {state}: over the slot bar");
        let legends = (6..10).filter(|i| at(*i).is_some()).count();
        assert_eq!(legends, if state == "working" { 0 } else { 2 }, "{what} {state}");
        // Slow, and nothing above reads the pixels.
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            raster.draw(&out);
            save_png(&raster, w, &format!("{what}-{state}"));
        }
    }
}

#[test]
fn the_question_is_whole_in_every_style_and_language() {
    for case in &CASES {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [true, false] {
                for w in [640, 720] {
                    check(case, lang, pixel, false, false, w);
                }
            }
        }
    }
    // The light bar, and the widest dates.
    for pixel in [true, false] {
        for lang in [Lang::Fr, Lang::En] {
            check(&CASES[0], lang, pixel, true, false, 640);
            check(&CASES[4], lang, pixel, false, true, 640);
        }
    }
}
