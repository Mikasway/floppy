#[path = "support/legend_ink.rs"]
mod legend_ink;

use legend_ink::legend_ink;
use slot_ui::{
    core_button_legends, draw_legends, footer_ink, link_button_legends, quick_legend_faces, Canvas, Draw,
    TexId, UndoFace, HINT_EDGE, MOUTH_H,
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
        hint_is_beside(&link[1], false),
        "Mode sits to the left of Select"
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
        hint_is_beside(&core[1], false),
        "Core sits to the left of the d-pad"
    );
    assert!(
        hint_is_beside(&core[2], false),
        "OK sits to the left of A"
    );
}

/// The last row of a pixel legend's capitals, the rows above it they fill, and the first row of an accent on them.
const BASELINE: u32 = 34;
const CAPITALS: u32 = 11;
const ACCENT: u32 = 17;

/// Called in pixel mode, from the test that runs alone.
fn pixel_legends_sit_on_the_capital_baseline() {
    // The light bar's ink drops no shadow: the letters alone.
    let pixel = quick_legend_faces(footer_ink(true));
    let [accent, _] = slot_ui::prompt_legends(footer_ink(true), "Régler", "Effacer");
    let [plain, _] = slot_ui::prompt_legends(footer_ink(true), "Regler", "Effacer");
    for (face, label) in
        [(&pixel[0], "Back"), (&pixel[1], "Change"), (&pixel[2], "Open"), (&accent, "Régler")]
    {
        let (button, word) = halves(face);
        let (button_rows, text_rows) = (visible_rows(face, button), visible_rows(face, word));
        // The accent goes above the capitals without moving their baseline.
        assert_eq!(text_rows.1, BASELINE, "baseline for {label}");
        let top = if label == "Régler" { ACCENT } else { BASELINE - CAPITALS };
        assert_eq!(text_rows.0, top, "{label}");
        // The drawable band lies below the 6 px trim. Its first and last rows sum to 57.
        assert_eq!(button_rows.0 + button_rows.1, 57, "button for {label}");
    }
    // The accented word must retain every pixel of the unaccented capitals.
    assert_eq!(accent.w, plain.w);
    let rows = ((BASELINE - CAPITALS + 1) * plain.w * 4) as usize..;
    assert_eq!(accent.rgba[rows.clone()], plain.rgba[rows]);
}

/// The columns of a legend's button, and those of its word: the button's outline is unbroken, the
/// first empty columns past it part them.
fn halves(face: &UndoFace) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
    let cols: Vec<u32> = (0..face.w).filter(|&x| painted(face, x..x + 1, 0..face.h)).collect();
    let mut steps = cols.windows(2).filter(|p| p[1] - p[0] > 1).map(|p| p[1]);
    match legend_ink(face).button_first {
        true => steps.next().map(|at| (0..at, at..face.w)),
        false => steps.next_back().map(|at| (at..face.w, 0..at)),
    }
    .expect("a button and its word touch")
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
    // A 640 screen shows the 720 bar centred; the legends start on the footer's margin.
    let room = (mouth - 40) as u32 - slot_ui::LEGEND_MARGIN as u32;
    let mut measured = 0;
    for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
        slot_ui::i18n::set_lang(lang);
        let ink = footer_ink(false);
        let faces: Vec<UndoFace> = quick_legend_faces(ink)
            .into_iter()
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
    slot_ui::text::set_pixel(false);
    assert!(measured >= 28, "only {measured} legends measured");
}

