use slot_ui::{
    achievement_badge_face, draw_unlock_popup, shelf_header_face, shelf_header_rect, shelf_header_room,
    sheet_mark_face, trophy_plate_clear_of, trophy_plate_face, trophy_plate_rect,
    unlock_popup_face, Canvas, Draw, TexId, TrophyLook, UndoFace, BADGE_PX, CHECK_INK,
    CHECK_SHADE, POPUP_BADGE_PX, SPARKLE_FRAMES,
};

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
}

#[test]
fn the_trophy_looks_follow_the_count() {
    assert_eq!(TrophyLook::of(0, 38), TrophyLook::Outline);
    assert_eq!(TrophyLook::of(12, 38), TrophyLook::Gold);
    assert_eq!(TrophyLook::of(38, 38), TrophyLook::Full);
}

/// The colours of the slot bar, and the cup alone in the check's gold, lined in black.
#[test]
fn the_counter_is_on_the_shelf_headers_plate_and_its_cup_alone_is_gold() {
    for light in [false, true] {
        let header = shelf_header_face("Kirby", 720.0, light);
        for (unlocked, total) in [(0, 38), (12, 38), (38, 38), (112, 112)] {
            let f = trophy_plate_face(unlocked, total, None, light);
            assert_eq!((f.w, f.h), (132, 36), "{unlocked}/{total}");
            for y in 0..f.h - 8 {
                for x in 0..6 {
                    assert_eq!(px(&f, x, y), px(&header, x, y), "left side ({x}, {y})");
                    assert_eq!(px(&f, f.w - 1 - x, y), px(&header, header.w - 1 - x, y), "right side");
                }
            }
            let gold = [CHECK_INK, CHECK_SHADE];
            let at = (0..f.h).flat_map(|y| (0..f.w).map(move |x| (x, y))).filter(|(x, y)| gold.contains(&px(&f, *x, *y)));
            let at: Vec<(u32, u32)> = at.collect();
            assert!(!at.is_empty(), "no cup");
            for (x, y) in at {
                for (nx, ny) in [(x - 2, y), (x + 2, y), (x, y - 2), (x, y + 2)] {
                    let by = px(&f, nx, ny);
                    assert!(by == [0; 3] || gold.contains(&by), "the cup is not lined at ({nx}, {ny}): {by:?}");
                }
            }
        }
    }
    // Wider only past what it holds.
    assert!(trophy_plate_face(1000, 1000, None, false).w > 132);
}

#[test]
fn the_sparkle_plays_then_stops() {
    let still = trophy_plate_face(38, 38, None, false);
    let mid = trophy_plate_face(38, 38, Some(4), false);
    let after = trophy_plate_face(38, 38, Some(SPARKLE_FRAMES), false);
    assert_ne!(still.rgba, mid.rgba);
    assert_eq!(still.rgba, after.rgba);
}

#[test]
fn the_counter_hangs_from_the_top_edge_8_px_in_from_the_right() {
    let face = trophy_plate_face(12, 38, None, false);
    for cw in [640.0, 720.0] {
        let canvas = Canvas { w: cw, h: 480.0 };
        let [x, y, w, h] = trophy_plate_rect(canvas, (TexId::from_raw(1), face.w, face.h));
        assert_eq!((y, h), (0.0, 36.0), "on {cw}");
        assert_eq!((w, x + w), (face.w as f32, cw - 8.0), "on {cw}");
    }
}

