//! The album of the states as it is drawn: a save, « Session Start » and « Before Load » with
//! their date, in both styles, both languages and at each width. `SCRATCH_PNG_DIR` keeps the
//! pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{tmp_root_with_carts, StubSnapshot};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Language, Moment, Platform, SlotState, StateRing};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    album_legend_face, album_title_face, hud_word, photo_face, protect_tag_face, toast_face, Draw, TexId, Toast, LEGEND,
    PLATE_H, TITLE_W,
};

const NOW: &str = "2026-12-26_16-20-00";

/// A bright scene, the hard case for the words over it: sky, hills at `x`, and a sun.
fn scene(x: u32) -> Vec<u8> {
    let (w, h) = (slot_ui::PHOTO_W, slot_ui::PHOTO_H);
    let mut rgb = Vec::new();
    for y in 0..h {
        for at in 0..w {
            let hill = 100 + (at + x).abs_diff(120) / 4;
            let sun = (at as i32 - 190).pow(2) + (y as i32 - 30).pow(2) < 200;
            rgb.extend(match (sun, y > hill) {
                (true, _) => [255u8, 240, 170],
                (_, true) => [90, 170, 80],
                _ => [190, 225, 250],
            });
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
    out
}

fn fill(root: &Path) {
    let r = StateRing::new(root, Platform::Gba, Core::Mgba, "Emerald");
    r.push(b"s", &scene(0), "2026-12-26_16-15-00").unwrap();
    r.keep_moment(Moment::BeforeLoad, b"s", &scene(30), "2026-12-26_16-02-00").unwrap();
    r.keep_moment(Moment::SessionStart, b"s", &scene(60), "2026-12-26_15-40-00").unwrap();
    for day in 10..19 {
        r.push(b"s", &scene(day), &format!("2026-12-{day}_20-00-00")).unwrap();
    }
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    fill(d.path());
    let state = SlotState {
        cart: Some("Emerald".into()),
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_snapshot(StubSnapshot::boxed());
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.set_game_ready(true);
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    a.apply(Action::Polaroids);
    let photos: Vec<_> = a.polaroid_entries().iter().map(photo_face).collect();
    assert_eq!(photos.len(), 12, "{what}");
    a.set_polaroid_faces(photos.into_iter().map(|f| r.tex(f.w, f.h, f.rgba)).collect());
    let legends = LEGEND.iter().map(|(key, label)| {
        let (tex, w, _) = up(&mut r, album_legend_face(key, label, *key == "A"));
        (tex, w)
    });
    let legends = legends.collect();
    a.set_legend_faces(legends);

    // On two panels the menus stand on the bottom one.
    let screen = if a.two_panels() { Screen::Bottom } else { Screen::Top };
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for name in ["1-save", "2-before-load", "3-session-start"] {
        let date = a.polaroid_date();
        assert_eq!(date.is_some(), name != "1-save", "{what}: {name}");
        let face = album_title_face(&a.polaroid_title(NOW), date.as_deref());
        // The clock and the battery stand at the ends of the same plate.
        let ink = (0..face.w).filter(|x| (0..face.h).any(|y| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 40));
        let (left, right) = (ink.clone().min().unwrap(), ink.max().unwrap());
        assert!(((left + right) as i32 - TITLE_W as i32).abs() <= 3, "{what}: {name} off centre");
        let (tex, ..) = up(&mut r, face);
        a.set_polaroid_title_face(tex);
        let mut out = Vec::new();
        a.draw_screen(screen, &mut out);
        // The photo fills the screen, which the raster only knows how to do with a texture.
        for d in &mut out {
            if let Draw::Shot { tex } = *d {
                let (w, h) = (size.0 as f32, size.1 as f32);
                *d = Draw::Tex { x: 0.0, y: 0.0, w, h, tex, alpha: 1.0 };
            }
        }
        let px = shoot(&mut r, &out, size);
        save_png(&px, size, &format!("{name}-{what}"));
        let plate = px[..(PLATE_H as u32 * size.0 * 4) as usize].to_vec();
        assert!(!seen.contains(&plate), "{what}: {name} has the title of one before");
        seen.push(plate);
        a.apply(Action::GbaDown(Btn::Right));
        // Held, it would go on.
        a.apply(Action::GbaUp(Btn::Right));
    }

    // The tag of a save, and what START and Y say of it.
    let title = up(&mut r, album_title_face("2026-12-18 20:00", None)).0;
    a.set_polaroid_title_face(title);
    let (clock, w, _) = up(&mut r, hud_word("21:48", [255; 3]));
    a.set_shelf_clock_face(clock, w);
    let tags = [false, true].map(|on| up(&mut r, protect_tag_face(on)));
    a.set_protect_faces(tags);
    let toasts = Toast::all().into_iter().map(|t| match t {
        Toast::StateProtected | Toast::StateUnprotected | Toast::ProtectedFull => {
            let f = toast_face(t);
            r.tex(f.w, f.h, f.rgba)
        }
        _ => TexId::from_raw(1),
    });
    let toasts = toasts.collect();
    a.set_toast_faces(toasts);
    let mut look = |a: &App, name: &str| {
        let mut out = Vec::new();
        a.draw_screen(screen, &mut out);
        for d in &mut out {
            if let Draw::Shot { tex } = *d {
                let (w, h) = (size.0 as f32, size.1 as f32);
                *d = Draw::Tex { x: 0.0, y: 0.0, w, h, tex, alpha: 1.0 };
            }
        }
        let px = shoot(&mut r, &out, size);
        save_png(&px, size, &format!("{name}-{what}"));
        let drawn = |face| out.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if *tex == face));
        (px, drawn(title), drawn(clock))
    };
    let (free, title, clock) = look(&a, "4-not-protected");
    assert!(title && clock, "{what}");
    let at = a.now();
    a.apply(Action::GbaDown(Btn::Start));
    // Past its fade in: the message as it stands.
    a.tick_ms(at + 600);
    let (said, title, clock) = look(&a, "5-protected-said");
    assert_eq!(a.toast(), Some(Toast::StateProtected), "{what}");
    // The pixel message is a frame clear of the clock, the normal one goes across the plate.
    assert_eq!((title, clock), (false, pixel), "{what}: read through the message");
    a.tick_ms(10_000);
    let (kept, title, clock) = look(&a, "6-protected");
    assert!(title && clock, "{what}: they did not come back");
    let shown = a.polaroid_stamp().map(str::to_string);
    assert!(a.polaroid_entries().iter().any(|e| Some(&e.stamp) == shown.as_ref() && e.protected), "{what}");
    assert!(free != kept && said != kept, "{what}: nothing shows it");
}

#[test]
fn the_album_names_and_dates_what_slot_kept_by_itself() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                check(lang, pixel, panel);
            }
        }
    }
}
