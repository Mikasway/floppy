#![cfg(feature = "nds")]
//! A DS card photo, as the card's face, is cut by the shell's own mask: notch in the left edge,
//! round bottom-left foot, square bottom-right foot, and the picture is not mirrored.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{cart_box, cart_face};

fn card(root: &Path) -> Cart {
    let games = root.join("Games/NDS");
    std::fs::create_dir_all(&games).unwrap();
    let rom = games.join("Kart.nds");
    std::fs::write(&rom, vec![0u8; 0x200]).unwrap();
    Cart {
        platform: Platform::Nds,
        stem: "Kart".into(),
        rom,
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A fully opaque 40x40 photo: left half red, right half blue.
fn write_photo(root: &Path) {
    let labels = root.join("Labels/NDS");
    std::fs::create_dir_all(&labels).unwrap();
    let mut rgba = vec![0u8; 40 * 40 * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let red = i % 40 < 20;
        px.copy_from_slice(if red { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
    }
    let file = std::fs::File::create(labels.join("Kart.card.png")).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 40, 40);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

#[test]
fn a_ds_card_photo_is_cut_by_the_shell_mask_and_not_mirrored() {
    let d = tempfile::tempdir().unwrap();
    let cart = card(d.path());
    write_photo(d.path());
    let face = cart_face(&cart);
    let (w, h) = cart_box(Platform::Nds);
    assert_eq!((face.w, face.h), (w, h));
    let px = |x: u32, y: u32| [0, 1, 2, 3].map(|c| face.rgba[((y * w + x) * 4 + c) as usize]);

    // Round bottom-left foot, square bottom-right foot.
    assert_eq!(px(0, h - 1)[3], 0, "the bottom-left corner is not round");
    for (xs, ys) in [(0..4, 208..212)] {
        for (x, y) in ys.flat_map(|y| xs.clone().map(move |x| (x, y))) {
            assert!(px(x, y)[3] < 32, "bottom-left ({x},{y}) is not cut");
        }
    }
    // The square foot is near square: the pixel just inside its corner is whole plastic.
    for (x, y) in (195..199).flat_map(|x| (202..208).map(move |y| (x, y))) {
        assert!(px(x, y)[3] > 200, "bottom-right ({x},{y}) is cut");
    }
    // Notch in the left edge's second column, whole card six rows above and below.
    let notch = |y: u32| px(1, y)[3];
    assert!(
        notch(179) < 32 && notch(173) >= 200 && notch(185) >= 200,
        "no notch in the photo's left edge: {} {} {}",
        notch(173),
        notch(179),
        notch(185)
    );
    // Not mirrored: red on the left, blue on the right.
    let (l, r) = (px(w / 4, h / 2), px(3 * w / 4, h / 2));
    assert_eq!(l, [255, 0, 0, 255], "the photo's left half is not red");
    assert_eq!(r, [0, 0, 255, 255], "the photo's right half is not blue");
}
