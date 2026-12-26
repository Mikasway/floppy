//! The screenshots under a message, « Screenshot Failed » when the card refused one just before they
//! were opened: it takes the place of the title, in the grid and full screen, in both styles, both languages and
//! at each width. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, reach, tmp_root_with_carts};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{Platform, ShotDir};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    album_legend_face, album_title_face, hud_word, toast_face, word_face, Draw, QuickRow, ShotMode, TexId, Toast,
    SHOT_HINTS,
};

/// A sky over a hill whose top is at `x`: a bright picture, the hard case for the words over it.
fn scene(x: u32) -> Vec<u8> {
    let at = |i: u32| (i % 640, i / 640);
    let ink = |(px, y): (u32, u32)| match y > 250 + px.abs_diff(x) / 3 {
        true => [90, 170, 80, 255],
        false => [190, 225, 250, 255],
    };
    (0..640 * 480).flat_map(|i| ink(at(i))).collect()
}

fn press(a: &mut App, b: Btn) {
    a.apply(Action::GbaDown(b));
    a.apply(Action::GbaUp(b));
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if lang == Lang::Fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, pixel);
    // Cut short, so that it is never written: it is told at the next tick, in the screenshots. The
    // next ones are, so the alarm of the card is off.
    a.shot_taken(640, 480, Vec::new());
    for x in [120, 260, 400, 540] {
        a.shot_taken(640, 480, scene(x));
    }
    a.flush_shots();
    a.apply(Action::QuickMenu);
    for row in [QuickRow::More, QuickRow::Screenshots] {
        reach(&mut a, row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        press(&mut a, Btn::A);
    }
    assert_eq!(a.toast(), None, "{what}: said before they were opened");
    a.tick_ms(a.now());
    // They are listed on a thread of their own.
    for _ in 0..2000 {
        if a.shot_viewer().is_some_and(|v| !v.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        a.tick_ms(a.now());
    }
    let shots = ShotDir::new(d.path(), Platform::Gba, "Emerald").list().unwrap();
    assert_eq!(shots.len(), 4, "{what}");
    let photo = r.tex(640, 480, scene(400));
    for s in &shots {
        a.set_shot_thumb(&s.path, Some((photo, 640, 480)));
    }
    let title = up(&mut r, album_title_face("2026-12-18 20:00", None)).0;
    a.set_polaroid_title_face(title);
    let (clock, w, _) = up(&mut r, hud_word("21:48", [255; 3]));
    a.set_shelf_clock_face(clock, w);
    let hints = SHOT_HINTS.iter().map(|(key, label)| {
        let (tex, w, _) = up(&mut r, album_legend_face(key, label, false));
        (tex, w)
    });
    let hints = hints.collect();
    a.set_shot_hint_faces(hints);
    let (count, w, _) = up(&mut r, word_face("1/4"));
    a.set_shot_count_face(Some((count, w)));
    let faces = Toast::all().into_iter().map(|t| match t {
        Toast::ShotFailed => {
            let f = toast_face(t);
            r.tex(f.w, f.h, f.rgba)
        }
        _ => TexId::from_raw(1),
    });
    let faces = faces.collect();
    a.set_toast_faces(faces);

    // On two panels the menus stand on the bottom one.
    let screen = if a.two_panels() { Screen::Bottom } else { Screen::Top };
    let mut look = |a: &App, name: &str| {
        let mut out = Vec::new();
        a.draw_screen(screen, &mut out);
        save_png(&shoot(&mut r, &out, size), size, &format!("{name}-{what}"));
        let drawn = |face| out.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if *tex == face));
        (drawn(title), drawn(clock))
    };
    let mode = |a: &App| a.shot_viewer().map(|v| v.mode());
    // Past its fade in: the message as it stands. The pixel one is a frame clear of the clock, the
    // normal one goes across the plate.
    a.tick_ms(a.now() + 600);
    assert_eq!((a.toast(), mode(&a)), (Some(Toast::ShotFailed), Some(ShotMode::Grid)), "{what}");
    assert_eq!(look(&a, "1-grid-said"), (false, pixel), "{what}: read through the message");
    press(&mut a, Btn::A);
    a.set_shot_face(Some((photo, 640, 480)));
    assert_eq!((a.toast(), mode(&a)), (Some(Toast::ShotFailed), Some(ShotMode::Full)), "{what}");
    assert_eq!(look(&a, "2-full-said"), (false, pixel), "{what}: read through the message");
    a.tick_ms(a.now() + 10_000);
    assert_eq!(a.toast(), None, "{what}");
    assert_eq!(look(&a, "3-full"), (true, true), "{what}: they did not come back");
    press(&mut a, Btn::B);
    assert_eq!(look(&a, "4-grid"), (true, true), "{what}: they did not come back");
}

#[test]
fn a_message_takes_the_place_of_the_title_of_the_screenshots() {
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
