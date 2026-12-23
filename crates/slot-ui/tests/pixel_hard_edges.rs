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

/// Where `rgba` is inked in `ink`: the first column and row, and one past the last.
fn inked(rgba: &[u8], w: u32, ink: [u8; 3]) -> (Vec<bool>, [u32; 4]) {
    let lit: Vec<bool> = rgba.chunks_exact(4).map(|p| p[3] == 255 && p[..3] == ink).collect();
    let at = |i: usize| (i as u32 % w, i as u32 / w);
    let on = || lit.iter().enumerate().filter(|(_, l)| **l).map(|(i, _)| at(i));
    let ends = [
        on().map(|p| p.0).min().unwrap(),
        on().map(|p| p.1).min().unwrap(),
        on().map(|p| p.0 + 1).max().unwrap(),
        on().map(|p| p.1 + 1).max().unwrap(),
    ];
    (lit, ends)
}

/// The keys' icons beside their letters: strokes of two squares, in the middle of the key.
#[test]
fn the_keys_icons_are_as_bold_as_their_letters_and_centred() {
    use slot_ui::{keyboard_cap_faces, Cap, Keyboard, Layout, Special};
    set_pixel(true);
    let kb = Keyboard::new(Layout::General, "", None, "");
    for w in [640.0, 720.0] {
        let faces = keyboard_cap_faces(&kb, slot_ui::Canvas { w, h: 480.0 });
        for (caps, faces) in kb.rows().iter().zip(&faces) {
            for (cap, [_, f]) in caps.iter().zip(faces) {
                let Cap::Special(key) = *cap else { continue };
                let (lit, [x0, y0, x1, y1]) = inked(&f.rgba, f.w, [0x18, 0x18, 0x1a]);
                assert!(x0 >= 4 && x1 + 4 <= f.w && y1 - y0 <= f.h - 8, "{key:?} fills its key");
                assert!(x0.abs_diff(f.w - x1) <= 2, "{key:?} at {w}: {x0} and {}", f.w - x1);
                if key == Special::Symbols {
                    assert!(y1 - y0 >= 18, "its words are {} px tall", y1 - y0);
                    continue;
                }
                assert_eq!([x0, y0], [f.w - x1, f.h - y1], "{key:?} is off the middle at {w}");
                let on = |x: u32, y: u32| lit[(y * f.w + x) as usize];
                for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
                    if on(x, y) {
                        let across = (x0..=x).rev().take_while(|x| on(*x, y)).count()
                            + (x + 1..x1).take_while(|x| on(*x, y)).count();
                        let down = (y0..=y).rev().take_while(|y| on(x, *y)).count()
                            + (y + 1..y1).take_while(|y| on(x, *y)).count();
                        assert!(across >= 4 && down >= 4, "{key:?}: a thin stroke at {x},{y}");
                    }
                }
            }
        }
    }
}

/// BASE OS stands on FLOPPY's line and as tall (`assets/update_cart.png`: rows 95 to 115).
#[test]
fn the_baseos_word_stands_beside_floppys() {
    set_pixel(true);
    let word = |f: slot_ui::CartFace, ink: fn(&[u8]) -> bool| {
        let [from, to] = [160, f.w];
        let rows = (0..f.h).filter(|y| {
            (from..to).any(|x| ink(&f.rgba[((y * f.w + x) * 4) as usize..][..4]))
        });
        let rows: Vec<u32> = rows.collect();
        (rows[0], rows[rows.len() - 1])
    };
    let pale = |p: &[u8]| p[3] == 255 && p[0] > 190 && p[1] > 180;
    let (floppy, baseos) =
        (word(slot_ui::update_cart_face(), pale), word(slot_ui::baseos_cart_face(), pale));
    assert!(floppy.0.abs_diff(baseos.0) <= 1 && floppy.1.abs_diff(baseos.1) <= 1, "{floppy:?} {baseos:?}");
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
