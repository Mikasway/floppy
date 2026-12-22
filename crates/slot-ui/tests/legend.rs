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
        let [cancel, _, unselect, visibility, end, _, untick, hide, show, shelf] =
            slot_ui::picking_legend_faces(ink);
        let spreads: [Vec<&UndoFace>; 11] = [
            vec![&end, &untick, &hide, &show],
            vec![&end, &untick, &hide, &shelf],
            vec![&end, &untick, &show, &shelf],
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

/// The even spread the app used before words were kept apart: each legend's left edge.
fn even_xs(row: &[&UndoFace], room: f32) -> Vec<f32> {
    let seen = |f: &UndoFace| f.w.saturating_sub(HINT_EDGE) as f32;
    let total: f32 = row.iter().map(|f| seen(f)).sum();
    let gap = ((room - total) / (row.len() - 1) as f32).max(0.0);
    let mut x = 0.0f32;
    row.iter()
        .map(|f| {
            let at = x.round();
            x += seen(f) + gap;
            at
        })
        .collect()
}

/// The app's spread row (App::draw_spread_legends_each): its left edges, its scale, and the ink
/// gaps between neighbours, each marked true when two words meet with no button between.
fn spread(row: &[&UndoFace], room: f32) -> (Vec<f32>, f32, Vec<(f32, bool)>) {
    let inks: Vec<_> = row.iter().map(|f| slot_ui::legend_ink(f)).collect();
    let widths: Vec<u32> = row.iter().map(|f| f.w).collect();
    let (xs, scale) = slot_ui::spread_xs(&widths, &inks, room);
    let gaps = ink_gaps(row, &xs);
    (xs, scale, gaps)
}

/// The ink gaps of a row laid at `xs`, each marked true when two words meet with no button
/// between.
fn ink_gaps(row: &[&UndoFace], xs: &[f32]) -> Vec<(f32, bool)> {
    let inks: Vec<_> = row.iter().map(|f| slot_ui::legend_ink(f).unwrap()).collect();
    (0..row.len() - 1)
        .map(|i| {
            let gap = (xs[i + 1] + inks[i + 1].start as f32) - (xs[i] + inks[i].end as f32);
            (gap, inks[i].button_first && !inks[i + 1].button_first)
        })
        .collect()
}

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
        println!("{said}");
        return;
    }
    let (min_gap, min_words) = (slot_ui::MIN_LEGEND_GAP as f32, slot_ui::MIN_WORD_GAP as f32);
    let (mut parted, mut words) = (f32::MAX, f32::MAX);
    let mut controls = Vec::new();
    for pixel in [false, true] {
        slot_ui::text::set_pixel(pixel);
        for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
            slot_ui::i18n::set_lang(lang);
            let ink = footer_ink(false);
            let [back, change, open, _, _, set, clear, reset] = quick_legend_faces(ink);
            let [done, turn, page, edit, select, finish] = slot_ui::clock_legend_faces(ink);
            let [cancel, picked, unselect, visibility, end, tick, untick, hide, show, shelf] =
                slot_ui::picking_legend_faces(ink);
            let core = core_button_legends(ink);
            let rows: Vec<Vec<&UndoFace>> = vec![
                // Controls with a key changed: the widest row, the only one that may leave the
                // even spread to keep two words apart.
                vec![&back, &reset, &clear, &set],
                vec![&back, &clear, &set],
                vec![&finish, &page, &select],
                vec![&back, &turn, &done],
                vec![&back, &edit],
                vec![&back, &open],
                vec![&back, &change],
                vec![&cancel, &unselect, &visibility],
                vec![&cancel, &picked, &visibility],
                vec![&cancel, &picked],
                vec![&end, &untick, &hide, &shelf],
                vec![&end, &untick, &show, &shelf],
                vec![&end, &tick, &hide, &shelf],
                vec![&end, &tick, &show, &shelf],
                // No shelf to hide: Hide and Show stand together over a mixed choice.
                vec![&end, &untick, &hide, &show],
                vec![&end, &tick, &hide, &show],
                vec![&end, &untick, &hide],
                core.iter().collect(),
            ];
            for room in [640.0, 720.0] {
                for (i, row) in rows.iter().enumerate() {
                    let (xs, scale, gaps) = spread(row, room);
                    assert_eq!(scale, 1.0, "a spread row is squeezed on {room}");
                    for &(gap, word) in &gaps {
                        match word {
                            true => words = words.min(gap),
                            false => parted = parted.min(gap),
                        }
                        assert!(gap >= min_gap, "two legends {gap} px apart on {room}");
                        assert!(!word || gap >= min_words, "two words {gap} px apart on {room}");
                    }
                    // Each button sits nearer its own word than the legend on its other side.
                    let mut leads = Vec::new();
                    for (k, f) in row.iter().enumerate() {
                        let ink = slot_ui::legend_ink(f).unwrap();
                        let other = match ink.button_first {
                            true => k.checked_sub(1).map(|j| gaps[j].0),
                            false => gaps.get(k).map(|g| g.0),
                        };
                        if let Some(other) = other {
                            assert!(
                                (ink.inner as f32) < other,
                                "row {i} on {room}: a button {} px from its word, {other} px from the next",
                                ink.inner
                            );
                            leads.push((ink.inner, other));
                        }
                    }
                    // Words far enough apart already: the even spread, to the pixel.
                    let even = even_xs(row, room);
                    let moved = xs != even;
                    if ink_gaps(row, &even).iter().all(|&(g, w)| !w || g >= min_words) {
                        assert!(!moved, "row {i}, whose words fit, moved on {room}");
                    }
                    assert!(i == 0 || !moved, "only the Controls row may leave the even spread");
                    if i == 0 {
                        controls.push((pixel, lang, room, gaps, moved, leads));
                    }
                }
            }
        }
    }
    slot_ui::text::set_pixel(false);
    for (pixel, lang, room, gaps, moved, leads) in controls {
        let gaps: Vec<f32> = gaps.iter().map(|g| g.0).collect();
        println!("controls pixel={pixel} {lang:?} {room}: gaps {gaps:?}, moved {moved}, button to own word / to the next {leads:?}");
    }
    println!("narrowest of every row: {parted} px round a button, {words} px between words");
}

