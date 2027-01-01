//! The question asked on the TV, as the app draws it: over a game, in both languages and at both
//! widths. On its own: the language is the process's. `SCRATCH_PNG_DIR` keeps the pictures, and
//! the 1080p one the TV gets.

mod common;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use raster::Raster;
use slot::app::App;
use slot::tv_question::tv_question_faces;
use slot_gfx::tv::tv_window;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::MOUTH_H;

fn png(dir: &Path, name: &str, (w, h): (u32, u32), px: &[u8]) {
    std::fs::create_dir_all(dir).unwrap();
    let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

/// What the display engine makes of `px`: larger by a whole number, on black.
fn on_tv(panel: (u32, u32), px: &[u8]) -> Vec<u8> {
    let at = tv_window(panel);
    let mut out = [0, 0, 0, 255].repeat(1920 * 1080);
    for y in 0..at.h {
        for x in 0..at.w {
            let from = ((y * panel.1 / at.h) * panel.0 + x * panel.0 / at.w) as usize * 4;
            let to = ((y + at.y as u32) * 1920 + x + at.x as u32) as usize * 4;
            out[to..to + 4].copy_from_slice(&px[from..from + 4]);
        }
    }
    out
}

fn check(lang: Lang, width: u32) {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let french = lang == Lang::Fr;
    let state = SlotState {
        language: if french { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_panel((width, OUT_H));
    a.set_tv(true);
    set_lang(lang);
    let mut r = Raster::new();
    let bars = [slot_ui::slot_back(), slot_ui::slot_front()];
    let [back, front] = bars.map(|p| r.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
    a.set_slot_faces(back, front);

    let faces = tv_question_faces(20).into_iter().map(|f| (r.tex(f.w, f.h, f.rgba), f.w, f.h));
    let faces: Vec<_> = faces.collect();
    let mut out = Vec::new();
    a.draw_tv_question(&faces, &mut out);
    let shown = |want| {
        out.iter().find_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if tex == want => Some((x, y, w, h)),
            _ => None,
        })
    };
    let [title, left, ..] = faces[..] else { panic!("no lines") };
    for (tex, ..) in [title, left] {
        let (x, y, w, h) = shown(tex).expect("a line is not drawn");
        assert!(x >= 0.0 && x + w <= width as f32, "a line off the screen");
        assert!(y >= 0.0 && y + h <= OUT_H as f32 - MOUTH_H, "a line over the bar");
        assert!((x + w / 2.0 - width as f32 / 2.0).abs() <= 1.0, "a line off the middle");
    }
    let legends = faces[2..].iter().filter(|f| shown(f.0).is_some()).count();
    assert_eq!(legends, 2, "both answers are said");

    let Some(dir) = std::env::var_os("SCRATCH_PNG_DIR") else { return };
    r.draw(&out);
    let whole = r.rgba8();
    let row = width as usize * 4;
    let px: Vec<u8> =
        whole.chunks(OUT_W as usize * 4).flat_map(|line| line[..row].to_vec()).collect();
    let name = format!("question-{}-{width}", if french { "fr" } else { "en" });
    png(Path::new(&dir), &name, (width, OUT_H), &px);
    png(Path::new(&dir), &format!("{name}-tv"), (1920, 1080), &on_tv((width, OUT_H), &px));
}

#[test]
fn the_question_is_whole_on_every_screen() {
    // SLOT_LANG would pin the language.
    std::env::remove_var("SLOT_LANG");
    for lang in [Lang::En, Lang::Fr] {
        for width in [640, 720] {
            check(lang, width);
        }
    }
    set_lang(Lang::Fr);
    assert_eq!(tr("Stay on the TV?"), "Rester sur la télé ?");
    assert_eq!(tr("Back to the console in 7 s"), "Retour à la console dans 7 s");
}
