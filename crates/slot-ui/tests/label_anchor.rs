//! A real Super Nintendo label drawn on its cart keeps its top (where the title is printed) when
//! its mould's well is much wider than the scan; anything else is cut as `label_cover` cuts it.
//!
//! Every case goes through `cart_face`: the mould, and so the well, comes from the scan's shape
//! (`home_mould_of`), as on the shelf. A scan picks the well of its own shape, so the top is kept
//! only for a scan just past a mould's squarer edge: 2.60 to 2.63 in the Super Famicom / PAL well
//! (269x92, 2.92), 2.00 to 2.02 in the US well (193x86, 2.24).

use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::{cart_face, cart_face_with, home_mould_of, label_cover, label_geometry, HomeMould};

const RED: [u8; 4] = [220, 20, 20, 255];
const BLUE: [u8; 4] = [20, 20, 220, 255];

fn cart(stem: &str, label: &Path) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: stem.into(),
        rom: format!("Games/{stem}.sfc").into(),
        label: Some(label.to_path_buf()),
        title: stem.into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A `w`x`h` scan in `dir`, its top `band` rows red (the title), the rest blue.
fn scan(dir: &Path, w: u32, h: u32, band: u32) -> PathBuf {
    let path = dir.join(format!("{w}x{h}.png"));
    let rgba: Vec<u8> = (0..h)
        .flat_map(|y| {
            let px = if y < band { RED } else { BLUE };
            px.repeat(w as usize)
        })
        .collect();
    let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    path
}

/// The cart as the shelf draws it, and as it is drawn with its label cut centred by `label_cover`.
fn drawn_and_centred(c: &Cart) -> (Vec<u8>, Vec<u8>) {
    let (_, (_, _, w, h)) = label_geometry(c);
    let centred = label_cover(c.label.as_deref().unwrap(), w, h);
    (cart_face(c).rgba, cart_face_with(c, centred).rgba)
}

/// How many of the face's pixels in its label well are red (the title band).
fn red_in_well(c: &Cart, rgba: &[u8]) -> usize {
    let ((fw, _), (x, y, w, h)) = label_geometry(c);
    (y..y + h)
        .flat_map(|row| (x..x + w).map(move |col| ((row * fw + col) * 4) as usize))
        .filter(|&i| rgba[i] as i32 > rgba[i + 2] as i32 + 60)
        .count()
}

#[test]
fn a_scan_just_squarer_than_the_pal_well_keeps_its_title() {
    let d = tempfile::tempdir().unwrap();
    // 600x230 (2.61): still the PAL mould's shape, a tenth of it cut to the 2.92 well; its
    // title, the top 10 rows, sits in the 12 a centred cut takes off.
    let c = cart("Super Mario World (Europe)", &scan(d.path(), 600, 230, 10));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
    let (drawn, centred) = drawn_and_centred(&c);
    assert_eq!(red_in_well(&c, &centred), 0, "a centred cut kept the title");
    assert!(red_in_well(&c, &drawn) > 0, "the title was cut off the top");
}

#[test]
fn a_scan_just_squarer_than_the_us_well_keeps_its_title() {
    let d = tempfile::tempdir().unwrap();
    // 600x299 (2.01): still the US mould's shape, a tenth of it cut to the 2.24 well.
    let c = cart("Super Mario World (USA)", &scan(d.path(), 600, 299, 12));
    assert_eq!(home_mould_of(&c), Some(HomeMould::SnesUs));
    let (drawn, centred) = drawn_and_centred(&c);
    assert_eq!(red_in_well(&c, &centred), 0, "a centred cut kept the title");
    assert!(red_in_well(&c, &drawn) > 0, "the title was cut off the top");
}

#[test]
fn a_scan_in_a_well_of_its_own_shape_is_cut_as_before() {
    let d = tempfile::tempdir().unwrap();
    // A US label (600x257, 2.33) in the US well, a PAL one (600x209, 2.87) in the PAL well.
    for (stem, w, h) in [
        ("Super Mario World (Europe)", 600, 257),
        ("Super Mario World (USA)", 600, 209),
    ] {
        let c = cart(stem, &scan(d.path(), w, h, 24));
        let (drawn, centred) = drawn_and_centred(&c);
        assert!(drawn == centred, "{w}x{h} was not cut centred");
    }
}

#[test]
fn a_well_narrower_than_the_scan_is_cut_as_before() {
    let d = tempfile::tempdir().unwrap();
    // A label cut from a PAL cart's photo (780x200, 3.9): the sides go, centred as before.
    let c = cart("Super Mario World (Europe)", &scan(d.path(), 780, 200, 24));
    let (drawn, centred) = drawn_and_centred(&c);
    assert!(drawn == centred);
}

#[test]
fn a_box_cover_is_cut_as_before() {
    let d = tempfile::tempdir().unwrap();
    // A libretro box cover (512x371, 1.38) is no label: the name picks the well, and the cover
    // is cut centred into it, however much of it goes.
    for stem in ["Super Mario World (Europe)", "Super Mario World (USA)"] {
        let c = cart(stem, &scan(d.path(), 512, 371, 40));
        let (drawn, centred) = drawn_and_centred(&c);
        assert!(drawn == centred, "{stem}: a box cover was cut from its top");
    }
}