/// Rows painted in columns `xs` of a face: first and one past the last.
fn ink_rows(face: &UndoFace, xs: std::ops::Range<u32>) -> (u32, u32) {
    let rows: Vec<u32> = (0..face.h).filter(|&y| painted(face, xs.clone(), y..y + 1)).collect();
    (rows[0], rows[rows.len() - 1] + 1)
}

/// The button of a footer legend stands centred on its word's capitals, in either style. Pixel
/// mode and the language are global: this test runs again in a process of its own.
#[test]
fn footer_buttons_sit_on_the_centre_of_their_capitals() {
    const ALONE: &str = "SLOT_LEGEND_CENTRE_ALONE";
    let name = "footer_buttons_sit_on_the_centre_of_their_capitals";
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
        println!("{said}");
        return;
    }
    slot_ui::i18n::set_lang(slot_ui::i18n::Lang::Fr);
    for pixel in [false, true] {
        slot_ui::text::set_pixel(pixel);
        let [back, _, open, _, _, set, ..] = quick_legend_faces(footer_ink(false));
        // RÉGLER keeps the baseline of RETOUR: the accent rises above, nothing drops below.
        let bottom = |f: &UndoFace, xs: std::ops::Range<u32>| ink_rows(f, xs).1;
        let set_word = slot_ui::legend_ink(&set).unwrap().start..set.w / 2;
        let back_word = back.w / 2..back.w;
        assert_eq!(bottom(&set, set_word), bottom(&back, back_word), "pixel={pixel}: two baselines");
        // RETOUR and OUVRIR: capitals only, no accent, no descender.
        for face in [&back, &open] {
            let ink = slot_ui::legend_ink(face).unwrap();
            let cols: Vec<u32> = (0..face.w).filter(|&x| painted(face, x..x + 1, 0..face.h)).collect();
            let split = match ink.button_first {
                true => cols.windows(2).find(|p| p[1] - p[0] > 1).unwrap()[1],
                false => cols.windows(2).rev().find(|p| p[1] - p[0] > 1).unwrap()[1],
            };
            let (left, right) = (ink_rows(face, 0..split), ink_rows(face, split..face.w));
            let (button, word) = if ink.button_first { (left, right) } else { (right, left) };
            println!("pixel={pixel}: button rows {button:?}, capitals {word:?}");
            let off = (button.0 + button.1).abs_diff(word.0 + word.1);
            assert!(off <= 1, "pixel={pixel}: button {button:?} and capitals {word:?} {off}/2 px apart");
        }
    }
    slot_ui::text::set_pixel(false);
}
