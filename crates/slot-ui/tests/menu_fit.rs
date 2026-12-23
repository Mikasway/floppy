//! The menus' words and legends keep to their room: a page label is shown whole, a button at the
//! end of a legend keeps the footer's edge margin.

#[path = "support/legend_ink.rs"]
mod legend_ink;

use legend_ink::legend_ink;
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::{label_font, set_pixel};
use slot_ui::{
    core_button_legends, footer_ink, lettering, picking_legend_faces, quick_label_face, quick_legend_faces,
    QuickRow, UndoFace, HINT_EDGE, MENU_PAD, QUICK_EDGE, QUICK_LABEL_X,
};

/// Pixel mode and the language are global: `name` runs again in a process of its own. True in
/// the parent, once that run has passed.
fn ran_alone(name: &str) -> bool {
    const ALONE: &str = "SLOT_MENU_FIT_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return false;
    }
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--test-threads=1", "--nocapture"])
        .env(ALONE, "1")
        // SLOT_LANG has the last word over set_lang: both languages are measured.
        .env_remove("SLOT_LANG")
        .output()
        .expect("the test runs again on its own");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    println!("{said}");
    true
}

fn inked_cols(f: &UndoFace) -> Vec<u32> {
    let inked = |x: u32| (0..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 16);
    (0..f.w).filter(|&x| inked(x)).collect()
}

/// Every letter of every page label is drawn, and a label ends before the page's right margin:
/// « Marquer comme terminé (X maintenu) » lost its last word in the normal style.
#[test]
fn every_page_label_is_shown_whole_inside_the_margins() {
    if ran_alone("every_page_label_is_shown_whole_inside_the_margins") {
        return;
    }
    let room = 640.0 - QUICK_LABEL_X - QUICK_EDGE;
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            for row in QuickRow::ALL {
                let shown = tr(row.label()).to_uppercase();
                let face = quick_label_face(row, true);
                let ink_w = (face.w - 2 * MENU_PAD) as f32;
                let whole = match pixel {
                    // The bitmap letters' shadows touch: the line's own width says it is whole.
                    true => ink_w >= lettering::pen_px(lettering::size_for(30.0), &shown) as f32,
                    // The normal letters are tracked apart: one run of columns each.
                    false => {
                        let cols = inked_cols(&face);
                        let runs = 1 + cols.windows(2).filter(|p| p[1] - p[0] > 1).count();
                        runs >= shown.chars().filter(|c| !c.is_whitespace()).count()
                    }
                };
                if !whole || ink_w > room {
                    wrong.push(format!("{lang:?} pixel={pixel} {shown}: {ink_w} of {room}, whole={whole}"));
                }
            }
        }
    }
    set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The ink left clear between a legend's button and the screen edge it is parked on: the same
/// for START as for every other button.
#[test]
fn every_footer_button_keeps_the_same_edge_margin() {
    if ran_alone("every_footer_button_keeps_the_same_edge_margin") {
        return;
    }
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            let ink = footer_ink(false);
            let faces = quick_legend_faces(ink).into_iter().chain(picking_legend_faces(ink));
            for (i, face) in faces.enumerate() {
                let at = legend_ink(&face);
                let margin = match at.button_first {
                    true => at.start,
                    false => face.w - HINT_EDGE - at.end,
                };
                assert_eq!(margin, 2, "{lang:?} pixel={pixel}: legend {i} stands {margin} px off the edge");
            }
        }
    }
    set_pixel(false);
}

/// The labels of the shelf's controls are all lettered at the menus' 30 px: « Marquer comme
/// terminé (X maintenu) » was too long for the margins and came out at 23.
#[test]
fn the_shelf_controls_are_lettered_at_one_size() {
    if ran_alone("the_shelf_controls_are_lettered_at_one_size") {
        return;
    }
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            let font = label_font().unwrap();
            for row in QuickRow::SHELF_KEYS {
                let at_30 = lettering::fit(font, row.label(), 4096.0, 1, 30.0, 30.0);
                let line = at_30.lines.first().unwrap();
                let want = lettering::width(font, &at_30, line).ceil() as u32;
                let got = quick_label_face(row, true).w - 2 * MENU_PAD;
                println!("{lang:?} pixel={pixel} {line}: {got} px");
                if got.abs_diff(want) > 1 {
                    wrong.push(format!("{lang:?} pixel={pixel} {line}: {got} px wide, {want} at 30 px"));
                }
            }
        }
    }
    set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// B leaves Visibility with everything already done: it says « Fin » in French, and "Back" in
/// English. It said "Cancel", which undid nothing.
#[test]
fn leaving_visibility_cancels_nothing_in_either_language() {
    if ran_alone("leaving_visibility_cancels_nothing_in_either_language") {
        return;
    }
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            for light in [false, true] {
                let ink = footer_ink(light);
                let picking = picking_legend_faces(ink);
                let leave = &picking[0];
                let cancel = &core_button_legends(ink)[0];
                let said = match lang {
                    Lang::Fr => "End",
                    Lang::En => "Back",
                };
                let said = &slot_ui::prompt_legends(ink, said, "OK")[0];
                let same = |f: &UndoFace| (f.w, &f.rgba) == (leave.w, &leave.rgba);
                if same(cancel) || !same(said) {
                    wrong.push(format!("{lang:?} pixel={pixel} light={light}: {} px", leave.w));
                }
            }
        }
    }
    set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// « Avant chargement » is lettered whole on the album's title plate, at the size of the other
/// titles: it was once followed by its age, and shrank to the size of the legends.
#[test]
fn the_moment_before_a_load_is_titled_at_the_size_of_the_other_polaroids() {
    if ran_alone("the_moment_before_a_load_is_titled_at_the_size_of_the_other_polaroids") {
        return;
    }
    let dir = std::path::Path::new("/nonexistent");
    let entry = |name: &str| slot_store::StateEntry {
        stamp: "2026-12-22_22-48-50".to_string(),
        state: dir.join(format!("{name}.state")),
        thumb: dir.join(format!("{name}.png")),
    };
    let now = "2026-12-22_22-50-58";
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [false, true] {
            set_pixel(pixel);
            let font = label_font().expect("label font");
            let fit = |title: &str| lettering::fit(font, title, slot_ui::TITLE_W as f32, 1, 20.0, 12.0);
            let other = slot_ui::Polaroids::new(vec![entry("2026-12-22_22-48-50")]).title(now, true);
            let title = slot_ui::Polaroids::new(vec![entry("before-load_2026-12-22_22-48-50")]).title(now, true);
            let (layout, usual) = (fit(&title), fit(&other));
            let whole = layout.lines.len() == 1
                && layout.lines[0].to_uppercase() == tr(&title).to_uppercase();
            let w = layout.lines.first().map_or(0.0, |l| lettering::width(font, &layout, l));
            let same_size = layout.px == usual.px && layout.lettering == usual.lettering;
            if !whole || !same_size || w > slot_ui::TITLE_W as f32 {
                wrong.push(format!(
                    "{lang:?} pixel={pixel} {title:?}: {w} px, drawn {:?}, same size as {other:?}: {same_size}",
                    layout.lines
                ));
            }
        }
    }
    set_lang(Lang::Fr);
    assert_eq!(tr("Before Load"), "Avant chargement");
    set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
