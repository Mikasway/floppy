#![cfg(feature = "nds")]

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

/// A 20x20 photo: a see-through margin around a solid green card.
fn write_photo(root: &Path) {
    let labels = root.join("Labels/NDS");
    std::fs::create_dir_all(&labels).unwrap();
    let mut rgba = vec![0u8; 20 * 20 * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 20, i / 20);
        if (2..18).contains(&x) && (2..18).contains(&y) {
            px.copy_from_slice(&[0, 200, 0, 255]);
        }
    }
    let file = std::fs::File::create(labels.join("Kart.card.png")).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 20, 20);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

#[test]
fn a_ds_card_with_a_photo_shows_the_photo_cut_to_the_card() {
    let d = tempfile::tempdir().unwrap();
    let cart = card(d.path());
    write_photo(d.path());
    let face = cart_face(&cart);
    let (w, h) = cart_box(Platform::Nds);
    assert_eq!((face.w, face.h), (w, h));
    let px = |x: u32, y: u32| &face.rgba[((y * w + x) * 4) as usize..][..4];
    assert_eq!(
        px(w / 2, h / 2),
        [0, 200, 0, 255],
        "the photo is not the face"
    );
    assert_eq!(
        px(w / 2, 2)[..3],
        [0, 200, 0],
        "the photo does not fill the card"
    );
    assert_eq!(px(0, 0)[3], 0, "the photo is not cut to the card's outline");
}

#[test]
fn a_ds_card_without_a_photo_is_drawn_as_before() {
    let d = tempfile::tempdir().unwrap();
    let cart = card(d.path());
    let before = cart_face(&cart);
    let green = before
        .rgba
        .chunks_exact(4)
        .filter(|p| p[..3] == [0, 200, 0])
        .count();
    assert!(green < 100, "a card with no photo shows one");
    write_photo(d.path());
    assert_ne!(cart_face(&cart).rgba, before.rgba, "the photo was not used");
    std::fs::remove_file(d.path().join("Labels/NDS/Kart.card.png")).unwrap();
    assert_eq!(
        cart_face(&cart).rgba,
        before.rgba,
        "without its photo the card changed"
    );
}
