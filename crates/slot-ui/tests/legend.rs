use slot_ui::{
    core_button_legends, footer_ink, link_button_legends, quick_legend_faces, UndoFace, HINT_EDGE,
    MOUTH_H,
};

#[test]
fn footer_legends_keep_the_hint_on_the_inner_side() {
    let menu = quick_legend_faces(footer_ink(false));
    let light = quick_legend_faces(footer_ink(true));
    assert_eq!(hint_ink(&menu[0], true), footer_ink(false));
    assert_eq!(hint_ink(&light[0], true), footer_ink(true));
    assert_eq!(hint_ink(&light[2], false), footer_ink(true));
    assert!(menu.iter().all(|f| f.h == MOUTH_H as u32));
    for face in menu.iter().chain(&light) {
        assert!(!painted(face, 0..face.w, 0..9));
        assert!(!painted(face, 0..face.w, 49..face.h));
    }
    for (legend, (edge, highlight)) in [
        (0, ([153, 113, 36, 255], [255, 215, 107, 255])),
        (2, ([123, 38, 46, 255], [226, 98, 99, 255])),
    ] {
        for theme in [&menu, &light] {
            let face = &theme[legend];
            let top = &face.rgba[(10 * face.w * 4) as usize..(14 * face.w * 4) as usize];
            assert!(top.chunks_exact(4).any(|pixel| pixel == edge));
            assert!(top.chunks_exact(4).any(|pixel| pixel == highlight));
            assert!(!top.chunks_exact(4).any(|pixel| matches!(pixel, [35, 34, 34, 255] | [201, 204, 204, 255])));
        }
    }
    assert!(menu[3].w > menu[0].w, "Resume is a longer hint than Back");
    assert!(
        hint_is_beside(&menu[0], true),
        "Back sits to the right of B"
    );
    assert!(
        hint_is_beside(&menu[2], false),
        "Open sits to the left of A"
    );
    assert!(
        hint_is_beside(&menu[4], false),
        "Restart sits to the left of X"
    );
    let link = link_button_legends([0xff, 0xff, 0xff]);
    assert_eq!(link.len(), 7);
    assert!(link.iter().all(|f| f.h == MOUTH_H as u32));
    assert!(
        hint_is_beside(&link[1], true),
        "Mode sits to the right of Select"
    );
    assert!(
        hint_is_beside(&link[2], false),
        "Swap sits to the left of the d-pad"
    );
    let core = core_button_legends(footer_ink(false));
    assert!(core.iter().all(|f| f.h == MOUTH_H as u32));
    assert!(
        hint_is_beside(&core[0], true),
        "Cancel sits to the right of B"
    );
    assert!(
        hint_is_beside(&core[1], true),
        "Swap sits to the right of the d-pad"
    );
    assert!(
        hint_is_beside(&core[2], false),
        "Choose sits to the left of A"
    );
}

/// Called in pixel mode, from the test that runs alone.
fn pixel_legends_sit_on_the_capital_baseline() {
    let pixel = quick_legend_faces(footer_ink(false));
    let accent = slot_ui::prompt_legends(footer_ink(false), "Régler", "Effacer");
    for (face, label, on_right) in [
        (&pixel[0], "Back", true),
        (&pixel[1], "Change", false),
        (&pixel[2], "Open", false),
        (&accent[0], "Régler", true),
    ] {
        let caps = if label == "Régler" { "Regler" } else { label };
        let word = slot_ui::hud_word(&slot_ui::i18n::tr(caps).to_uppercase(), footer_ink(false));
        let x = if on_right {
            face.w - HINT_EDGE - word.w
        } else {
            0
        };
        let word_rows = visible_rows(&word, 0..word.w);
        let text_rows = visible_rows(face, x..x + word.w);
        let button_rows = visible_rows(face, if on_right { 0..x } else { word.w..face.w });
        // The accent goes above the capitals without moving their baseline.
        assert_eq!(text_rows.1, 38, "baseline for {label}");
        assert_eq!(text_rows.0, if label == "Régler" { 11 } else { 19 }, "{label}");
        // The drawable band lies below the 6 px trim. Its first and last rows sum to 57.
        assert_eq!(button_rows.0 + button_rows.1, 57, "button for {label}");
        // The accented word must retain every pixel of the unaccented capitals.
        let cap_rows = 20;
        assert!(word_rows.1 + 1 - word_rows.0 >= cap_rows);
        for row in 0..cap_rows {
            let actual = (((text_rows.1 - row) * face.w + x) * 4) as usize;
            let expected = ((word_rows.1 - row) * word.w * 4) as usize;
            let len = (word.w * 4) as usize;
            assert_eq!(
                face.rgba[actual..actual + len],
                word.rgba[expected..expected + len]
            );
        }
    }
}

