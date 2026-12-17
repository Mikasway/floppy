//! A UMD photo (`Labels/PSP/<stem>.card.png`), as the UMD's face, is cut by the UMD's own
//! silhouette and is not mirrored; without one, the UMD is drawn as before.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{cart_box, cart_face, cart_face_with};

fn umd(root: &Path) -> Cart {
    let games = root.join("Games/PSP");
    std::fs::create_dir_all(&games).unwrap();
    let rom = games.join("Loco.iso");
    std::fs::write(&rom, vec![0u8; 0x200]).unwrap();
    Cart {
        platform: Platform::Psp,
        stem: "Loco".into(),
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
    let labels = root.join("Labels/PSP");
    std::fs::create_dir_all(&labels).unwrap();
    let mut rgba = vec![0u8; 40 * 40 * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let red = i % 40 < 20;
        px.copy_from_slice(if red { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
    }
    let file = std::fs::File::create(labels.join("Loco.card.png")).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 40, 40);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

#[test]
fn a_umd_photo_is_cut_by_the_umd_silhouette_and_not_mirrored() {
    let d = tempfile::tempdir().unwrap();
    let cart = umd(d.path());
    write_photo(d.path());
    let face = cart_face(&cart);
    let (w, h) = cart_box(Platform::Psp);
    assert_eq!((face.w, face.h), (w, h));
    let px = |x: u32, y: u32| [0, 1, 2, 3].map(|c| face.rgba[((y * w + x) * 4 + c) as usize]);

    // The UMD's top is a half circle: its top corners are cut away.
    assert_eq!(px(1, 1)[3], 0, "the top-left corner is not cut");
    assert_eq!(px(w - 2, 1)[3], 0, "the top-right corner is not cut");
    assert_eq!(px(w / 2, h / 2)[3], 255, "the middle is not opaque");
    // Not mirrored: red on the left, blue on the right.
    let (l, r) = (px(w / 4, h / 2), px(3 * w / 4, h / 2));
    assert_eq!(l, [255, 0, 0, 255], "the photo's left half is not red");
    assert_eq!(r, [0, 0, 255, 255], "the photo's right half is not blue");
}

#[test]
fn without_a_photo_the_umd_is_drawn_as_before() {
    // Another game's photo beside it is not this game's.
    let d = tempfile::tempdir().unwrap();
    write_photo(d.path());
    std::fs::rename(
        d.path().join("Labels/PSP/Loco.card.png"),
        d.path().join("Labels/PSP/Other.card.png"),
    )
    .unwrap();
    let cart = umd(d.path());
    let face = cart_face(&cart);
    // A cart not under a games root never has a photo: the UMD as it was always drawn.
    let rootless = Cart {
        rom: "Loco.iso".into(),
        ..cart.clone()
    };
    let before = cart_face_with(&rootless, None);
    assert_eq!((face.w, face.h), cart_box(Platform::Psp));
    assert!(face.rgba == before.rgba, "the UMD without a photo changed");
    let px = |x: u32, y: u32| [0, 1, 2].map(|c| face.rgba[((y * face.w + x) * 4 + c) as usize]);
    assert_ne!(px(face.w / 4, face.h / 2), [255, 0, 0], "a photo was used without one");
}
