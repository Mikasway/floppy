//! A NES or Mega Drive cart takes the mould its real label was scanned from, as the Super
//! Nintendo does: a tall NES scan (365x600) or a wide Famicom one (600x288) picks between the
//! NES and the Famicom family, a Japanese Mega Drive scan (600x450) or a Genesis / European one
//! (600x500) between the two Mega Drive carts. A picture of neither shape (a whole cart's photo)
//! leaves the name to decide, and a publisher's own Famicom cart (Namco, Konami) stays its own.

use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::{home_mould_of, home_pick_labelled, label_size, HomeMould};

fn cart(platform: Platform, stem: &str, label: Option<&Path>) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}.bin").into(),
        label: label.map(Path::to_path_buf),
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn png(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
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

fn mould(platform: Platform, stem: &str, label: Option<&Path>) -> Option<HomeMould> {
    home_mould_of(&cart(platform, stem, label))
}

#[test]
fn a_famicom_scan_on_a_us_name_gets_the_famicom_cart() {
    let dir = tempfile::tempdir().unwrap();
    let fc = png(dir.path(), "fc.png", 600, 288);
    assert_eq!(
        mould(Platform::Nes, "Super Mario Bros. (USA)", Some(&fc)),
        Some(HomeMould::Famicom)
    );
}

#[test]
fn a_nes_scan_on_a_japanese_name_gets_the_nes_cart() {
    let dir = tempfile::tempdir().unwrap();
    let nes = png(dir.path(), "nes.png", 365, 600);
    assert_eq!(
        mould(Platform::Nes, "Super Mario Bros. (Japan)", Some(&nes)),
        Some(HomeMould::Nes)
    );
}

#[test]
fn a_famicom_scan_keeps_the_publishers_own_cart() {
    let dir = tempfile::tempdir().unwrap();
    let fc = png(dir.path(), "fc.png", 600, 288);
    assert_eq!(
        mould(Platform::Nes, "Battle City (Japan)", Some(&fc)),
        Some(HomeMould::FamicomNamco)
    );
    assert_eq!(
        mould(Platform::Nes, "Battle City (Japan)", None),
        Some(HomeMould::FamicomNamco)
    );
}

#[test]
fn a_whole_cart_photo_leaves_the_nes_name_to_decide() {
    let dir = tempfile::tempdir().unwrap();
    let photo = png(dir.path(), "photo.png", 543, 600);
    assert_eq!(
        mould(Platform::Nes, "Plasma Ball (Japan)", Some(&photo)),
        Some(HomeMould::Famicom)
    );
    assert_eq!(
        mould(Platform::Nes, "Wally Bear and the No! Gang (USA)", Some(&photo)),
        Some(HomeMould::Nes)
    );
}

#[test]
fn a_japanese_scan_on_a_european_name_gets_the_japanese_mega_drive() {
    let dir = tempfile::tempdir().unwrap();
    let jp = png(dir.path(), "jp.png", 600, 450);
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (USA, Europe)", Some(&jp)),
        Some(HomeMould::MegaDriveJp)
    );
}

#[test]
fn a_genesis_scan_on_a_japanese_name_gets_the_western_mega_drive() {
    let dir = tempfile::tempdir().unwrap();
    let us = png(dir.path(), "us.png", 600, 500);
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (Japan)", Some(&us)),
        Some(HomeMould::MegaDrive)
    );
    // A Genesis label cut a little squarer still reads as one.
    let loose = png(dir.path(), "loose.png", 324, 252);
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (Japan)", Some(&loose)),
        Some(HomeMould::MegaDrive)
    );
}

#[test]
fn the_mega_drive_name_decides_without_a_scan_of_either_shape() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (Japan)", None),
        Some(HomeMould::MegaDriveJp)
    );
    let square = png(dir.path(), "box.png", 500, 500);
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (Japan)", Some(&square)),
        Some(HomeMould::MegaDriveJp)
    );
    assert_eq!(
        mould(Platform::Md, "Sonic The Hedgehog (USA, Europe)", Some(&square)),
        Some(HomeMould::MegaDrive)
    );
}

#[test]
fn a_western_scan_keeps_a_publishers_own_mega_drive_cart() {
    let dir = tempfile::tempdir().unwrap();
    let us = png(dir.path(), "us.png", 600, 500);
    assert_eq!(
        mould(Platform::Md, "Battle Squadron (USA, Europe)", Some(&us)),
        Some(HomeMould::MegaDriveEa)
    );
}

#[test]
fn a_western_scan_on_a_japanese_name_gets_the_plain_western_cart() {
    // Road Rash II has its own EA cart in the West; its Japanese release did not.
    let dir = tempfile::tempdir().unwrap();
    let us = png(dir.path(), "us.png", 600, 500);
    assert_eq!(
        mould(Platform::Md, "Road Rash II (USA, Europe)", Some(&us)),
        Some(HomeMould::MegaDriveEa)
    );
    assert_eq!(
        mould(Platform::Md, "Road Rash II (Japan)", Some(&us)),
        Some(HomeMould::MegaDrive)
    );
}

#[test]
fn a_famicom_scan_on_a_us_name_finds_the_publishers_cart() {
    let dir = tempfile::tempdir().unwrap();
    let fc = png(dir.path(), "fc.png", 600, 288);
    assert_eq!(
        mould(Platform::Nes, "Battle City (USA)", Some(&fc)),
        Some(HomeMould::FamicomNamco)
    );
}

#[test]
fn a_box_cover_leaves_the_nes_name_to_decide() {
    let dir = tempfile::tempdir().unwrap();
    let cover = png(dir.path(), "cover.png", 420, 600);
    assert_eq!(
        mould(Platform::Nes, "Tetris (Japan)", Some(&cover)),
        Some(HomeMould::Famicom)
    );
}

#[test]
fn the_label_is_cut_for_the_well_of_the_scans_mould() {
    let dir = tempfile::tempdir().unwrap();
    for (platform, stem, (w, h), want) in [
        (Platform::Nes, "Tetris (Europe)", (600, 288), HomeMould::Famicom),
        (Platform::Nes, "Tetris (Japan)", (365, 600), HomeMould::Nes),
        (Platform::Md, "Aladdin (Europe)", (600, 450), HomeMould::MegaDriveJp),
        (Platform::Md, "Aladdin (Japan)", (600, 500), HomeMould::MegaDrive),
    ] {
        let path = png(dir.path(), &format!("{stem}.png"), w, h);
        let c = cart(platform, stem, Some(&path));
        assert_eq!(home_mould_of(&c), Some(want), "{stem}");
        let (_, _, lw, lh) = want.label();
        assert_eq!(label_size(&c), (lw, lh), "{stem}");
    }
}

#[test]
fn a_famicom_scan_on_a_western_title_finds_its_japanese_cart() {
    // The western title is not the Famicom's: the Japanese release's cart is found through it.
    let dir = tempfile::tempdir().unwrap();
    let fc = png(dir.path(), "fc.png", 600, 288);
    assert_eq!(
        home_pick_labelled(
            Platform::Nes,
            "Ninja JaJaMaru's Big Adventure (USA) (Retro-Bit Generations)",
            Some(&fc)
        ),
        Some((HomeMould::Famicom, [0x8b, 0xe0, 0xc9], false))
    );
    assert_eq!(
        home_pick_labelled(
            Platform::Nes,
            "Tower of Druaga, The (World) (Evercade)",
            Some(&fc)
        ),
        Some((HomeMould::FamicomNamco, [0x11, 0x11, 0x11], false))
    );
}
