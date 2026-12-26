//! The kept copies of a game as they are drawn, in both styles, both languages, on both screens:
//! centred, nothing past the margins, nothing over the slot. On its own: the style and the
//! language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::time::{Duration, Instant, UNIX_EPOCH};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    footer_ink, quick_label_cuts, quick_label_face, quick_legend_faces,
    quick_name_pointer_face, quick_pointer_face, quick_value_face, save_list_faces, toast_face,
    QuickMenuFaces, QuickRow, QuickValue, TexId, Toast, UndoFace, SAVE_ROWS,
};

struct Case {
    name: &'static str,
    stem: &'static str,
    copies: usize,
}

const LONG: &str = "The Legend of the Quite Remarkably Long Game Name - Second Quest Deluxe Edition (USA, Europe) (Rev 2)";
const CASES: [Case; 4] = [
    Case { name: "one", stem: "Emerald", copies: 1 },
    Case { name: "five", stem: "Emerald", copies: 4 },
    Case { name: "ten", stem: "Emerald", copies: 9 },
    Case { name: "long", stem: LONG, copies: 6 },
];

#[derive(Clone, Copy)]
struct Look {
    lang: Lang,
    pixel: bool,
    light: bool,
    clock_24h: bool,
    w: u32,
}

impl Look {
    fn said(&self, name: &str) -> String {
        format!(
            "{name}-{}-{}-{}{}-{}",
            if self.pixel { "pixel" } else { "normal" },
            if self.lang == Lang::Fr { "fr" } else { "en" },
            if self.light { "light" } else { "dark" },
            if self.clock_24h { "" } else { "-12h" },
            self.w,
        )
    }
}

