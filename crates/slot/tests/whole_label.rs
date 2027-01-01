//! A picture taken whole: its four edges are on the cart, whatever the shape of the label.

use slot::art::whole::whole_label;
use slot_store::{Cart, Platform};
use slot_ui::HomeMould;
use std::path::Path;

/// The edges of the picture, from the top, clockwise. Nothing on a cart has these colours.
const EDGES: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 255]];
/// A box standing, one lying, a square, a banner and a strip.
const SHAPES: [(u32, u32); 5] = [(280, 395), (400, 280), (300, 300), (450, 100), (100, 450)];

/// Grey, with a band of its own colour along each edge.
fn framed(w: u32, h: u32) -> Vec<u8> {
    let band = w.min(h) / 9;
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let away = [y, w - 1 - x, h - 1 - y, x];
            let near = (0..4).min_by_key(|&e| away[e]).unwrap();
            match away[near] < band {
                true => EDGES[near],
                false => [120, 120, 120],
            }
        })
        .collect();
    png_of(w, h, png::ColorType::Rgb, &px)
}

fn png_of(w: u32, h: u32, color: png::ColorType, px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.write_header().unwrap().write_image_data(px).unwrap();
    out
}

/// One game for each shape of label there is: every system, every mould.
fn games() -> Vec<Cart> {
    let named = [
        (Platform::Nes, "Game (USA)"),
        (Platform::Nes, "Game (Japan)"),
        (Platform::Nes, "Babel no Tou (Japan)"),
        (Platform::Nes, "Esper Dream 2 - Aratanaru Tatakai (Japan)"),
        (Platform::Snes, "Game (USA)"),
        (Platform::Snes, "Game (Europe)"),
        (Platform::Md, "Game (USA)"),
        (Platform::Md, "Game (Japan)"),
        (Platform::Md, "Battle Squadron (USA)"),
        (Platform::Md, "Ballz 3D - The Battle of the Ballz (USA)"),
        (Platform::Md, "Brian Lara Cricket (Europe)"),
        (Platform::Md, "Virtua Racing (USA)"),
        (Platform::Md, "Sonic & Knuckles (USA)"),
        (Platform::Sms, "Game (USA)"),
        (Platform::Sms, "Game (Japan)"),
        (Platform::Gg, "Game (USA)"),
        (Platform::Gg, "CJ Elephant Fugitive (Europe)"),
        (Platform::Gb, "Game"),
        (Platform::Gbc, "Game"),
    ];
    let mut out: Vec<Cart> = named.into_iter().map(|(p, stem)| game(p, stem)).collect();
    for p in Platform::ALL {
        if !out.iter().any(|c| c.platform == p) {
            out.push(game(p, "Game"));
        }
    }
    let seen: Vec<HomeMould> = out.iter().filter_map(slot_ui::home_mould_of).collect();
    for mould in HomeMould::ALL {
        assert!(seen.contains(&mould), "no game for {mould:?}");
    }
    out
}

fn game(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.to_string(),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
        label: None,
        rom: format!("{stem}.{}", platform.extensions()[0]).into(),
    }
}

/// `look` at every game, a few at a time: each has a directory of its own.
fn for_each_game(look: impl Fn(&Path, &Cart) + Sync) {
    let games = games();
    std::thread::scope(|s| {
        for some in games.chunks(games.len().div_ceil(4)) {
            let look = &look;
            s.spawn(move || {
                let dir = tempfile::tempdir().unwrap();
                some.iter().for_each(|cart| look(dir.path(), cart));
            });
        }
    });
}

/// The cart with this label, as the shelf draws it.
fn drawn(dir: &Path, cart: &Cart, label: &[u8]) -> slot_ui::CartFace {
    let path = dir.join("label.png");
    std::fs::write(&path, label).unwrap();
    slot_ui::forget_label_dims(&path);
    slot_ui::cart_face(&Cart {
        label: Some(path),
        ..cart.clone()
    })
}

/// Where the band of each edge is on the face: x0, y0, x1, y1. None for one that is not there.
fn bands(face: &slot_ui::CartFace) -> [Option<(u32, u32, u32, u32)>; 4] {
    EDGES.map(|edge| {
        let mut found: Option<(u32, u32, u32, u32)> = None;
        for (i, px) in face.rgba.chunks_exact(4).enumerate() {
            let near = px.iter().zip(edge).all(|(a, b)| a.abs_diff(b) < 90);
            if near && px[3] > 200 {
                let (x, y) = (i as u32 % face.w, i as u32 / face.w);
                let f = found.get_or_insert((x, y, x, y));
                *f = (f.0.min(x), f.1.min(y), f.2.max(x), f.3.max(y));
            }
        }
        found
    })
}