/// Draws one side of the footer and says where its ink stands on the screen, legend by legend.
fn side_ink(row: &[&UndoFace], right: bool, canvas: Canvas) -> Vec<(f32, f32)> {
    let legends: Vec<_> =
        row.iter().enumerate().map(|(i, f)| ((TexId::from_raw(i + 1), f.w), 1.0)).collect();
    let mut out = Vec::new();
    draw_legends(canvas, &legends, right, 0.0, &mut out);
    let placed: Vec<_> = row
        .iter()
        .zip(&out)
        .map(|(f, d)| {
            let Draw::Tex { x, w, h, .. } = *d else { panic!("a legend is no texture") };
            assert_eq!((w, h), (f.w as f32, f.h as f32), "a legend is scaled");
            let ink = legend_ink(f);
            (x + ink.start as f32, x + ink.end as f32)
        })
        .collect();
    assert_eq!(placed.len(), row.len());
    placed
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
    let mut tightest = [f32::MAX; 2];
    for pixel in [false, true] {
        slot_ui::text::set_pixel(pixel);
        for lang in [slot_ui::i18n::Lang::Fr, slot_ui::i18n::Lang::En] {
            slot_ui::i18n::set_lang(lang);
            let ink = footer_ink(false);
            let [back, change, open, _, _, set, clear, reset] = quick_legend_faces(ink);
            let [ok, turn, page, edit, finish] = slot_ui::clock_legend_faces(ink);
            let [leave, tick, untick, visibility, hide, show, shelf] =
                slot_ui::picking_legend_faces(ink);
            let core = core_button_legends(ink);
            let [_, case] = slot_ui::booklet_case_legends(false, true);
            // What each side of the slot says, left and right, on every screen with a second legend.
            let rows: Vec<(bool, Vec<&UndoFace>)> = vec![
                (false, vec![&back]),
                (false, vec![&finish]),
                (false, vec![&leave, &reset]),
                (false, vec![&leave, &tick]),
                (false, vec![&leave, &untick]),
                (false, vec![&core[0]]),
                (true, vec![&clear, &set]),
                (true, vec![&page, &ok]),
                (true, vec![&turn, &ok]),
                (true, vec![&edit]),
                (true, vec![&open]),
                (true, vec![&change]),
                (true, vec![&visibility]),
                (true, vec![&hide]),
                (true, vec![&show]),
                (true, vec![&shelf]),
                (true, vec![&core[1], &core[2]]),
                (true, vec![&case]),
            ];
            for w in [640.0, 720.0] {
                let canvas = Canvas { w, h: 480.0 };
                let mut slot = Vec::new();
                slot_ui::draw_slot_back(canvas, None, 1.0, &mut slot);
                let Draw::Rect { x: bay_x, w: bay_w, .. } = slot[0] else {
                    panic!("the slot housing is missing");
                };
                let case_ink = side_ink(&[&case], true, canvas)[0].0;
                let clearance = case_ink - (bay_x + bay_w);
                assert!(clearance >= 3.0, "box footer, pixel={pixel} {lang:?} {w}: {clearance} px from the housing");
                let mouth = canvas.centred(slot_ui::MOUTH_W);
                for (i, (right, row)) in rows.iter().enumerate() {
                    let at = format!("row {i}, pixel={pixel} {lang:?} {w}");
                    let inks = side_ink(row, *right, canvas);
                    let (first, last) = (inks[0].0, inks[inks.len() - 1].1);
                    let (edge, air) = match right {
                        true => (w - last, first - (mouth + slot_ui::MOUTH_W)),
                        false => (first, mouth - last),
                    };
                    assert!((edge - slot_ui::LEGEND_MARGIN).abs() <= 1.0, "{at}: {edge} px from the edge");
                    assert!(air >= 3.0, "{at}: {air} px from the slot");
                    tightest[0] = tightest[0].min(air);
                    for (k, p) in inks.windows(2).enumerate() {
                        let gap = p[1].0 - p[0].1;
                        assert!(gap >= 10.0, "{at}: two legends {gap} px apart");
                        tightest[1] = tightest[1].min(gap);
                        // Each button sits nearer its own word than the legend on its other side.
                        for f in &row[k..k + 2] {
                            let own = inner_gap(f);
                            assert!((own as f32) < gap, "{at}: {own} px inside a legend, {gap} px to the next");
                        }
                    }
                }
            }
        }
    }
    slot_ui::text::set_pixel(false);
    println!("narrowest of every row: {} px to the slot, {} px between legends", tightest[0], tightest[1]);
}

/// The clear columns between a legend's button and its word: the button's outline is unbroken, the
/// first empty columns past it part them.
fn inner_gap(face: &UndoFace) -> u32 {
    let cols: Vec<u32> = (0..face.w).filter(|&x| painted(face, x..x + 1, 0..face.h)).collect();
    let mut steps = cols.windows(2).map(|p| p[1] - p[0] - 1).filter(|&s| s > 0);
    match legend_ink(face).button_first {
        true => steps.next(),
        false => steps.next_back(),
    }
    .expect("a button and its word touch")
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
        // The light bar's ink drops no shadow: the letters alone.
        let [back, _, open, ..] = quick_legend_faces(footer_ink(true));
        let [set, _] = slot_ui::prompt_legends(footer_ink(true), "Régler", "Effacer");
        // RÉGLER keeps the baseline of RETOUR: the accent rises above, nothing drops below.
        let bottom = |f: &UndoFace, xs: std::ops::Range<u32>| ink_rows(f, xs).1;
        assert_eq!(bottom(&set, halves(&set).1), bottom(&back, halves(&back).1), "pixel={pixel}: two baselines");
        // RETOUR and OUVRIR: capitals only, no accent, no descender.
        for face in [&back, &open] {
            let (button, word) = halves(face);
            let (button, word) = (ink_rows(face, button), ink_rows(face, word));
            println!("pixel={pixel}: button rows {button:?}, capitals {word:?}");
            let off = (button.0 + button.1).abs_diff(word.0 + word.1);
            assert!(off <= 1, "pixel={pixel}: button {button:?} and capitals {word:?} {off}/2 px apart");
        }
    }
    slot_ui::text::set_pixel(false);
}
