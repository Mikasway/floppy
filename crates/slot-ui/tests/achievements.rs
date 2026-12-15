use slot_ui::{
    achievement_badge_face, gauge_lit, sheet_mark_face, trophy_plate_face, trophy_plate_rect,
    unlock_popup_face, Canvas, TexId, TrophyLook, BADGE_PX, SPARKLE_FRAMES,
};

const GOLD: [u8; 3] = [191, 155, 98];
const GREY: [u8; 3] = [168, 170, 170];

fn count(face: &slot_ui::UndoFace, ink: [u8; 3]) -> usize {
    face.rgba
        .chunks(4)
        .filter(|p| p[3] == 255 && p[..3] == ink)
        .count()
}

#[test]
fn the_trophy_looks_follow_the_count() {
    assert_eq!(TrophyLook::of(0, 38), TrophyLook::Outline);
    assert_eq!(TrophyLook::of(12, 38), TrophyLook::Gold);
    assert_eq!(TrophyLook::of(38, 38), TrophyLook::Full);
}

#[test]
fn the_gauge_lights_one_cell_early_and_all_only_at_the_end() {
    assert_eq!(gauge_lit(0, 38), 0);
    assert_eq!(gauge_lit(1, 38), 1);
    assert_eq!(gauge_lit(12, 38), 3);
    assert_eq!(gauge_lit(37, 38), 9);
    assert_eq!(gauge_lit(38, 38), 10);
    assert_eq!(gauge_lit(3, 0), 0);
}

#[test]
fn the_plate_is_menu_grey_with_more_gold_as_games_progress() {
    let none = trophy_plate_face(0, 38, None);
    let some = trophy_plate_face(12, 38, None);
    let all = trophy_plate_face(38, 38, None);
    assert!(count(&none, GREY) > 0);
    assert!(count(&some, GOLD) > count(&none, GOLD));
    assert!(count(&all, GOLD) > count(&some, GOLD));
    assert_eq!(none.w % 2, 0, "whole HUD pixels");
    assert_eq!(none.rgba.len(), (none.w * none.h * 4) as usize);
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
fn the_plate_sits_top_right_inside_the_screen() {
    let canvas = Canvas { w: 720.0, h: 480.0 };
    let face = trophy_plate_face(12, 38, None);
    let [x, y, w, h] = trophy_plate_rect(canvas, (TexId::from_raw(1), face.w, face.h));
    assert!(x > 360.0 && x + w <= 720.0 + 8.0, "{x} {w}");
    assert!(y < 20.0 && y + h < 100.0, "{y} {h}");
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