/// Whether the four edges are there, each as long as the picture is wide or high, which has kept
/// its shape. Two pixels may be lost in the blur: a strip on a banner is six wide.
fn is_whole(face: &slot_ui::CartFace, (w, h): (u32, u32)) -> bool {
    let [Some(top), Some(right), Some(bottom), Some(left)] = bands(face) else {
        return false;
    };
    let (wide, high) = (right.2 - left.0 + 1, bottom.3 - top.1 + 1);
    let long = |n: u32, of: u32| (n + 2) as f32 >= of as f32 * 0.7;
    let same = (wide as f32 / high as f32) / (w as f32 / h as f32);
    long(top.2 - top.0 + 1, wide)
        && long(bottom.2 - bottom.0 + 1, wide)
        && long(left.3 - left.1 + 1, high)
        && long(right.3 - right.1 + 1, high)
        && (0.75..1.34).contains(&same)
}

#[test]
fn the_four_edges_are_on_the_cart_of_every_system() {
    for_each_game(|dir, cart| {
        for (w, h) in SHAPES {
            let label = whole_label(&framed(w, h), cart).unwrap();
            let face = drawn(dir, cart, &label);
            let what = format!("{} {} {w}x{h}", cart.platform.dir_name(), cart.stem);
            assert!(is_whole(&face, (w, h)), "{what}: {:?}", bands(&face));
        }
    });
}

/// Laid as it came, a strip loses its ends: what is looked for above can be missing.
#[test]
fn as_it_came_a_strip_is_cut() {
    for_each_game(|dir, cart| {
        // The case of a port or a TIC-80 game shows any picture whole.
        if !matches!(cart.platform, Platform::Port | Platform::Tic80) {
            let face = drawn(dir, cart, &framed(100, 450));
            assert!(!is_whole(&face, (100, 450)), "{}", cart.stem);
        }
    });
}

/// The label has the shape of the place it goes to, and that place stays the same with it.
#[test]
fn the_label_keeps_the_cart_of_its_game() {
    for_each_game(|dir, cart| {
        let label = whole_label(&framed(280, 395), cart).unwrap();
        let (_, w, h) = slot_ui::decode_png_bytes(&label).unwrap();
        let (lw, lh) = slot_ui::label_size(cart);
        assert_eq!(w * lh, h * lw, "{}", cart.stem);
        let path = dir.join("label.png");
        std::fs::write(&path, &label).unwrap();
        slot_ui::forget_label_dims(&path);
        let with = Cart {
            label: Some(path),
            ..cart.clone()
        };
        assert_eq!(slot_ui::label_size(&with), (lw, lh), "{}", cart.stem);
    });
}

/// A label may have picked another cart by its shape: the new one is made for the game's own.
#[test]
fn the_label_it_had_does_not_shape_the_new_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("label.png");
    let bare = game(Platform::Snes, "Game (USA)");
    std::fs::write(&path, framed(600, 209)).unwrap();
    let had = Cart {
        label: Some(path),
        ..bare.clone()
    };
    assert_ne!(slot_ui::label_size(&had), slot_ui::label_size(&bare));
    let picture = framed(280, 395);
    assert!(whole_label(&picture, &had) == whole_label(&picture, &bare));
}

/// See-through pixels show the ground, which is the picture's own colour, darker.
#[test]
fn a_picture_with_holes_lies_on_its_ground() {
    let cart = game(Platform::Gba, "Game");
    let px: Vec<u8> = (0..100 * 100)
        .flat_map(|i| match i % 100 < 50 {
            true => [200, 100, 40, 255],
            false => [0, 0, 0, 0],
        })
        .collect();
    let label = whole_label(&png_of(100, 100, png::ColorType::Rgba, &px), &cart).unwrap();
    let (rgba, w, h) = slot_ui::decode_png_bytes(&label).unwrap();
    let at = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
    let ground = at(0, 0).to_vec();
    assert_eq!(ground, [90, 45, 18, 255]);
    assert_eq!(at(w * 6 / 10, h / 2), ground);
    assert_eq!(at(w * 4 / 10, h / 2), [200, 100, 40, 255]);
}

#[test]
fn what_is_no_picture_or_too_big_a_one_makes_no_label() {
    let cart = game(Platform::Snes, "Game");
    let mut huge = framed(90, 90);
    huge[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
    let cut = framed(90, 90)[..60].to_vec();
    let clear = png_of(4, 4, png::ColorType::Rgba, &[0; 64]);
    for sent in [Vec::new(), b"GIF89a".to_vec(), huge, cut, clear] {
        assert!(whole_label(&sent, &cart).is_none());
    }
}
