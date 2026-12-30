//! What a game looks like before it is played: its title screen, pictures of it, then the
//! player's own screenshots, the latest first.

use std::path::Path;

use slot_store::{previews, Platform, PREVIEW_SHOTS_MAX};

fn put(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn names(root: &Path, platform: Platform, stem: &str) -> Vec<String> {
    let name = |p: &std::path::PathBuf| p.file_name().unwrap().to_str().unwrap().to_string();
    previews(root, platform, stem).iter().map(name).collect()
}

fn shot(second: usize) -> String {
    format!("2026-01-02_03-04-{second:02}-678.png")
}

#[test]
fn the_title_the_game_then_the_latest_screenshots() {
    let d = tempfile::tempdir().unwrap();
    assert!(names(d.path(), Platform::Gba, "Emerald").is_empty());
    for name in ["Emerald.game2.png", "EMERALD.Title.JPG", "Emerald.game.webp"] {
        put(d.path(), &format!("Previews/GBA/{name}"));
    }
    for second in [1, 2] {
        put(d.path(), &format!("Screenshots/GBA/Emerald/{}", shot(second)));
    }
    let all = ["EMERALD.Title.JPG", "Emerald.game.webp", "Emerald.game2.png", &shot(2), &shot(1)];
    assert_eq!(names(d.path(), Platform::Gba, "Emerald"), all);
    assert!(names(d.path(), Platform::Gbc, "Emerald").is_empty(), "another console's");
    assert!(names(d.path(), Platform::Gba, "Ruby").is_empty(), "another game's");
}

#[test]
fn a_game_with_screenshots_alone_has_them() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), &format!("Screenshots/PSP/Lumines/{}", shot(1)));
    put(d.path(), "Screenshots/PSP/Lumines/notes.png");
    assert_eq!(names(d.path(), Platform::Psp, "Lumines"), [shot(1)]);
}

#[test]
fn only_so_many_screenshots_and_the_latest() {
    let d = tempfile::tempdir().unwrap();
    for second in 0..PREVIEW_SHOTS_MAX + 5 {
        put(d.path(), &format!("Screenshots/GB/Tetris/{}", shot(second)));
    }
    let found = names(d.path(), Platform::Gb, "Tetris");
    assert_eq!(found.len(), PREVIEW_SHOTS_MAX);
    assert_eq!(found[0], shot(PREVIEW_SHOTS_MAX + 4));
}

#[test]
fn only_a_picture_of_that_very_game() {
    let d = tempfile::tempdir().unwrap();
    for name in ["Emerald.png", "Emerald.title.gif", "Emerald.game9.png", "Emerald 2.title.png", "Emerald.game.png/1.png"] {
        put(d.path(), &format!("Previews/GBA/{name}"));
    }
    put(d.path(), "Previews/GBC/Fusion.title.png");
    for stem in ["Emerald", "../GBC/Fusion", "..", ""] {
        assert!(names(d.path(), Platform::Gba, stem).is_empty(), "{stem:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Elsewhere/1.png");
    for to in ["Previews/GBA/Emerald.title.png".to_string(), format!("Screenshots/GBA/Emerald/{}", shot(1))] {
        let to = d.path().join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(d.path().join("Elsewhere/1.png"), to).unwrap();
    }
    assert!(names(d.path(), Platform::Gba, "Emerald").is_empty());
}
