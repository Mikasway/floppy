//! In the pixel style nothing slot-ui draws is softened: every icon, badge, arrow and mark is made
//! of whole squares. Its own process, for the style is one switch for all of it.

use slot_ui::text::set_pixel;
use slot_ui::{badge_face, icon_face, link_art, net_bars_face, net_lock_face, Badge, Icon};

/// The share of a face's drawn pixels that soften an edge: seen through, and unlike the pixels
/// beside them. A shadow or a key's body let through the same everywhere is flat, not soft.
fn soft(rgba: &[u8], w: u32) -> f32 {
    let (w, h) = (w as i32, (rgba.len() / 4) as i32 / w as i32);
    let alpha = |x: i32, y: i32| match (0..w).contains(&x) && (0..h).contains(&y) {
        true => rgba[((y * w + x) * 4 + 3) as usize],
        false => 0,
    };
    let (mut drawn, mut softened) = (0, 0);
    for y in 0..h {
        for x in 0..w {
            let a = alpha(x, y);
            drawn += i32::from(a > 0);
            let like = |dx: i32, dy: i32| alpha(x + dx, y + dy) == a;
            let flat = (like(1, 0) || like(-1, 0)) && (like(0, 1) || like(0, -1));
            softened += i32::from(a > 0 && a < 255 && !flat);
        }
    }
    softened as f32 / drawn.max(1) as f32
}

#[test]
fn no_icon_or_mark_of_the_pixel_style_is_softened() {
    set_pixel(true);
    let ink = [0xff; 3];
    let mut faces: Vec<(String, Vec<u8>, u32)> = Vec::new();
    for icon in Icon::ALL {
        for px in [18.0, 22.0, slot_ui::HUD_ICON_PX, slot_ui::ALERT_PX, slot_ui::KID_ICON_PX] {
            let f = icon_face(icon, px, ink);
            faces.push((format!("{icon:?} at {px}"), f.rgba, f.w));
        }
    }
    for badge in [Badge::Link, Badge::LinkBroken] {
        let f = badge_face(badge, slot_ui::HUD_ICON_PX, ink);
        faces.push((format!("{badge:?}"), f.rgba, f.w));
    }
    for lit in [false, true] {
        for bars in 0..=3 {
            let f = net_bars_face(bars, lit);
            faces.push((format!("{bars} bars"), f.rgba, f.w));
        }
        let f = net_lock_face(lit);
        faces.push(("lock".into(), f.rgba, f.w));
    }
    let art = link_art();
    let named = [("clicks", art.clicks), ("left", art.arrow_left), ("right", art.arrow_right)];
    let arcs = art.arcs_left.into_iter().chain(art.arcs_right).map(|f| ("arc", f));
    faces.extend(named.into_iter().chain(arcs).map(|(n, f)| (n.to_string(), f.rgba, f.w)));
    let mark = slot_ui::baseos_cart_face();
    faces.push(("BASE OS".into(), mark.rgba, mark.w));

    let bad: Vec<String> = faces
        .iter()
        .map(|(name, rgba, w)| (name, soft(rgba, *w), rgba.chunks_exact(4).any(|p| p[3] > 0)))
        .filter(|(_, soft, inked)| *soft >= 0.03 || !inked)
        .map(|(name, soft, _)| format!("{name}: {:.0} %", soft * 100.0))
        .collect();
    assert!(bad.is_empty(), "{} of {} faces:\n{}", bad.len(), faces.len(), bad.join("\n"));
}
