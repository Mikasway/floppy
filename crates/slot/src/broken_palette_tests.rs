//! A picture whose colour table is empty, or one the `png` crate panics on: a picture like any
//! other that cannot be read, for whoever opens it.

use std::path::Path;

use slot_store::Platform;

use crate::cart_workers_tests::cart;

/// Lengths, in bytes, of a colour table that is no table, then two that are.
const BROKEN: [usize; 5] = [1, 2, 4, 771, 0];
const SOUND: [usize; 2] = [3, 768];

fn palette_png(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut png = Vec::new();
    let mut e = png::Encoder::new(&mut png, 8, 8);
    e.set_color(png::ColorType::Indexed);
    e.set_depth(png::BitDepth::Eight);
    e.set_palette(vec![90; bytes]);
    e.write_header().unwrap().write_image_data(&[0; 64]).unwrap();
    std::fs::write(path, png).unwrap();
}

/// What `read` finds for each table: `None` for the broken ones, a picture for the others.
fn only_sound_tables_read(name: &str, read: impl Fn(&Path) -> bool) {
    let d = tempfile::tempdir().unwrap();
    for bytes in BROKEN.into_iter().chain(SOUND) {
        palette_png(&d.path().join(name), bytes);
        let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(d.path())));
        assert_eq!(found.ok(), Some(SOUND.contains(&bytes)), "{bytes} bytes");
    }
}

#[test]
fn a_wallpaper_with_a_broken_palette_is_no_wallpaper() {
    only_sound_tables_read("Wallpapers/Sky.png", |root| {
        crate::wallpaper::load(root, "Sky.png", (64, 48)).is_some()
    });
}

#[test]
fn a_bezel_with_a_broken_palette_is_no_bezel() {
    only_sound_tables_read("Overlays/GBA/Frame.png", |root| {
        crate::overlay::decode_rgba(&root.join("Overlays/GBA/Frame.png")).is_some()
    });
}

#[test]
fn a_label_with_a_broken_palette_is_no_label() {
    only_sound_tables_read("label.png", |root| {
        slot_ui::decode_png_bytes(&std::fs::read(root.join("label.png")).unwrap()).is_some()
    });
}

#[test]
fn a_pc_game_whose_picture_has_a_broken_palette_keeps_its_titled_cd() {
    let d = tempfile::tempdir().unwrap();
    let c = cart(d.path(), Platform::Port, 0, Some((8, 8)));
    palette_png(c.label.as_ref().unwrap(), 2);
    let (face, inside) = crate::cart_build::build(d.path(), &c, true);
    let titled = slot_ui::case_inside(&c, &face, None);
    assert!(inside.is_some_and(|i| i.rgba == titled.rgba), "the case lost its CD");
}
