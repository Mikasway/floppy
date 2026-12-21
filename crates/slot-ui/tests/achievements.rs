use std::collections::HashSet;

use slot_ui::{
    achievement_badge_face, check_face, series_header_face, series_header_rect, series_header_room,
    sheet_mark_face, trophy_plate_clear_of, trophy_plate_face, trophy_plate_rect,
    unlock_popup_face, Canvas, Emblem, TexId, TrophyLook, UndoFace, BADGE_PX, HEADER_H,
    SPARKLE_FRAMES,
};

fn px(f: &UndoFace, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * f.w + x) * 4) as usize;
    [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
}

/// The opaque colours of a finished game's check: its gold and its rim (not its shadow).
fn check_colours() -> HashSet<[u8; 3]> {
    let c = check_face(1);
    c.rgba
        .chunks(4)
        .filter(|p| p[3] == 255)
        .map(|p| [p[0], p[1], p[2]])
        .collect()
}

#[test]
fn the_trophy_looks_follow_the_count() {
    assert_eq!(TrophyLook::of(0, 38), TrophyLook::Outline);
    assert_eq!(TrophyLook::of(12, 38), TrophyLook::Gold);
    assert_eq!(TrophyLook::of(38, 38), TrophyLook::Full);
}

#[test]
fn the_counter_is_the_series_headers_frame_with_the_trophy_in_the_checks_gold() {
    let header = series_header_face("Kirby", None, 720.0);
    for (unlocked, total) in [(0, 38), (12, 38), (38, 38), (7, 112)] {
        let f = trophy_plate_face(unlocked, total, None);
        assert_eq!(f.h, HEADER_H, "{unlocked}/{total}");
        // The same frame as the header's, column by column at the left and down the ground.
        for y in 0..HEADER_H {
            for x in 0..6 {
                assert_eq!(px(&f, x, y), px(&header, x, y), "left side ({x}, {y})");
                assert_eq!(
                    px(&f, f.w - 1 - x, y),
                    px(&header, header.w - 1 - x, y),
                    "right side"
                );
            }
            assert_eq!(
                px(&f, 8, y),
                px(&header, 8, y),
                "ground or bottom layers at row {y}"
            );
        }
        // The trophy: 13 by 12 art units at twice, with a rim all round, 12 px in from the left,
        // only the check's colours, every one of them.
        let check = check_colours();
        let trophy: HashSet<[u8; 3]> = (3..31)
            .flat_map(|y| (12..42).map(move |x| (x, y)))
            .map(|(x, y)| px(&f, x, y))
            .filter(|c| *c != [0x1a, 0x1a, 0x1d])
            .collect();
        assert_eq!(trophy, check, "{unlocked}/{total}");
        // The count in white over its black shadow, after the trophy.
        assert!((48..f.w).any(|x| (0..34).any(|y| px(&f, x, y) == [255, 255, 255])));
    }
    // Wider for a longer count.
    assert!(trophy_plate_face(38, 38, None).w > trophy_plate_face(7, 112, None).w);
}

#[test]
fn the_trophy_and_the_count_sit_in_the_middle_of_the_ground() {
    let f = trophy_plate_face(12, 38, None);
    let rows = |hit: &dyn Fn([u8; 3]) -> bool, x0: u32, x1: u32| {
        let rows: Vec<u32> = (0..34)
            .filter(|y| (x0..x1).any(|x| hit(px(&f, x, *y))))
            .collect();
        (rows[0], *rows.last().unwrap())
    };
    let check = check_colours();
    // The trophy's 28 rows, 3 free above and below in the 34 of the ground.
    assert_eq!(rows(&|c| check.contains(&c), 0, f.w), (3, 30));
    // A digit's ink (the first one's columns): as much room above as below.
    let (top, bottom) = rows(&|c| c == [255, 255, 255], 48, 56);
    assert_eq!(top, 33 - bottom, "digit rows {top}..={bottom}");
}

#[test]
fn the_sparkle_plays_then_stops() {
    let still = trophy_plate_face(38, 38, None);
    let mid = trophy_plate_face(38, 38, Some(4));
    let after = trophy_plate_face(38, 38, Some(SPARKLE_FRAMES));
    assert_ne!(still.rgba, mid.rgba);
    assert_eq!(still.rgba, after.rgba);
}

#[test]
fn the_counter_hangs_from_the_top_edge_10_px_in_from_the_right() {
    let face = trophy_plate_face(12, 38, None);
    for cw in [640.0, 720.0] {
        let canvas = Canvas { w: cw, h: 480.0 };
        let [x, y, w, h] = trophy_plate_rect(canvas, (TexId::from_raw(1), face.w, face.h));
        assert_eq!((y, h), (0.0, 40.0), "on {cw}");
        assert_eq!((w, x + w), (face.w as f32, cw - 10.0), "on {cw}");
    }
}

#[test]
fn a_long_series_name_set_beside_the_counter_never_meets_it() {
    let long =
        "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";
    for cw in [640.0, 720.0] {
        let canvas = Canvas { w: cw, h: 480.0 };
        for (unlocked, total) in [(0, 38), (38, 38), (7, 112), (999, 999)] {
            let plate = trophy_plate_face(unlocked, total, None);
            let plate = (TexId::from_raw(1), plate.w, plate.h);
            let counter = cw - trophy_plate_rect(canvas, plate)[0];
            for emblem in [Some(Emblem::FinalFantasy), None] {
                let set = series_header_face(long, emblem, series_header_room(cw, Some(counter)));
                let header = Some((TexId::from_raw(2), set.w, set.h));
                assert!(
                    trophy_plate_clear_of(canvas, plate, header),
                    "{unlocked}/{total} on {cw}"
                );
                let [hx, _, hw, _] = series_header_rect(canvas, set.w, set.h);
                assert!(
                    hx + hw + 5.0 <= cw - counter,
                    "{unlocked}/{total} on {cw}: no gap"
                );
            }
            // Set for the whole canvas, the header would run under the counter: hidden rather.
            let whole = series_header_face(long, Some(Emblem::FinalFantasy), cw);
            let header = Some((TexId::from_raw(2), whole.w, whole.h));
            assert!(
                !trophy_plate_clear_of(canvas, plate, header),
                "{unlocked}/{total} on {cw}"
            );
            assert!(trophy_plate_clear_of(canvas, plate, None));
        }
        assert_eq!(series_header_room(cw, None), cw);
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
    let popup = unlock_popup_face(&lit, long, "+10 points", 680);
    assert!(popup.w <= 680, "{}", popup.w);
    assert!(sheet_mark_face(true).rgba != sheet_mark_face(false).rgba);
}
