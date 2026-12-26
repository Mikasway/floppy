//! The booklet's folder: found by the game's name, its pages in order, and the page left.

use std::path::Path;

use slot_store::{
    booklet_pages, find_booklet, read_booklet_spot, write_booklet_spot, Platform, BOOKLET_PAGES_MAX,
};

fn put(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn names(dir: &Path) -> Vec<String> {
    let name = |p: &std::path::PathBuf| p.file_name().unwrap().to_str().unwrap().to_string();
    booklet_pages(dir).iter().map(name).collect()
}

#[test]
fn the_folder_is_found_whatever_the_case_and_only_with_a_page() {
    let d = tempfile::tempdir().unwrap();
    let find = |p, stem| find_booklet(d.path(), p, stem);
    assert_eq!(find(Platform::Gba, "Emerald"), None);
    std::fs::create_dir_all(d.path().join("Guides/GBA/EMERALD")).unwrap();
    put(d.path(), "Guides/GBA/EMERALD/readme.txt");
    assert_eq!(find(Platform::Gba, "Emerald"), None, "no page in it");
    put(d.path(), "Guides/GBA/EMERALD/1.jpg");
    assert_eq!(find(Platform::Gba, "Emerald"), Some(d.path().join("Guides/GBA/EMERALD")));
    assert_eq!(find(Platform::Gbc, "Emerald"), None, "another console's");
    // A picture of that name is no folder.
    put(d.path(), "Guides/GBA/Fusion");
    assert_eq!(find(Platform::Gba, "Fusion"), None);
}

#[test]
fn a_name_never_leads_out_of_the_consoles_folder() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Guides/GBC/1.jpg");
    put(d.path(), "Guides/1.jpg");
    std::fs::create_dir_all(d.path().join("Guides/GBA")).unwrap();
    for stem in ["../GBC", "..", ".", "", "../../Guides/GBC"] {
        assert_eq!(find_booklet(d.path(), Platform::Gba, stem), None, "{stem:?}");
    }
}

#[test]
fn pages_are_pictures_in_the_order_of_their_names() {
    let d = tempfile::tempdir().unwrap();
    for name in [
        "page 10.jpg", "Page 2.PNG", "page 1.webp", "page 02b.jpeg", "cover.png", "notes.txt",
        ".page 3.jpg", "page 4.gif", "jpg", "sub.jpg/1.jpg",
    ] {
        put(d.path(), name);
    }
    assert_eq!(names(d.path()), ["cover.png", "page 1.webp", "Page 2.PNG", "page 02b.jpeg", "page 10.jpg"]);
}

#[test]
fn numbers_too_long_for_a_machine_are_still_in_order() {
    let d = tempfile::tempdir().unwrap();
    for name in ["99999999999999999999999.png", "100000000000000000000000.png", "0007.png", "8.png", "é1.png"] {
        put(d.path(), name);
    }
    let order = ["0007.png", "8.png", "99999999999999999999999.png", "100000000000000000000000.png", "é1.png"];
    assert_eq!(names(d.path()), order);
}

#[test]
fn the_pages_past_the_most_are_left_out() {
    let d = tempfile::tempdir().unwrap();
    for n in 0..BOOKLET_PAGES_MAX + 2 {
        put(d.path(), &format!("{n}.png"));
    }
    let names = names(d.path());
    assert_eq!(names.len(), BOOKLET_PAGES_MAX);
    assert_eq!(names.last(), Some(&format!("{}.png", BOOKLET_PAGES_MAX - 1)));
}

#[cfg(unix)]
#[test]
fn a_link_is_neither_a_booklet_nor_a_page() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Elsewhere/1.png");
    put(d.path(), "Guides/GBA/Fusion/1.png");
    symlink(d.path().join("Elsewhere"), d.path().join("Guides/GBA/Emerald")).unwrap();
    symlink(d.path().join("Elsewhere/1.png"), d.path().join("Guides/GBA/Fusion/2.png")).unwrap();
    assert_eq!(find_booklet(d.path(), Platform::Gba, "Emerald"), None);
    assert_eq!(names(&d.path().join("Guides/GBA/Fusion")), ["1.png"]);
}

#[test]
fn the_page_left_is_kept_apart_from_the_guides() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Guides/GBA/Emerald");
    assert_eq!(read_booklet_spot(d.path(), &dir), 0);
    write_booklet_spot(d.path(), &dir, 6).unwrap();
    write_booklet_spot(d.path(), &d.path().join("Guides/GBC/Emerald"), 2).unwrap();
    assert_eq!(read_booklet_spot(d.path(), &dir), 6);
    let kept = std::fs::read_to_string(d.path().join("Config/booklets.txt")).unwrap();
    assert_eq!(kept, "GBA/Emerald = 7\nGBC/Emerald = 3\n");
    assert!(!d.path().join("Config/guides.txt").exists());
}

#[test]
fn a_page_that_is_no_number_is_the_first() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Guides/GBA/Emerald");
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    for text in ["x", "-3", "0", "", "99999999999999999999999"] {
        std::fs::write(d.path().join("Config/booklets.txt"), format!("GBA/Emerald = {text}\n")).unwrap();
        assert_eq!(read_booklet_spot(d.path(), &dir), 0, "{text:?}");
    }
}