fn visible_rows(face: &UndoFace, xs: std::ops::Range<u32>) -> (u32, u32) {
    let mut rows = (0..face.h).filter(|&y| painted(face, xs.clone(), y..y + 1));
    let first = rows.next().expect("ink in the legend");
    (first, rows.next_back().unwrap_or(first))
}

fn hint_is_beside(face: &slot_ui::UndoFace, on_right: bool) -> bool {
    let (button, word) = match on_right {
        true => (0..40, face.w - HINT_EDGE - 24..face.w - HINT_EDGE),
        false => (face.w - HINT_EDGE - 40..face.w - HINT_EDGE, 0..24),
    };
    painted(face, button, 9..18)
        && !painted(face, word.clone(), 9..18)
        && painted(face, word, 22..36)
}

fn hint_ink(face: &UndoFace, on_right: bool) -> [u8; 3] {
    let xs = match on_right {
        true => face.w - HINT_EDGE - 24..face.w - HINT_EDGE,
        false => 0..24,
    };
    let mut best = (0u8, [0u8; 3]);
    for y in 22..36 {
        for x in xs.clone() {
            let i = ((y * face.w + x) * 4) as usize;
            if face.rgba[i + 3] > best.0 {
                best = (face.rgba[i + 3], face.rgba[i..i + 3].try_into().unwrap());
            }
        }
    }
    assert!(best.0 > 16, "the hint has no ink");
    best.1
}

fn painted(face: &slot_ui::UndoFace, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) -> bool {
    ys.flat_map(|y| xs.clone().map(move |x| (x, y)))
        .any(|(x, y)| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 16)
}

/// Pixel mode and the language are global: this test runs again in a process of its own, where
/// it turns them on, so the other tests of this file never see them.
#[test]
fn pixel_footer_legends_sit_on_the_baseline_and_beside_the_slot_mouth() {
    const ALONE: &str = "SLOT_PIXEL_LEGENDS_ALONE";
    let name = "pixel_footer_legends_sit_on_the_baseline_and_beside_the_slot_mouth";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--test-threads=1", "--nocapture"])
            .env(ALONE, "1")
            // SLOT_LANG pins English over set_lang: French is measured too.
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    slot_ui::text::set_pixel(true);
    pixel_legends_sit_on_the_capital_baseline();
    let w = slot_ui::SLOT_W as usize;
    let front = slot_ui::slot_front_pixel();
    let mouth = (0..w).find(|&x| front[(10 * w + x) * 4 + 3] == 0).unwrap();
    // A 640 screen shows the 720 bar centred; the legends start 2 px from the edge.
    let room = (mouth - 40 - 2) as u32;
    let mut measured = 0;
    for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
        slot_ui::i18n::set_lang(lang);
        let ink = footer_ink(false);
        // Every side legend; Reset All (the last) only shows in a spread row, below.
        let faces: Vec<UndoFace> = quick_legend_faces(ink)
            .into_iter()
            .take(7)
            .chain(slot_ui::update_legends(ink))
            .chain(slot_ui::repair_legends(ink))
            .chain(slot_ui::delete_legends(ink))
            .collect();
        for face in &faces {
            let cols: Vec<u32> = (0..face.w).filter(|&x| painted(face, x..x + 1, 0..face.h)).collect();
            let ink_w = cols.last().unwrap() + 1 - cols[0];
            assert!(ink_w <= room, "{ink_w} px of ink beside a {room} px gap");
            measured += 1;
        }
    }
    let mut widest = 0;
    for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
        slot_ui::i18n::set_lang(lang);
        let ink = footer_ink(false);
        let [back, change, open, _, _, set, clear, reset] = quick_legend_faces(ink);
        let [done, turn, page, edit, select, finish] = slot_ui::clock_legend_faces(ink);
        // The Visibility row (Cancel, Unselect, Hide games, Show games, Hide shelf) is squeezed in
        // both styles already, pixel or not: not measured here.
        let [cancel, _, unselect, visibility, ..] = slot_ui::picking_legend_faces(ink);
        let spreads: [Vec<&UndoFace>; 8] = [
            vec![&back, &reset, &clear, &set],
            vec![&cancel, &unselect, &visibility],
            vec![&finish, &page, &select],
            vec![&back, &turn, &done],
            vec![&back, &edit],
            vec![&back, &open],
            vec![&back, &change],
            Vec::new(),
        ];
        let core = core_button_legends(ink);
        for set in spreads.iter().chain([&core.iter().collect::<Vec<_>>()]) {
            let seen: u32 = set.iter().map(|f| f.w.saturating_sub(HINT_EDGE)).sum();
            widest = widest.max(seen);
            // The app squeezes a row wider than the screen: pixel letters would blur.
            assert!(seen <= 640, "a spread row of {seen} px is squeezed into 640");
        }
    }
    slot_ui::text::set_pixel(false);
    assert!(measured >= 28, "only {measured} legends measured");
    println!("widest spread row: {widest} of 640");
}

