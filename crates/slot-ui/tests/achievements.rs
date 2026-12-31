use slot_ui::{
    achievement_badge_face, band_y, draw_title_over_gauge, draw_unlock_popup, shelf_header_face, sheet_mark_face,
    trophy_gauge_face, trophy_gauge_rect, unlock_popup_face, Canvas, Draw, Printed, TexId, TrophyLook, UndoFace,
    BADGE_PX, CHECK_INK, CHECK_SHADE, POPUP_BADGE_PX, SPARKLE_FRAMES, TITLE_LINE_H,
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

/// How many of the gauge's twelve parts are gold, on its upper row.
fn lit(unlocked: u32, total: u32) -> usize {
    let f = trophy_gauge_face(unlocked, total, None);
    let y = f.h / 2;
    // The cup's foot stands on that row too: past it.
    let row: Vec<bool> = (28..f.w).map(|x| [CHECK_INK, CHECK_SHADE].contains(&px(&f, x, y))).collect();
    row.windows(2).filter(|w| w[1] && !w[0]).count() + usize::from(row[0])
}

#[test]
fn the_gauge_fills_and_is_full_only_once_every_achievement_is_unlocked() {
    for (unlocked, total, parts) in [(0, 38, 0), (1, 112, 1), (19, 38, 6), (111, 112, 11), (112, 112, 12), (0, 0, 0)] {
        assert_eq!(lit(unlocked, total), parts, "{unlocked}/{total}");
    }
}

#[test]
fn the_sparkle_plays_then_stops() {
    let still = trophy_gauge_face(38, 38, None);
    let mid = trophy_gauge_face(38, 38, Some(4));
    let after = trophy_gauge_face(38, 38, Some(SPARKLE_FRAMES));
    assert_ne!(still.rgba, mid.rgba);
    assert_eq!(still.rgba, after.rgba);
}

/// Under the title, over the bar; and as wide at most as the side of the list, whatever the count.
#[test]
fn the_gauge_stands_between_the_title_and_the_bar() {
    for (cw, ch) in [(640.0, 480.0), (720.0, 480.0), (720.0, 720.0)] {
        let canvas = Canvas { w: cw, h: ch };
        for (unlocked, total) in [(0, 7), (12, 38), (999, 999)] {
            let face = trophy_gauge_face(unlocked, total, None);
            let face = (TexId::from_raw(1), face.w, face.h);
            let [x, y, w, h] = trophy_gauge_rect(canvas, cw / 2.0, face);
            assert!((x + w / 2.0 - cw / 2.0).abs() <= 0.5);
            assert_eq!(y + h, band_y(canvas));
            assert!(w <= 212.0, "{unlocked}/{total}: {w} wide");
            let mut out = Vec::new();
            draw_title_over_gauge(canvas, Printed::new(TexId::from_raw(2), 200), TITLE_LINE_H, 1.0, &mut out);
            // The letters stop eight pixels over the foot of their face.
            assert!(matches!(out[..], [Draw::Tex { y: top, h, .. }] if top + h - 8.0 <= y + 4.0), "{out:?} over {y}");
            assert!(shelf_header_face("Kirby", None, cw).h < y as u32);
        }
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
