//! The pictures of a game's box: found by its name, the front first, then the back and the spine.

use std::path::Path;

use slot_store::{box_pictures, Platform};

fn put(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn names(root: &Path, platform: Platform, stem: &str) -> Vec<String> {
    let name = |p: &std::path::PathBuf| p.file_name().unwrap().to_str().unwrap().to_string();
    box_pictures(root, platform, stem).iter().map(name).collect()
}

#[test]
fn the_front_the_back_then_the_spine_whatever_the_case() {
    let d = tempfile::tempdir().unwrap();
    assert!(names(d.path(), Platform::Gba, "Emerald").is_empty());
    for name in ["Emerald.spine.webp", "EMERALD.Back.JPG", "Emerald.front.png"] {
        put(d.path(), &format!("Boxes/GBA/{name}"));
    }
    let all = ["Emerald.front.png", "EMERALD.Back.JPG", "Emerald.spine.webp"];
    assert_eq!(names(d.path(), Platform::Gba, "Emerald"), all);
    assert!(names(d.path(), Platform::Gbc, "Emerald").is_empty(), "another console's");
}

#[test]
fn a_side_that_is_missing_leaves_no_hole() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Boxes/PSP/Lumines.back.jpeg");
    assert_eq!(names(d.path(), Platform::Psp, "Lumines"), ["Lumines.back.jpeg"]);
}

#[test]
fn a_side_there_twice_is_shown_once() {
    let d = tempfile::tempdir().unwrap();
    for ext in ["webp", "png", "jpg"] {
        put(d.path(), &format!("Boxes/GB/Tetris.front.{ext}"));
    }
    assert_eq!(names(d.path(), Platform::Gb, "Tetris"), ["Tetris.front.jpg"]);
}

#[test]
fn only_a_picture_of_that_very_game_is_its_box() {
    let d = tempfile::tempdir().unwrap();
    for name in [
        "Emerald.png", "Emerald.front.gif", "Emerald.top.png", "Emerald 2.front.png", ".Emerald.front.png",
        "Emerald.front", "Emerald.back.png/1.png",
    ] {
        put(d.path(), &format!("Boxes/GBA/{name}"));
    }
    assert!(names(d.path(), Platform::Gba, "Emerald").is_empty());
}

#[test]
fn a_name_never_leads_out_of_the_consoles_folder() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Boxes/GBC/Fusion.front.png");
    put(d.path(), "Boxes/GBA/Emerald.front.png");
    for stem in ["../GBC/Fusion", "..", "", "../../Boxes/GBC/Fusion"] {
        assert!(names(d.path(), Platform::Gba, stem).is_empty(), "{stem:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Elsewhere/1.png");
    std::fs::create_dir_all(d.path().join("Boxes/GBA")).unwrap();
    std::os::unix::fs::symlink(d.path().join("Elsewhere/1.png"), d.path().join("Boxes/GBA/Emerald.front.png")).unwrap();
    assert!(names(d.path(), Platform::Gba, "Emerald").is_empty());
}
