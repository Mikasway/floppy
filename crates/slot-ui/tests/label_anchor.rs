//! A real label cropped to a much wider well keeps its top (where the title is printed).

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{cover, label_art_from, label_geometry};

const RED: [u8; 4] = [220, 20, 20, 255];
const BLUE: [u8; 4] = [20, 20, 220, 255];

fn cart(stem: &str, label: Option<&Path>) -> Cart {
    Cart {
        platform: Platform::Snes,
        stem: stem.into(),
        rom: "game.sfc".into(),
        label: label.map(Path::to_path_buf),
        title: stem.into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// A `w`x`h` scan, its top `band` rows red (the title), the rest blue.
fn scan(path: &Path, w: u32, h: u32, band: u32) {
    let rgba: Vec<u8> = (0..h)
        .flat_map(|y| {
            let px = if y < band { RED } else { BLUE };
            px.repeat(w as usize)
        })
        .collect();
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
}

/// The Super Famicom / PAL well (about 2.92), as a European name with no scan gets it.
fn pal_well() -> (u32, u32) {
    let (_, (_, _, w, h)) = label_geometry(&cart("Super Mario World (Europe)", None));
    (w, h)
}

#[test]
fn a_us_scan_in_the_pal_well_keeps_its_title() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Super Mario World (Europe).png");
    // A US label's shape (600x257, 2.33), its title in the top 9%.
    scan(&path, 600, 257, 24);
    let (w, h) = pal_well();
    assert!(w as f32 / h as f32 > 2.8, "not the PAL well: {w}x{h}");
    let out = label_art_from(&cart("Super Mario World (Europe)", Some(&path)), &path, w, h).unwrap();
    let top = &out[..(w * 4) as usize];
    assert!(
        top.chunks_exact(4).all(|p| p == RED),
        "the title band was cropped off the top"
    );
}

#[test]
fn a_near_matching_scan_stays_centred() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Super Mario World (Europe).png");
    // A PAL label's shape (600x209, 2.87) in the PAL well (2.92).
    scan(&path, 600, 209, 24);
    let (w, h) = pal_well();
    let out = label_art_from(&cart("Super Mario World (Europe)", Some(&path)), &path, w, h).unwrap();
    assert_eq!(out, cover(&path, w, h).unwrap());
}

#[test]
fn a_well_narrower_than_the_scan_stays_centred() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Super Mario World (Europe).png");
    // A wide PAL cart photo (3.9) into the PAL well: the sides go, centred as before.
    scan(&path, 780, 200, 24);
    let (w, h) = pal_well();
    let out = label_art_from(&cart("Super Mario World (Europe)", Some(&path)), &path, w, h).unwrap();
    assert_eq!(out, cover(&path, w, h).unwrap());
}
