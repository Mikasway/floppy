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
use slot_ui::{save_question_faces, toast_face, Toast, UndoFace};

const LONG: &str = "Console du salon de Mimi";
const WHOLE: &str = "WWWWWWWWWWWWWWWWWWWWWWWW";

struct Case {
    name: &'static str,
    from: &'static str,
    title: Option<&'static str>,
    /// When the save in place was made, then the one of here.
    times: [u64; 2],
}

const EVENING: [u64; 2] = [1_798_150_500, 1_798_148_400];

const CASES: [Case; 8] = [
    Case { name: "simple", from: "Salon", title: None, times: EVENING },
    Case { name: "long", from: LONG, title: None, times: EVENING },
    Case { name: "undated", from: "", title: None, times: [9, EVENING[1]] },
    Case { name: "psp", from: "Salon", title: Some("Lumines"), times: EVENING },
    Case { name: "widest", from: WHOLE, title: Some("Metal Gear Solid: Portable Ops Plus - The Whole Story"), times: EVENING },
    // 2027-01-03 and 2026-12-24.
    Case { name: "years", from: "Salon", title: None, times: [1_799_000_100, EVENING[1]] },
    Case { name: "psp-unreadable", from: "Salon", title: Some("ルミネス"), times: EVENING },
    Case { name: "psp-partly", from: "Salon", title: Some("モンスターハンター Portable 3rd"), times: EVENING },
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
    let at = std::time::Duration::from_secs(case.times[0]);
    let file = std::fs::File::options().write(true).open(root.join(path)).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + at).unwrap();
    drop(file);
    let copy = format!("Backups/sync/2026-12-24/{path}");
    put(root, &copy, b"here");
    let note = Choice {
        game: game.into(),
        from: "bbbb0002".into(),
        from_name: case.from.into(),
        mine_time: case.times[1],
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

/// The first row with ink from `from` down, in the last columns: those of a date.
fn date_top(f: &UndoFace, from: u32) -> u32 {
    let lit = |x: u32, y: u32| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x60;
    (from..f.h).find(|y| (f.w - 60..f.w).any(|x| lit(x, *y))).expect("no date")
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
    match (case.name, lang) {
        ("psp-unreadable", Lang::Fr) => assert_eq!(words.game.as_deref(), Some("Jeu PSP inconnu"), "{what}"),
        ("psp-unreadable", _) => assert_eq!(words.game.as_deref(), Some("Unknown PSP game"), "{what}"),
        ("psp-partly", _) => assert_eq!(words.game.as_deref(), Some("Portable 3rd"), "{what}"),
        _ => {}
    }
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
        let choices = if state == "there" { 1 } else { 2 };
        let game = words.game.as_ref().map(|_| 8);
        let lines: Vec<usize> = [Some(0), game, Some(choices), Some(3)].into_iter().flatten().collect();
        let mut below = 0.0;
        for i in lines {
            let (x, y) = at(i).unwrap_or_else(|| panic!("{what} {state}: face {i} is missing"));
            let (left, right) = ink(&faces[i]);
            assert!(x + left >= 24.0 && x + right <= w as f32 - 24.0, "{what} {state}: face {i} from {} to {}", x + left, x + right);
            assert!(y >= below, "{what} {state}: face {i} over the line above");
            below = y + faces[i].h as f32;
        }
        assert!(below <= OUT_H as f32 - 60.0, "{what} {state}: over the slot bar");
        // The two choices closer to each other than to the lines around them.
        let pair = &faces[choices];
        assert_eq!(pair.h, 80, "{what} {state}");
        let apart = date_top(pair, 40) - date_top(pair, 0);
        assert!(apart.abs_diff(40) <= 1, "{what} {state}: the choices are {apart} apart");
        let legends = (4..8).filter(|i| at(*i).is_some()).count();
        assert_eq!(legends, if state == "working" { 0 } else { 2 }, "{what} {state}");
        // Slow, and nothing above reads the pixels.
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            raster.draw(&out);
            save_png(&raster, w, &format!("{what}-{state}"));
        }
    }
}

/// The card refuses the answer: the short message over the shelf.
fn check_refused(lang: Lang, pixel: bool, light: bool, w: u32) {
    let what = format!(
        "refused-{}-{}-{}-{w}",
        if pixel { "pixel" } else { "normal" },
        if lang == Lang::Fr { "fr" } else { "en" },
        if light { "light" } else { "dark" },
    );
    let d = tmp_root_with_carts(&[]);
    std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
    let appearance = if light { Appearance::Light } else { Appearance::Dark };
    let state = SlotState { pixel_ui: pixel, appearance, ..SlotState::default() };
    let mut a = asked(d.path(), &CASES[0], state);
    set_pixel(pixel);
    set_lang(lang);
    let mut raster = Raster::new();
    dress(&mut a, &mut raster, w, pixel, light);
    let face = toast_face(Toast::SaveNotChanged);
    let tex = raster.tex(face.w, face.h, face.rgba);
    a.set_toast_faces(vec![tex; Toast::all().len()]);
    // A file where the copy of the save in place would go.
    put(d.path(), "Backups/restore", b"");
    a.apply(Action::GbaDown(Btn::Down));
    a.apply(Action::GbaDown(Btn::A));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while a.toast() != Some(Toast::SaveNotChanged) {
        assert!(std::time::Instant::now() < end, "{what}: nothing said");
        std::thread::sleep(std::time::Duration::from_millis(2));
        a.update(1.0 / 60.0);
    }
    let mut out = Vec::new();
    a.draw(&mut out);
    let (x, wide) = out
        .iter()
        .find_map(|d| match *d {
            Draw::Tex { x, w, tex: t, .. } if t == tex => Some((x, w)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{what}: not drawn"));
    assert!(x >= 0.0 && x + wide <= w as f32, "{what}: from {x}, {wide} wide");
    if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
        raster.draw(&out);
        save_png(&raster, w, &what);
    }
}

/// Every case on both screens: the dark bar, the light one, the hour on 12.
fn check_all(lang: Lang, pixel: bool) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for w in [640, 720] {
        for case in &CASES {
            for (light, clock_12h) in [(false, false), (true, false), (false, true)] {
                check(case, lang, pixel, light, clock_12h, w);
            }
        }
        for light in [false, true] {
            check_refused(lang, pixel, light, w);
        }
    }
}

// Apart, so that the pictures can be made side by side, each in its own process.
#[test]
fn the_question_is_whole_in_french() {
    check_all(Lang::Fr, false);
}

#[test]
fn the_question_is_whole_in_french_pixels() {
    check_all(Lang::Fr, true);
}

#[test]
fn the_question_is_whole_in_english() {
    check_all(Lang::En, false);
}

#[test]
fn the_question_is_whole_in_english_pixels() {
    check_all(Lang::En, true);
}