#[test]
fn a_long_name_set_beside_the_counter_never_meets_it() {
    let long =
        "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";
    for cw in [640.0, 720.0] {
        let canvas = Canvas { w: cw, h: 480.0 };
        for (unlocked, total) in [(0, 38), (38, 38), (7, 112), (999, 999)] {
            let plate = trophy_plate_face(unlocked, total, None, false);
            let plate = (TexId::from_raw(1), plate.w, plate.h);
            let counter = cw - trophy_plate_rect(canvas, plate)[0];
            let set = shelf_header_face(long, shelf_header_room(cw, Some(counter)), false);
            let header = Some((TexId::from_raw(2), set.w, set.h));
            assert!(
                trophy_plate_clear_of(canvas, plate, header),
                "{unlocked}/{total} on {cw}"
            );
            let [hx, _, hw, _] = shelf_header_rect(canvas, set.w, set.h);
            assert!(
                hx + hw + 5.0 <= cw - counter,
                "{unlocked}/{total} on {cw}: no gap"
            );
            // Set for the whole canvas, the header would run under the counter: hidden rather.
            let whole = shelf_header_face(long, cw, false);
            let header = Some((TexId::from_raw(2), whole.w, whole.h));
            assert!(
                !trophy_plate_clear_of(canvas, plate, header),
                "{unlocked}/{total} on {cw}"
            );
            assert!(trophy_plate_clear_of(canvas, plate, None));
        }
        assert_eq!(shelf_header_room(cw, None), cw);
    }
}

#[test]
fn a_locked_badge_is_grey_and_the_popup_fits() {
    let red = [200u8, 20, 20, 255].repeat(64 * 64);
    let lit = achievement_badge_face(&red, 64, 64, false, BADGE_PX);
    let locked = achievement_badge_face(&red, 64, 64, true, BADGE_PX);
    assert_eq!((lit.w, lit.h), (BADGE_PX, BADGE_PX));
    assert_eq!(&lit.rgba[..3], &[200, 20, 20]);
    assert_eq!(locked.rgba[0], locked.rgba[1]);
    let long = "A very long achievement name that never fits on the screen at all";
    for (points, light) in [(None, true), (Some("+10"), false)] {
        let popup = unlock_popup_face(Some(&lit), ["Achievement!", long], points, 600, light);
        assert!(popup.w <= 600, "{}", popup.w);
    }
    assert!(sheet_mark_face(true).rgba != sheet_mark_face(false).rgba);
}

/// On the shelf it hides neither the name nor the counter at the top, nor the title over the bar.
#[test]
fn the_popup_is_clear_of_the_shelf_s_words_and_at_the_top_in_a_game() {
    let face = unlock_popup_face(None, ["Achievement!", "Ring Master"], Some("+10"), 600, true);
    let at = |canvas: Canvas, shown: f32, shelf: bool| {
        let mut out = Vec::new();
        draw_unlock_popup(canvas, Some((TexId::from_raw(1), face.w, face.h)), shown, shelf, &mut out);
        out.iter().find_map(|d| match *d {
            Draw::Tex { y, h, .. } => Some((y, y + h)),
            _ => None,
        })
    };
    for (w, h) in [(720.0, 480.0), (640.0, 480.0), (720.0, 720.0)] {
        let canvas = Canvas { w, h };
        let (top, foot) = at(canvas, 1.0, true).expect("on the shelf");
        assert!(top > slot_ui::HEADER_H as f32 && foot <= slot_ui::band_y(canvas) - 44.0, "{top}..{foot} at {w}x{h}");
        assert_eq!(at(canvas, 0.0, true), None);
        assert!(at(canvas, 0.01, true).expect("coming in").0 > slot_ui::band_y(canvas), "from the bottom");
        assert_eq!(at(canvas, 1.0, false).expect("in a game").0, 10.0);
    }
}

/// The server's badge stays in the popup, whole; with none, the gold cup is in its place.
#[test]
fn the_popup_has_the_server_s_badge_or_the_cup() {
    let red = [200u8, 20, 20, 255].repeat(64 * 64);
    let badge = achievement_badge_face(&red, 64, 64, false, POPUP_BADGE_PX);
    let words = ["Achievement!", "Ring Master"];
    for light in [false, true] {
        let count = |f: &UndoFace, ink: [u8; 3]| f.rgba.chunks_exact(4).filter(|p| p[..3] == ink).count();
        let own = unlock_popup_face(Some(&badge), words, Some("+10"), 600, light);
        assert_eq!(count(&own, [200, 20, 20]), (POPUP_BADGE_PX * POPUP_BADGE_PX) as usize);
        assert_eq!(count(&own, CHECK_INK), 0);
        let cup = unlock_popup_face(None, words, Some("+10"), 600, light);
        assert!(count(&cup, CHECK_INK) > 0);
        assert_eq!((own.w, own.h), (cup.w, cup.h));
    }
}
