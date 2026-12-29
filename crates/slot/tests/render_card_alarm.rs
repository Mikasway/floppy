//! The alarm of a card that is out, of another card in its place, and of a resume state that is
//! gone, as it is drawn: in both styles, both languages, both bars, on both screens, whole and on
//! the screen. On its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps
//! the pictures, `SCRATCH_PNG_ONLY` those whose name starts so.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use raster::Raster;
use slot::app::App;
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::save_shelter::Place;
use slot::server::Space;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_store::{write_slot_state, Appearance, Core, Platform, SlotState};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::{label_font, set_pixel};
use slot_ui::{alarm_face, lettering, CartFace, Toast};

const NAMES: [&str; 3] =
    ["Emerald", "Pokemon Mystery Dungeon - Red Rescue Team", "Pokemon - Version Emeraude (France)"];
/// The room of a line of the alarm, and the size it is set in.
const ROOM: f32 = 560.0;
const LINE_PX: f32 = 20.0;

#[derive(Clone, Copy, PartialEq)]
enum Why {
    Out,
    Other,
    /// At the start after the one that had no room for it.
    Moment,
}

impl Why {
    const ALL: [Why; 3] = [Why::Out, Why::Other, Why::Moment];

    fn name(self) -> &'static str {
        ["out", "other", "moment"][self as usize]
    }

    fn cause(self) -> &'static str {
        ["card removed", "wrong card", "last moment lost"][self as usize]
    }

    fn toast(self) -> Toast {
        match self {
            Why::Moment => Toast::SaveMissing,
            _ => Toast::CardUnwritable,
        }
    }
}

fn has_a_card(root: &Path) -> bool {
    root.join("Saves").is_dir()
}

/// Room for a save, not for a resume state.
fn little(_: &Path) -> Space {
    Space { total: 64 << 20, free: 2 << 20, largest: None }
}

/// The run before, its save kept in the console and the resume state nowhere.
fn lose_the_moment(place: &Place, root: &Path, job: Job) {
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    held.open_shelter(place, root, &card);
    for dir in ["Saves", "States"] {
        let _ = std::fs::remove_dir_all(root.join(dir));
        std::fs::write(root.join(dir), b"").unwrap();
    }
    held.write(Job { resume: Resume::Write(vec![3; 64]), ..job }, &card);
    assert!(held.exposed(), "setup");
    for dir in ["Saves", "States"] {
        std::fs::remove_file(root.join(dir)).unwrap();
    }
}

