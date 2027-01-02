//! A PlayStation or Dreamcast game's CD case: its console's spine, its box's front whole.

use slot_store::{Cart, Platform};
use slot_ui::{case_face, case_inside, front_art, CartFace, CASE_H, CASE_W, CASE_WELL, CD, FRONT};

fn game(platform: Platform) -> Cart {
    Cart {
        platform,
        stem: "Crash Bash (Europe)".into(),
        rom: "game.chd".into(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A green picture with a red border, a twentieth of it thick.
fn bordered(w: u32, h: u32) -> Vec<u8> {
    let red = |x: u32, y: u32| x.min(w - 1 - x) < w / 20 || y.min(h - 1 - y) < h / 20;
    let rgb: Vec<u8> = (0..w * h)
        .flat_map(|i| if red(i % w, i / w) { [220, 0, 0] } else { [0, 160, 0] })
        .collect();
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
    png
}

fn at(face: &CartFace, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * face.w + x) * 4) as usize;
    [face.rgba[i], face.rgba[i + 1], face.rgba[i + 2]]
}

fn is_red([r, g, _]: [u8; 3]) -> bool {
    r > 150 && g < 100
}

#[test]
fn each_console_has_its_spine_and_the_same_case() {
    let spine = |platform| at(&case_face(&game(platform), None), 3, 6);
    let dark = |c: [u8; 3]| c.iter().all(|c| *c < 40);
    assert!(dark(spine(Platform::Ps1)) && dark(spine(Platform::Port)));
    let [r, _, b] = spine(Platform::Dc);
    assert!(b > 150 && r < 60, "the Dreamcast's is blue");
    for platform in [Platform::Ps1, Platform::Dc, Platform::Port] {
        let face = case_face(&game(platform), None);
        assert_eq!((face.w, face.h), (CASE_W, CASE_H));
    }
}

/// A front filled to the square loses 3 % at most; another shape keeps its four edges.
#[test]
fn a_front_is_shown_whole() {
    for (w, h) in [(500, 500), (500, 488), (500, 440), (600, 400), (400, 600)] {
        let face = case_face(&game(Platform::Ps1), front_art(&bordered(w, h)));
        let k = (FRONT as f32 / w as f32).min(FRONT as f32 / h as f32);
        let square = w.min(h) as f32 >= w.max(h) as f32 * 0.97;
        let side = |n: u32| if square { FRONT } else { (n as f32 * k).round() as u32 };
        let (aw, ah) = (side(w), side(h));
        let (x0, y0) = (CASE_WELL.0 + (FRONT - aw) / 2, CASE_WELL.1 + (FRONT - ah) / 2);
        // Past the gleams, on each edge.
        for (x, y) in [
            (x0 + aw - 30, y0 + 2),
            (x0 + 30, y0 + ah - 3),
            (x0 + 2, y0 + ah - 30),
            (x0 + aw - 3, y0 + ah - 30),
        ] {
            assert!(is_red(at(&face, x, y)), "{w}x{h}: no edge at {x},{y}: {:?}", at(&face, x, y));
        }
    }
}

/// One a little too narrow or too tall for that (a card's crop, a scan) leaves no dark band either:
/// 3 % at most is cut, and what is missing is made up by a squeeze of 1 % at most.
#[test]
fn a_front_almost_square_leaves_no_band() {
    for (w, h) in [(496, 512), (512, 496), (512, 528), (512, 532), (944, 976)] {
        let art = front_art(&bordered(w, h)).unwrap();
        let face = CartFace { rgba: art, w: FRONT, h: FRONT };
        for i in 0..FRONT {
            for (x, y) in [(0, i), (FRONT - 1, i), (i, 0), (i, FRONT - 1)] {
                assert!(is_red(at(&face, x, y)), "{w}x{h}: a band at {x},{y}: {:?}", at(&face, x, y));
            }
        }
        // The green inside, 90 % of the picture, tells what was cut and how much it was squeezed.
        let green = |across: bool| {
            let on = |i: &u32| {
                let (x, y) = if across { (*i, FRONT / 2) } else { (FRONT / 2, *i) };
                !is_red(at(&face, x, y))
            };
            (0..FRONT).filter(on).count() as f32
        };
        let inner = |n: u32| (n - 2 * (n / 20)) as f32;
        let (across, down) = (green(true) / inner(w), green(false) / inner(h));
        assert!((across / down - 1.0).abs() < 0.018, "{w}x{h}: squeezed {across} {down}");
        let shown = |zoom: f32, n: u32| FRONT as f32 / zoom / n as f32;
        assert!(shown(across, w) > 0.96 && shown(down, h) > 0.96, "{w}x{h}: cut too much");
    }
    let wide = front_art(&bordered(500, 451)).unwrap();
    assert!(!is_red([wide[0], wide[1], wide[2]]), "another shape stays whole on the dark ground");
}

#[test]
fn a_game_with_no_front_has_its_title_and_its_console_printed() {
    let (x, y, w, h) = CASE_WELL;
    for platform in [Platform::Ps1, Platform::Dc] {
        let face = case_face(&game(platform), None);
        let shades = |y0: u32, y1: u32| {
            let all = (y0..y1).flat_map(|y| (x + 2..x + w - 2).map(move |x| (x, y)));
            all.map(|(x, y)| at(&face, x, y)).collect::<std::collections::HashSet<_>>().len()
        };
        assert!(shades(y + 30, y + h - 30) > 1, "no title on {platform:?}");
        assert!(shades(y + h + 8, y + FRONT - 8) > 1, "no console named on {platform:?}");
    }
    assert!(front_art(b"no picture").is_none());
}

/// The disc keeps its own picture whole, with nothing printed over it, and the front is not on it.
#[test]
fn the_disc_in_the_case_wears_its_own_picture() {
    let game = game(Platform::Dc);
    let shut = case_face(&game, front_art(&bordered(300, 300)));
    let blue = [20, 40, 230, 255].repeat((CD * CD) as usize);
    let inside = case_inside(&game, &shut, Some(blue));
    // The CD is under the tray in the texture.
    let (cx, cy) = (CD / 2, CASE_H + 2 + CD / 2);
    for (x, y) in [(cx, cy - 70), (cx, cy + 75), (cx - 70, cy), (cx + 70, cy)] {
        let [r, _, b] = at(&inside, x, y);
        assert!(b > 150 && r < 90, "at {x},{y}: {:?}", at(&inside, x, y));
    }
}

/// Each console's name is read in white on its spine, halfway up and clear of the edges.
#[test]
fn the_console_is_named_in_white_on_its_spine() {
    for (platform, height) in [(Platform::Ps1, 57), (Platform::Dc, 59)] {
        let face = case_face(&game(platform), None);
        let white = |x: u32, y: u32| at(&face, x, y).iter().all(|c| *c > 150);
        let rows: Vec<u32> = (10..face.h - 10).filter(|y| (3..15).any(|x| white(x, *y))).collect();
        assert!(!rows.is_empty(), "{platform:?}: no name");
        let (top, bottom) = (rows[0], rows[rows.len() - 1]);
        assert!((bottom - top + 1).abs_diff(height) <= 2, "{platform:?}: {top}..{bottom}");
        assert!((top + bottom).abs_diff(face.h - 1) <= 2, "{platform:?}: not halfway up");
        assert!((top..=bottom).all(|y| !white(2, y)), "{platform:?}: touches the edge");
    }
}