/// Ink columns of a face: first and one past the last painted column.
fn ink_span(face: &UndoFace) -> (f32, f32) {
    let cols: Vec<u32> = (0..face.w).filter(|&x| painted(face, x..x + 1, 0..face.h)).collect();
    (cols[0] as f32, (cols[cols.len() - 1] + 1) as f32)
}

/// The app's spread row (App::draw_spread_legends_each): the narrowest ink gap between two
/// neighbours on a screen `room` wide, and the row's scale.
fn spread_gap(row: &[&UndoFace], room: f32) -> (f32, f32) {
    let seen = |f: &UndoFace| f.w.saturating_sub(HINT_EDGE) as f32;
    let total: f32 = row.iter().map(|f| seen(f)).sum();
    let scale = (room / total).min(1.0);
    let gap = ((room - total * scale) / (row.len() - 1) as f32).max(0.0);
    let mut x = 0.0f32;
    let mut inks = Vec::new();
    for f in row {
        let (a, b) = ink_span(f);
        inks.push((x.round() + a * scale, x.round() + b * scale));
        x += seen(f) * scale + gap;
    }
    let narrowest = inks.windows(2).map(|p| p[1].0 - p[0].1).fold(f32::MAX, f32::min);
    (narrowest, scale)
}

/// Two neighbouring footer legends keep at least four letter gaps of ink between them.
const MIN_GAP: f32 = 8.0;

/// Pixel mode and the language are global: this test runs again in a process of its own.
#[test]
fn neighbouring_footer_legends_stay_well_apart() {
    const ALONE: &str = "SLOT_LEGEND_GAPS_ALONE";
    let name = "neighbouring_footer_legends_stay_well_apart";
    if std::env::var_os(ALONE).is_none() {
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--test-threads=1", "--nocapture"])
            .env(ALONE, "1")
            .env_remove("SLOT_LANG")
            .output()
            .expect("the test runs again on its own");
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    let mut others = f32::MAX;
    let mut controls = Vec::new();
    for pixel in [false, true] {
        slot_ui::text::set_pixel(pixel);
        for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
            slot_ui::i18n::set_lang(lang);
            let ink = footer_ink(false);
            let [back, change, open, _, _, set, clear, reset] = quick_legend_faces(ink);
            let [done, turn, page, edit, select, finish] = slot_ui::clock_legend_faces(ink);
            let [cancel, _, unselect, visibility, ..] = slot_ui::picking_legend_faces(ink);
            let core = core_button_legends(ink);
            let rows: Vec<Vec<&UndoFace>> = vec![
                vec![&back, &clear, &set],
                vec![&finish, &page, &select],
                vec![&back, &turn, &done],
                vec![&back, &edit],
                vec![&back, &open],
                vec![&back, &change],
                vec![&cancel, &unselect, &visibility],
                core.iter().collect(),
            ];
            for room in [640.0, 720.0] {
                for row in &rows {
                    let (gap, scale) = spread_gap(row, room);
                    others = others.min(gap);
                    assert!(gap >= MIN_GAP && scale == 1.0, "a row {gap} px apart, scale {scale}");
                }
                // Controls with a key changed: Back, Reset All, Clear, Set.
                let (gap, scale) = spread_gap(&[&back, &reset, &clear, &set], room);
                controls.push((pixel, room, gap, scale));
            }
        }
    }
    slot_ui::text::set_pixel(false);
    println!("narrowest gap of the other rows: {others} px");
    for (pixel, room, gap, scale) in controls {
        println!("controls pixel={pixel} {room}: gap {gap} px, scale {scale}");
        assert_eq!(scale, 1.0, "the Controls row is squeezed on {room}");
        assert!(gap >= MIN_GAP, "Controls legends {gap} px apart on {room}");
    }
}