/// A shelf whose card went out with a save still to write, or with another in its place, or one
/// that starts after a loss.
fn alarmed(own: &Path, root: &Path, stem: &str, state: SlotState, why: Why) -> App {
    write_slot_state(root, &SlotState { clock_set: true, language_picked: true, ..state }).unwrap();
    let job = Job {
        root: root.to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: stem.into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    if why == Why::Moment {
        let place = Place { space: little, ..Place::sound(own.to_owned()) };
        lose_the_moment(&place, root, job);
        let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
        a.open_shelter(&place);
        for _ in 0..2 {
            let now = a.now();
            a.tick_ms(now + 20);
        }
        return a;
    }
    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    a.open_shelter(&Place { mounted: has_a_card, ..Place::sound(own.to_owned()) });
    match why {
        Why::Other => std::fs::write(root.join("Config/card-id.txt"), [b'b'; 32]).unwrap(),
        _ => std::fs::remove_dir_all(root.join("Saves")).unwrap(),
    }
    a.held_saves().write(job, &CardWrites::default());
    // Tried again by the shelf itself, then said.
    for wait in [11_000, 20, 20] {
        let now = a.now();
        a.tick_ms(now + wait);
        a.finish_writes();
    }
    assert!(a.card_alarm(), "no alarm");
    a
}

/// The first and last columns with ink, in the rows of the last line.
fn ink(f: &CartFace) -> (f32, f32) {
    let lit = |x: &u32| (f.h - 30..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x60);
    let all: Vec<u32> = (0..f.w).filter(lit).collect();
    (all[0] as f32, all[all.len() - 1] as f32 + 1.0)
}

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

fn check(stem: &str, why: Why, lang: Lang, pixel: bool, light: bool, w: u32) {
    let what = format!(
        "{}-{}-{}-{}-{}-{w}",
        why.name(),
        ["short", "long", "french"][NAMES.iter().position(|n| *n == stem).unwrap()],
        if pixel { "pixel" } else { "normal" },
        if lang == Lang::Fr { "fr" } else { "en" },
        if light { "light" } else { "dark" },
    );
    let (d, own) = (tmp_root_with_carts(&[]), tempfile::tempdir().unwrap());
    let appearance = if light { Appearance::Light } else { Appearance::Dark };
    std::env::set_var("SLOT_LANG", if lang == Lang::Fr { "fr" } else { "en" });
    let state = SlotState { pixel_ui: pixel, appearance, ..SlotState::default() };
    let mut a = alarmed(own.path(), d.path(), stem, state, why);
    set_pixel(pixel);
    set_lang(lang);
    assert_eq!(a.alarm_toast(), Some(why.toast()), "{what}");
    let (file, cause) = a.failing_save().unwrap_or_else(|| panic!("{what}: nothing said"));
    assert_eq!(cause, why.cause(), "{what}");
    assert_ne!((lang, tr(cause).as_ref()), (Lang::Fr, cause), "{what}: still in English");
    // The cause and a short name are whole; a long name gives way, never the cause.
    let colon = if lang == Lang::Fr { " :" } else { ":" };
    // The game, not its file.
    let game = file.strip_suffix(".sav").or(file.strip_suffix(".state")).unwrap_or(&file);
    let said = format!("{game}{colon} {}", tr(cause));
    let font = label_font().unwrap();
    let line = lettering::fit_verbatim(font, &said, f32::MAX, 1, LINE_PX, LINE_PX);
    let whole = lettering::width(font, &line, &line.lines[0]);
    // The French one is whole or not with the cause.
    if stem != NAMES[2] {
        assert_eq!(whole <= ROOM, stem == NAMES[0], "{what}: {whole} px");
    }
    let face = alarm_face(why.toast(), Some((&file, cause)));
    let (left, right) = ink(&face);
    assert!(right - left <= ROOM + 4.0, "{what}: {left} to {right}");
    if whole <= ROOM {
        assert!((right - left - whole).abs() <= 6.0, "{what}: {} of {whole} px", right - left);
    }
    let only = std::env::var("SCRATCH_PNG_ONLY").unwrap_or_default();
    let pictures = std::env::var_os("SCRATCH_PNG_DIR").filter(|_| what.starts_with(&only));
    let mut raster = Raster::new();
    a.set_panel((w, OUT_H));
    // Slow, and nothing here reads the pixels.
    if pictures.is_some() {
        dress(&mut a, &mut raster, w, pixel, light);
    }
    let (wide, tall) = (face.w, face.h);
    let tex = raster.tex(wide, tall, face.rgba);
    a.set_toast_faces(vec![tex; Toast::all().len()]);
    let mut out = Vec::new();
    a.draw(&mut out);
    let at = out.iter().find_map(|d| match *d {
        Draw::Tex { x, y, w, h, tex: t, .. } if t == tex => Some((x, y, w, h)),
        _ => None,
    });
    let (x, y, dw, dh) = at.unwrap_or_else(|| panic!("{what}: no alarm"));
    assert_eq!((dw, dh), (wide as f32, tall as f32), "{what}: not at its own size");
    assert!(x + left >= 24.0 && x + right <= w as f32 - 24.0, "{what}: off the screen");
    assert!(y >= 0.0 && y + dh <= OUT_H as f32 - 60.0, "{what}: over the slot bar");
    println!("{what}: {whole:.0} px, drawn from {} to {}", x + left, x + right);
    if let Some(dir) = pictures {
        raster.draw(&out);
        save_png(&raster, w, &Path::new(&dir).join(format!("{what}.png")));
    }
}

#[test]
fn the_alarm_says_whole_that_the_card_is_not_the_one() {
    for lang in [Lang::Fr, Lang::En] {
        for pixel in [false, true] {
            for (light, w) in [(false, 640), (true, 640), (false, 720), (true, 720)] {
                for (stem, why) in NAMES.iter().flat_map(|n| Why::ALL.map(|why| (*n, why))) {
                    check(stem, why, lang, pixel, light, w);
                }
            }
        }
    }
    set_pixel(false);
    alarm_motion();
}

fn alarm_motion() {
    std::env::set_var("SLOT_LANG", "fr");
    for reduced_motion in [false, true] {
        let (card, own) = (tmp_root_with_carts(&[]), tempfile::tempdir().unwrap());
        let state = SlotState { reduced_motion, ..SlotState::default() };
        let mut app = alarmed(own.path(), card.path(), NAMES[0], state, Why::Out);
        let (file, cause) = app.failing_save().unwrap();
        let face = alarm_face(Toast::CardUnwritable, Some((&file, cause)));
        let mut raster = Raster::new();
        app.set_panel((640, OUT_H));
        let directory = std::env::var_os("SCRATCH_PNG_DIR");
        if directory.is_some() {
            dress(&mut app, &mut raster, 640, false, false);
        }
        let tex = raster.tex(face.w, face.h, face.rgba);
        app.set_toast_faces(vec![tex; Toast::all().len()]);
        let mut colours = Vec::new();
        for (frame, elapsed) in [0, 250].into_iter().enumerate() {
            app.tick_ms(app.now() + elapsed);
            let mut out = Vec::new();
            app.draw(&mut out);
            let colour = out.iter().find_map(|draw| match *draw {
                Draw::Rect { h, colour, .. } if h == slot_ui::ALARM_BAND_H && colour[0] > 0.3 => Some(colour),
                _ => None,
            }).expect("the red alarm band is visible");
            colours.push(colour);
            if let Some(dir) = &directory {
                raster.draw(&out);
                let name = format!("motion-{reduced_motion}-{frame}.png");
                save_png(&raster, 640, &Path::new(dir).join(name));
            }
        }
        assert_eq!(colours[0] == colours[1], reduced_motion);
    }
}
