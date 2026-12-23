//! Beside the trophy counter a series is named whole, or by a short name: never by a cut one.

use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    series_emblem, series_header_name, series_header_room, trophy_plate_face, trophy_plate_rect,
    Canvas, Emblem, TexId,
};

fn series() -> Vec<&'static str> {
    let names: Vec<&str> = include_str!("../../slot-store/data/series.txt")
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(name, _)| name.trim()))
        .filter(|name| !name.is_empty())
        .collect();
    assert!(names.len() >= 96, "{} names read", names.len());
    names
}

fn shown(name: &str, (unlocked, total): (u32, u32), w: f32) -> String {
    let plate = trophy_plate_face(unlocked, total, None);
    let at = trophy_plate_rect(Canvas { w, h: 480.0 }, (TexId::from_raw(1), plate.w, plate.h))[0];
    let emblem = match name == tr("Completed") {
        true => Some(Emblem::Finished),
        false => series_emblem(name),
    };
    series_header_name(name, emblem, series_header_room(w, Some(w - at)))
}

/// One test: the style and the language are the process'.
#[test]
fn no_series_name_is_cut_beside_the_counter() {
    // .cargo/config.toml pins SLOT_LANG=en for the host tests; this one reads both.
    std::env::remove_var("SLOT_LANG");
    let mut cut = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        let mut names = series();
        let finished = tr("Completed");
        names.push(&finished);
        for pixel in [true, false] {
            set_pixel(pixel);
            for count in [(0, 7), (12, 40), (12, 112), (200, 200), (200, 250)] {
                for w in [640.0, 720.0] {
                    for name in &names {
                        let said = shown(name, count, w);
                        if said.is_empty() || said.contains('\u{2026}') {
                            cut.push(format!("{lang:?} pixel={pixel} {count:?} on {w}: {name} -> {said}"));
                        } else if count == (200, 200) && said != name.to_uppercase() {
                            println!("{lang:?} pixel={pixel} {w}: {name} -> {said}");
                        }
                    }
                }
            }
        }
    }
    assert!(cut.is_empty(), "{}", cut.join("\n"));

    // The whole name stays wherever it fits.
    set_pixel(true);
    assert_eq!(shown("The Legend of Zelda", (200, 200), 640.0), "ZELDA");
    assert_eq!(shown("The Legend of Zelda", (200, 200), 720.0), "THE LEGEND OF ZELDA");
    assert_eq!(shown("Teenage Mutant Ninja Turtles", (12, 40), 640.0), "TMNT");
    assert_eq!(shown("The Lord of the Rings", (200, 200), 640.0), "THE LORD OF THE RINGS");
    set_pixel(false);
    assert_eq!(shown("Castlevania", (200, 200), 640.0), "CASTLEVANIA");
}
