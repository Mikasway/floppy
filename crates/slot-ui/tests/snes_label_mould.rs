//! A Super Nintendo cart takes the mould its real label was scanned from: a US scan (600x257)
//! on a European name gets the US cart, a Super Famicom or PAL scan (600x209) on a US name the
//! PAL one, so the label lands in a well of its own shape and nothing of it is cut. Without a
//! label, or with a picture of neither shape, the name decides.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{home_mould_of, label_size, HomeMould};

fn cart(stem: &str, label: Option<&Path>) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: stem.into(),
        rom: format!("Games/{stem}.sfc").into(),
        label: label.map(Path::to_path_buf),
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn png(dir: &Path, name: &str, w: u32, h: u32) -> std::path::PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    writer
        .write_image_data(&vec![200u8; (w * h * 4) as usize])
        .unwrap();
    path
}

#[test]
fn a_us_scan_on_a_european_name_gets_the_us_cart() {
    let dir = tempfile::tempdir().unwrap();
    let us = png(dir.path(), "Super Mario World (Europe).png", 600, 257);
    let c = cart("Super Mario World (Europe)", Some(&us));
    assert_eq!(home_mould_of(&c), Some(HomeMould::SnesUs));
    let (_, _, w, _) = HomeMould::SnesUs.label();
    // The US well's width; 193 * 257 / 600 = 83 rows, 3.5% short of the well's 86: shown whole.
    assert_eq!(label_size(&c), (w, 83), "the label is cut for the US well, whole");
}

#[test]
fn a_pal_scan_on_a_us_name_gets_the_pal_cart() {
    let dir = tempfile::tempdir().unwrap();
    let pal = png(dir.path(), "Contra III (USA).png", 600, 209);
    let c = cart("Contra III - The Alien Wars (USA)", Some(&pal));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
    // A label cut from a PAL cart's photo is longer still.
    let photo = png(dir.path(), "Contra III photo.png", 332, 94);
    let c = cart("Contra III - The Alien Wars (USA)", Some(&photo));
    assert_eq!(home_mould_of(&c), Some(HomeMould::Snes));
}

#[test]
fn the_name_decides_without_a_scan_of_either_shape() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        home_mould_of(&cart("Super Mario World (Europe)", None)),
        Some(HomeMould::Snes)
    );
    assert_eq!(
        home_mould_of(&cart("Super Mario World (USA)", None)),
        Some(HomeMould::SnesUs)
    );
    let square = png(dir.path(), "box.png", 500, 500);
    assert_eq!(
        home_mould_of(&cart("Super Mario World (Europe)", Some(&square))),
        Some(HomeMould::Snes)
    );
    let missing = dir.path().join("gone.png");
    assert_eq!(
        home_mould_of(&cart("Super Mario World (USA)", Some(&missing))),
        Some(HomeMould::SnesUs)
    );
    let junk = dir.path().join("junk.png");
    std::fs::write(&junk, b"not a png at all, not even close").unwrap();
    assert_eq!(
        home_mould_of(&cart("Super Mario World (USA)", Some(&junk))),
        Some(HomeMould::SnesUs)
    );
}

// A replaced scan taking the other mould is tested in `label_shape.rs`: the size is kept for a
// few seconds, and only a test inside the crate can make that wait run out without sleeping
// through it.
