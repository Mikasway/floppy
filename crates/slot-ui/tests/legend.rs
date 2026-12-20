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

    slot_ui::text::set_pixel(true);
    let pixel = quick_legend_faces(footer_ink(false));
    let accent = slot_ui::prompt_legends(footer_ink(false), "Régler", "Effacer");
    slot_ui::text::set_pixel(false);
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