fn put(root: &std::path::Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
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
    // Slow to make, and the same for all of a width.
    static GROUNDS: std::sync::Mutex<Vec<(u32, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());
    let mut grounds = GROUNDS.lock().unwrap();
    if !grounds.iter().any(|(of, _)| *of == w) {
        grounds.push((w, slot_ui::blur_background_at(w, OUT_H).expect("a ground")));
    }
    let ground = grounds.iter().find(|(of, _)| *of == w).unwrap().1.clone();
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

/// The game with its copies, one of each origin, the last from a clock never set.
fn card(root: &std::path::Path, case: &Case) {
    let sav = format!("Saves/GBA/{}.sav", case.stem);
    put(root, &format!("Games/GBA/{}.gba", case.stem), &[0; 0x8000]);
    let dated = |path: &str, bytes: &[u8], at: u64| {
        put(root, path, bytes);
        let file = std::fs::File::options().write(true).open(root.join(path)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    };
    dated(&sav, b"now", 1_798_150_500);
    let origins = ["sync", "web", "before-load", "link", "restore", "saves", "play"];
    for i in 0..case.copies {
        let origin = origins[i % origins.len()];
        if i == case.copies - 1 && i > 0 {
            dated(&format!("Backups/{origin}/2019-05-01/{sav}"), &[i as u8 + 1; 40], 1_556_712_000);
            continue;
        }
        // 2026-12-23, then a day less each time.
        let day = 23 - i;
        let at = 1_797_984_000 + 72_000 - i as u64 * 86_400;
        dated(&format!("Backups/{origin}/2026-12-{day}/{sav}"), &[i as u8 + 1; 40], at);
    }
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn to_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    for row in [QuickRow::System, QuickRow::KeptCopies] {
        while a.quick_menu() != Some(row) {
            press(a, Btn::Down);
        }
        press(a, Btn::A);
    }
}

fn boot(root: &std::path::Path, look: Look, raster: &mut Raster) -> App {
    let appearance = if look.light { Appearance::Light } else { Appearance::Dark };
    let state = SlotState {
        clock_set: true,
        pixel_ui: look.pixel,
        appearance,
        clock_24h: look.clock_24h,
        ..SlotState::default()
    };
    write_slot_state(root, &state).unwrap();
    std::env::set_var("SLOT_LANG", if look.lang == Lang::Fr { "fr" } else { "en" });
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    set_pixel(look.pixel);
    set_lang(look.lang);
    dress(&mut a, raster, look.w, look.pixel, look.light);
    a
}

fn until(a: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(a) {
        assert!(Instant::now() < end, "{what}: it never ends");
        std::thread::sleep(Duration::from_millis(2));
        a.update(1.0 / 60.0);
    }
}

fn check(case: &Case, look: Look) {
    let what = look.said(case.name);
    let d = tmp_root_with_carts(&[]);
    card(d.path(), case);
    let mut raster = Raster::new();
    let mut a = boot(d.path(), look, &mut raster);
    to_row(&mut a);
    until(&mut a, &what, |a| a.copies_screen().is_some_and(|c| c.shown().is_some()));
    let last = case.copies;
    for (at, working) in [(0, false), (1, false), ((last / 2).max(1), false), (last, false), (last, true)] {
        let what = format!("{what}-{at}{}", if working { "-working" } else { "" });
        while a.copies_screen().unwrap().shown().unwrap().picked < at {
            press(&mut a, Btn::Down);
        }
        let list = a.copies_screen().unwrap().shown().unwrap().clone();
        assert_eq!((list.rows.len(), list.picked), (case.copies + 1, at), "{what}");
        let first = list.start();
        assert!((first..first + SAVE_ROWS).contains(&at), "{what}: the row picked is not shown");
        let faces = save_list_faces(&list);
        let texes: Vec<_> = faces.iter().map(|f| (raster.tex(f.w, f.h, f.rgba.clone()), f.w, f.h)).collect();
        a.set_copies_faces(texes.clone());
        if working {
            a.apply(Action::GbaDown(Btn::A));
        }
        let mut out = Vec::new();
        a.draw(&mut out);
        let place = |i: usize| {
            out.iter().find_map(|d| match *d {
                Draw::Tex { x, y, w, h, tex, .. } if tex == texes[i].0 => Some((x, y, w, h)),
                _ => None,
            })
        };
        let wide = look.w as f32;
        let mut below = 0.0;
        for (i, face) in faces.iter().enumerate().take(4) {
            let (x, y, w, h) = place(i).unwrap_or_else(|| panic!("{what}: face {i} is missing"));
            assert_eq!((w, h), (face.w as f32, face.h as f32), "{what}: face {i} is scaled");
            let (left, right) = ink(face);
            let (left, right) = (x + left, x + right);
            assert!(left >= 24.0 && right <= wide - 24.0, "{what}: face {i} from {left} to {right}");
            let off = (left + right - wide) / 2.0;
            assert!(off.abs() <= 2.0, "{what}: face {i} is {off} off the middle");
            assert!(y >= below, "{what}: face {i} over the line above");
            below = y + h;
        }
        assert!(below <= OUT_H as f32 - 60.0, "{what}: {below}, over the slot bar");
        let legends: Vec<_> = (4..8).filter_map(place).collect();
        let want = if working { 0 } else { 1 + usize::from(at > 0) };
        assert_eq!(legends.len(), want, "{what}");
        assert!(legends.iter().all(|(x, _, w, _)| *x >= 0.0 && x + w <= wide), "{what}: {legends:?}");
        // Slow, and nothing above reads the pixels.
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            raster.draw(&out);
            save_png(&raster, look.w, &what);
        }
    }
}

/// The short messages, each where it is said.
fn check_said(look: Look) {
    for (toast, rom, copies) in [
        (Toast::SavePutBack, "Games/GBA/Emerald.gba", 1),
        (Toast::NoCopies, "Games/GBA/Emerald.gba", 0),
        (Toast::SaveOfChd, "Games/PSP/Game.chd", 0),
        (Toast::SaveNotKnown, "Games/PSP/Game.iso", 0),
        (Toast::SaveTooBig, "Games/NEOGEO/mslug.neo", 0),
    ] {
        let what = look.said(&format!("said-{toast:?}"));
        let d = tmp_root_with_carts(&[]);
        put(d.path(), rom, &[0; 0x8000]);
        if copies > 0 {
            card(d.path(), &CASES[0]);
        }
        if toast == Toast::SaveTooBig {
            let big = d.path().join("Saves/NEOGEO/mslug.nv");
            std::fs::create_dir_all(big.parent().unwrap()).unwrap();
            std::fs::File::create(big).unwrap().set_len(slot::save_backup::whole::MOST + 1).unwrap();
        }
        let mut raster = Raster::new();
        let mut a = boot(d.path(), look, &mut raster);
        let face = toast_face(toast);
        let tex = raster.tex(face.w, face.h, face.rgba);
        a.set_toast_faces(vec![tex; Toast::all().len()]);
        to_row(&mut a);
        if copies > 0 {
            until(&mut a, &what, |a| a.copies_screen().is_some_and(|c| c.shown().is_some()));
            press(&mut a, Btn::Down);
            press(&mut a, Btn::A);
        }
        until(&mut a, &what, |a| a.toast() == Some(toast));
        let mut out = Vec::new();
        a.draw(&mut out);
        let (x, w) = out
            .iter()
            .find_map(|d| match *d {
                Draw::Tex { x, w, tex: t, .. } if t == tex => Some((x, w)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{what}: not drawn"));
        assert!(x >= 0.0 && x + w <= look.w as f32, "{what}: from {x}, {w} wide");
        assert!((x + w / 2.0 - look.w as f32 / 2.0).abs() <= 1.0, "{what}: not in the middle");
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            raster.draw(&out);
            save_png(&raster, look.w, &what);
        }
    }
}

/// The System page as the frontend dresses it: the row is one like the others for every console.
fn check_row(look: Look) {
    for (rom, name) in [("Games/GBA/Emerald.gba", "row-gba"), ("Games/PSP/Game.iso", "row-psp")] {
        let what = look.said(name);
        let d = tmp_root_with_carts(&[]);
        put(d.path(), rom, &[0; 0x8000]);
        let mut r = Raster::new();
        let mut a = boot(d.path(), look, &mut r);
        let mut up = |f: UndoFace| (r.tex(f.w, f.h, f.rgba), f.w, f.h);
        let labels: Vec<_> =
            QuickRow::ALL.iter().map(|row| [false, true].map(|lit| up(quick_label_face(*row, lit)))).collect();
        let mut legend = |light| {
            quick_legend_faces(footer_ink(light)).map(|f| {
                let (tex, w, _) = up(f);
                (tex, w)
            })
        };
        let (dark, light) = (legend(false), legend(true));
        let none = up(quick_name_pointer_face());
        a.set_quick_menu_faces(QuickMenuFaces {
            labels: labels.clone(),
            label_cuts: QuickRow::ALL.iter().map(|row| quick_label_cuts(*row)).collect(),
            pointer: up(quick_pointer_face()),
            values: QuickValue::ALL
                .iter()
                .map(|v| [false, true].map(|lit| up(quick_value_face(v.text(), lit))))
                .collect(),
            legend: dark,
            legend_light: light,
            descriptions: [none; 2],
            language_heading: none,
            name_pointer: none,
        });
        a.apply(Action::QuickMenu);
        while a.quick_menu() != Some(QuickRow::System) {
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::A);
        while a.quick_menu() != Some(QuickRow::KeptCopies) {
            press(&mut a, Btn::Down);
        }
        for _ in 0..40 {
            a.update(1.0 / 60.0);
        }
        let mut out = Vec::new();
        a.draw(&mut out);
        let drawn = |of: TexId| out.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if *tex == of));
        let word = labels[QuickRow::KeptCopies.index()];
        assert!(word.iter().any(|(tex, ..)| drawn(*tex)), "{what}");
        for d in &out {
            let Draw::Tex { x, tex, .. } = *d else { continue };
            let Some(w) = labels.iter().flatten().find(|l| l.0 == tex).map(|l| l.1) else {
                continue;
            };
            assert!(x >= 0.0 && x + w as f32 <= look.w as f32, "{what}: a row off the screen");
        }
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            r.draw(&out);
            save_png(&r, look.w, &what);
        }
    }
}

fn check_all(lang: Lang, pixel: bool) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for w in [640, 720] {
        for (light, clock_24h) in [(false, true), (true, true), (false, false)] {
            let look = Look { lang, pixel, light, clock_24h, w };
            for case in &CASES {
                check(case, look);
            }
            check_said(look);
            check_row(look);
        }
    }
}

// Apart, so that the pictures can be made side by side, each in its own process.
#[test]
fn the_copies_are_whole_in_french() {
    check_all(Lang::Fr, false);
}

#[test]
fn the_copies_are_whole_in_french_pixels() {
    check_all(Lang::Fr, true);
}

#[test]
fn the_copies_are_whole_in_english() {
    check_all(Lang::En, false);
}

#[test]
fn the_copies_are_whole_in_english_pixels() {
    check_all(Lang::En, true);
}
