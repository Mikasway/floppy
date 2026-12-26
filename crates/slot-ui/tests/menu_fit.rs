//! The menus' words and legends keep to their room: a page label is shown whole, a button at the
//! end of a legend keeps the footer's edge margin.

#[path = "support/legend_ink.rs"]
mod legend_ink;
#[path = "support/menu_pages.rs"]
mod menu_pages;

use legend_ink::legend_ink;
use menu_pages::{faults, hidden, ink_rows, pages, pieces, Book, Faces, Kind, Piece, ROUNDS};
use slot_store::Zone;
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::{label_font, set_pixel};
use slot_ui::{
    clock_legend_faces, core_button_legends, draw_menu_ground, footer_ink, lettering,
    link_button_legends, picking_legend_faces, prompt_legends, quick_label_face,
    quick_legend_faces, quick_list_label_face, quick_name_pointer_face, quick_pointer_face,
    quick_value_face, Canvas,
    ClockFaces, ClockPicker, ClockScreen, Draw, MenuGround, QuickRow, TexId, UndoFace, HINT_EDGE,
    MENU_PAD, QUICK_EDGE, QUICK_LABEL_X,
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

/// « Début de session » keeps its accent in the normal letters, and leaves it in the pixel ones,
/// where the date under it takes its rows. English has none to lose.
#[test]
fn only_the_pixel_letters_leave_the_accent_of_a_dated_title() {
    if ran_alone("only_the_pixel_letters_leave_the_accent_of_a_dated_title") {
        return;
    }
    let drawn = |title: &str| slot_ui::album_title_face(title, Some("2026-12-22 22:48")).rgba;
    for pixel in [false, true] {
        set_pixel(pixel);
        set_lang(Lang::Fr);
        assert_eq!(drawn("Session Start") == drawn("DEBUT DE SESSION"), pixel, "pixel={pixel}");
        assert!(drawn("Session Start") == drawn("DÉBUT DE SESSION"), "pixel={pixel}");
        assert!(drawn("Before Load") == drawn("AVANT CHARGEMENT"), "pixel={pixel}");
        // Alone on the plate, it has the room.
        let alone = |title: &str| slot_ui::album_title_face(title, None).rgba;
        assert!(alone("Session Start") != alone("DEBUT DE SESSION"), "pixel={pixel}");
        set_lang(Lang::En);
        assert!(drawn("Session Start") == drawn("SESSION START"), "pixel={pixel}");
    }
    set_pixel(false);
}

/// « Avant chargement » and « Début de session » are lettered whole on the album's title plate,
/// at the size of the other titles: the first was once followed by its age, and shrank to the
/// size of the legends. Their date stands under them, on the plate and off their letters.
#[test]
fn the_moments_slot_keeps_are_titled_at_the_size_of_the_other_polaroids() {
    if ran_alone("the_moments_slot_keeps_are_titled_at_the_size_of_the_other_polaroids") {
        return;
    }
    let dir = std::path::Path::new("/nonexistent");
    let entry = |name: &str| slot_store::StateEntry {
        stamp: "2026-12-22_22-48-50".to_string(),
        state: dir.join(format!("{name}.state")),
        thumb: dir.join(format!("{name}.png")),
        protected: false,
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
            for kind in ["before-load", "session-start"] {
                let kept = slot_ui::Polaroids::new(vec![entry(&format!("{kind}_2026-12-22_22-48-50"))]);
                let title = kept.title(now, true);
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
                // The rows the two lines ink: as many as each alone, so neither is cut nor over
                // the other.
                let rows = |title: &str, date: Option<&str>| -> Vec<bool> {
                    let face = slot_ui::album_title_face(title, date);
                    assert_eq!((face.w, face.h), (slot_ui::TITLE_W, slot_ui::ALBUM_TITLE_H));
                    let row = (face.w * 4) as usize;
                    face.rgba.chunks(row).map(|r| r.chunks(4).any(|px| px[3] > 40)).collect()
                };
                let inked = |r: &[bool]| r.iter().filter(|on| **on).count();
                for clock_24h in [true, false] {
                    let date = kept.date(clock_24h).expect("a date");
                    // Under the pixel letters' accent there is no room for a date.
                    let bare = pixel && lang == Lang::Fr && kind == "session-start";
                    let shown = if bare { "DEBUT DE SESSION" } else { title.as_str() };
                    let (name, day) = (rows(shown, None), rows("", Some(&date)));
                    let both = rows(&title, Some(&date));
                    let first = both.iter().position(|on| *on).unwrap_or(0);
                    let last = both.iter().rposition(|on| *on).unwrap_or(0);
                    if inked(&both) != inked(&name) + inked(&day) || first == 0 {
                        wrong.push(format!(
                            "{lang:?} pixel={pixel} {title:?} over {date:?}: rows {first} to {last}, {} of {} + {}",
                            inked(&both), inked(&name), inked(&day)
                        ));
                    }
                }
            }
        }
    }
    set_lang(Lang::Fr);
    assert_eq!(tr("Before Load"), "Avant chargement");
    assert_eq!(tr("Session Start"), "Début de session");
    set_pixel(false);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How tall the letters of a menu's row stand, their shadow included.
fn cap(pixel: bool) -> f32 {
    if !pixel {
        return 0.0;
    }
    let (top, bottom) = ink_rows(&quick_list_label_face("HHH", true));
    (bottom - top) as f32
}

/// Runs `check` for the four pairs of a language and a style, at both widths.
fn in_every_look(check: impl Fn(Lang, bool, Canvas) -> Vec<String>) {
    let mut wrong = Vec::new();
    for lang in [Lang::Fr, Lang::En] {
        set_lang(lang);
        for pixel in [true, false] {
            set_pixel(pixel);
            for w in [640.0, 720.0] {
                let found = check(lang, pixel, Canvas { w, h: 480.0 });
                wrong.extend(found.into_iter().map(|e| format!("{lang:?} pixel={pixel} {w}: {e}")));
            }
        }
    }
    set_pixel(false);
    wrong.dedup();
    let n = wrong.len();
    wrong.truncate(60);
    assert!(wrong.is_empty(), "{n} faults\n{}", wrong.join("\n"));
}

/// The Sync page stands in the middle, by the rows it shows, unless it starts at the edge.
fn off_centre(drawn: &[Piece], w: f32) -> Option<String> {
    let rows = || drawn.iter().filter(|p| matches!(p.kind, Kind::Label | Kind::Value));
    let left = rows().map(|p| p.from).fold(f32::MAX, f32::min);
    let right = rows().map(|p| p.to).fold(0.0, f32::max);
    let off = (left + right - w) / 2.0;
    (left > QUICK_LABEL_X + 1.0 && off.abs() > 1.0).then(|| format!("{off} px off the middle"))
}

/// Every page of the menu, with each of its rows chosen: one left edge for the names, one right
/// edge for the values, no name under a value, six rows at most, and in the pixel style a chosen
/// row in the finished check's gold behind a pointer as tall as its letters.
#[test]
fn every_menu_page_keeps_its_columns_and_its_chosen_row() {
    if ran_alone("every_menu_page_keeps_its_columns_and_its_chosen_row") {
        return;
    }
    in_every_look(|_, pixel, canvas| {
        let book = Book::new();
        let mut wrong = Vec::new();
        for page in pages() {
            for gone in hidden(page) {
                for round in 0..ROUNDS {
                    for row in page.iter().filter(|r| !gone.contains(r)) {
                        let drawn = book.draw(canvas, *row, &gone, round);
                        let mut found = faults(&drawn, canvas.w, pixel, cap(pixel));
                        if page == QuickRow::SYNC {
                            found.extend(off_centre(&drawn, canvas.w));
                        }
                        let at = format!("{row:?} without {gone:?} round {round}");
                        wrong.extend(found.into_iter().map(|e| format!("{at}: {e}")));
                    }
                }
            }
        }
        wrong
    });
}

/// The networks' and the collections' names are drawn smaller: so is their pointer.
#[test]
fn a_pointer_stands_on_the_rows_of_the_letters_beside_it() {
    if ran_alone("a_pointer_stands_on_the_rows_of_the_letters_beside_it") {
        return;
    }
    set_pixel(true);
    for (pointer, letters) in [
        (quick_pointer_face(), quick_list_label_face("H", true)),
        (quick_name_pointer_face(), quick_value_face("H", true)),
    ] {
        let bleed = (pointer.h - letters.h) / 2;
        let (top, bottom) = ink_rows(&letters);
        assert_eq!(ink_rows(&pointer), (top + bleed, bottom + bleed));
        // Every square of it is two pixels wide and tall.
        for y in (0..pointer.h).step_by(2) {
            for x in (0..pointer.w).step_by(2) {
                let at = |dx, dy| {
                    let i = (((y + dy) * pointer.w + x + dx) * 4) as usize;
                    &pointer.rgba[i..i + 4]
                };
                assert!([(1, 0), (0, 1), (1, 1)].iter().all(|(dx, dy)| at(*dx, *dy) == at(0, 0)));
            }
        }
    }
    set_pixel(false);
}

/// The clock and its cities keep to the same columns.
#[test]
fn the_clock_keeps_its_columns_and_its_chosen_row() {
    if ran_alone("the_clock_keeps_its_columns_and_its_chosen_row") {
        return;
    }
    in_every_look(|_, pixel, canvas| {
        let mut wrong = Vec::new();
        let mut look = |what: String, picker: &ClockPicker| {
            let mut faces = Faces::default();
            let mut put = |kind: Kind, [dim, lit]: [UndoFace; 2]| {
                [faces.up(kind, &what, dim), faces.up(kind, &what, lit)]
            };
            let set = picker.faces();
            let rows = set
                .rows
                .into_iter()
                .map(|[label, value]| [put(Kind::Label, label), put(Kind::Value, value)])
                .collect();
            let pointer = faces.up(Kind::Pointer, "pointer", quick_pointer_face());
            let mut out = Vec::new();
            ClockScreen {
                picker,
                faces: Some(&ClockFaces { rows, caret: set.caret }),
                title: None,
                pointer: Some(pointer),
                ground: None,
                canvas,
            }
            .draw(&mut out);
            let found = faults(&pieces(&faces, &out), canvas.w, pixel, cap(pixel));
            wrong.extend(found.into_iter().map(|e| format!("{what}: {e}")));
        };
        for auto in [false, true] {
            let mut picker = ClockPicker::new(1_786_567_980, Zone::ALL[0], false)
                .with_network_time(Some(auto));
            for line in 0..5 {
                look(format!("line {line}, auto {auto}"), &picker);
                picker.down();
            }
        }
        for zone in Zone::ALL {
            let mut picker = ClockPicker::new(1_786_567_980, zone, true).with_network_time(Some(false));
            for _ in 0..3 {
                picker.down();
            }
            picker.a();
            assert!(picker.highlighted().is_some(), "the cities are not open");
            look(format!("{zone:?}"), &picker);
        }
        wrong
    });
}

/// How far apart two colours stand, by the usual measure: 3 is what large text wants.
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let light = |c: [f32; 3]| {
        let [r, g, b] = c.map(|v| match v <= 0.03928 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// The grey of the rows not chosen stays readable on the brightest wallpaper: it fell to 2.6 on
/// the lamp and the television of the one that comes with the console.
#[test]
fn a_grey_row_is_readable_on_the_brightest_ground() {
    if ran_alone("a_grey_row_is_readable_on_the_brightest_ground") {
        return;
    }
    set_pixel(true);
    let ground = MenuGround { tex: TexId::from_raw(7), w: 640, tint: 0.0 };
    let mut out = Vec::new();
    draw_menu_ground(Canvas { w: 640.0, h: 480.0 }, Some(ground), &mut out);
    let mut white = [1.0f32; 3];
    for d in &out {
        if let Draw::Rect { colour: [r, g, b, a], .. } = *d {
            for (under, over) in white.iter_mut().zip([r, g, b]) {
                *under = *under * (1.0 - a) + over * a;
            }
        }
    }
    for (what, face) in [
        ("a name", quick_list_label_face("H", false)),
        ("a value", quick_value_face("H", false)),
        ("a value to set", slot_ui::quick_placeholder_face("H", false)),
    ] {
        // Every pixel of the letter, its black shadow left out: it shades down to a fainter grey.
        let ink: Vec<f32> = face
            .rgba
            .chunks(4)
            .filter(|p| p[3] == 255 && p[..3] != [0, 0, 0])
            .map(|p| contrast([p[0], p[1], p[2]].map(|c| f32::from(c) / 255.0), white))
            .collect();
        let most = ink.iter().copied().fold(0.0, f32::max);
        let least = ink.iter().copied().fold(f32::MAX, f32::min);
        let mean = ink.iter().sum::<f32>() / ink.len() as f32;
        println!("{what}: {most:.2} at the top, {mean:.2} over the letter, {least:.2} at the foot");
        assert!(mean >= 3.0, "{what} stands at {mean:.2} on a white ground");
    }
    set_pixel(false);
}

/// On the right of the footer the word comes before its button, the link's Mode included; and
/// one gesture has one word, a date set or a city chosen.
#[test]
fn a_legend_on_the_right_names_its_button_from_the_left() {
    if ran_alone("a_legend_on_the_right_names_its_button_from_the_left") {
        return;
    }
    in_every_look(|lang, _, _| {
        let mut wrong = Vec::new();
        let ink = footer_ink(false);
        for (i, face) in link_button_legends(ink).iter().enumerate() {
            // Cancel and Back stand on the left.
            if legend_ink(face).button_first != [0, 5].contains(&i) {
                wrong.push(format!("the link's legend {i} has its button on the wrong side"));
            }
        }
        let [_, ok] = prompt_legends(ink, "", "OK");
        if !clock_legend_faces(ink).iter().any(|f| f.rgba == ok.rgba) {
            wrong.push(format!("{lang:?}: no OK on the clock"));
        }
        let [_, done] = prompt_legends(ink, "", "Done");
        if done.rgba != ok.rgba && clock_legend_faces(ink).iter().any(|f| f.rgba == done.rgba) {
            wrong.push("the clock says Done on A beside OK".into());
        }
        wrong
    });
}
