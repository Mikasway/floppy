//! A game's notes on the card: `Notes/<SYS>/<stem>.txt`, one note a line, the latest first.

use std::path::{Path, PathBuf};

use slot_store::{add_note, change_note, note_file, read_notes, Platform, NOTES_MAX};
use tempfile::TempDir;

fn card() -> (TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let path = note_file(d.path(), Platform::Gba, "Emerald");
    (d, path)
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn a_new_note_goes_on_top_and_makes_the_file() {
    let (d, path) = card();
    assert_eq!(path, d.path().join("Notes/GBA/Emerald.txt"));
    assert_eq!(read_notes(&path).unwrap(), Vec::<String>::new());
    add_note(&path, "Coffre : 4512").unwrap();
    add_note(&path, "gT7m Qx2a").unwrap();
    assert_eq!(read_notes(&path).unwrap(), ["gT7m Qx2a", "Coffre : 4512"]);
    assert_eq!(bytes(&path), "gT7m Qx2a\nCoffre : 4512\n".as_bytes());
}

#[test]
fn nothing_is_made_without_a_note() {
    let (d, path) = card();
    read_notes(&path).unwrap();
    add_note(&path, "").unwrap();
    add_note(&path, "  \t ").unwrap();
    change_note(&path, 0, "gone", "").unwrap();
    assert!(!d.path().join("Notes").exists());
}

#[test]
fn a_change_touches_its_line_alone() {
    let (_d, path) = card();
    put(&path, b"\xEF\xBB\xBFun\r\n\r\n  deux  \r\n\ntrois");
    assert_eq!(read_notes(&path).unwrap(), ["un", "deux", "trois"]);
    change_note(&path, 1, "deux", "DEUX").unwrap();
    assert_eq!(bytes(&path), b"\xEF\xBB\xBFun\r\n\r\nDEUX\r\n\ntrois");
    change_note(&path, 2, "trois", "3").unwrap();
    assert_eq!(bytes(&path), b"\xEF\xBB\xBFun\r\n\r\nDEUX\r\n\n3");
    add_note(&path, "zero").unwrap();
    assert_eq!(bytes(&path), b"\xEF\xBB\xBFzero\r\nun\r\n\r\nDEUX\r\n\n3");
}

#[test]
fn a_note_kept_as_it_was_writes_nothing() {
    let (_d, path) = card();
    put(&path, b"  a\tb \x07\r\n");
    assert_eq!(read_notes(&path).unwrap(), ["a b"]);
    change_note(&path, 0, "a b", "a b").unwrap();
    assert_eq!(bytes(&path), b"  a\tb \x07\r\n");
}

#[test]
fn an_emptied_note_goes_with_its_line() {
    let (_d, path) = card();
    put(&path, b"un\n\ndeux\ntrois\n");
    change_note(&path, 1, "deux", " ").unwrap();
    assert_eq!(bytes(&path), b"un\n\ntrois\n");
}

#[test]
fn of_two_same_notes_the_picked_one_changes() {
    let (_d, path) = card();
    put(&path, b"a\nb\na\n");
    change_note(&path, 2, "a", "c").unwrap();
    assert_eq!(bytes(&path), b"a\nb\nc\n");
}

#[test]
fn a_note_moved_meanwhile_is_found_and_one_gone_is_added() {
    let (_d, path) = card();
    put(&path, b"new\nun\ndeux\n");
    change_note(&path, 0, "un", "1").unwrap();
    assert_eq!(bytes(&path), b"new\n1\ndeux\n");
    change_note(&path, 0, "gone", "back").unwrap();
    assert_eq!(bytes(&path), b"back\nnew\n1\ndeux\n");
    change_note(&path, 0, "gone", "").unwrap();
    assert_eq!(bytes(&path), b"back\nnew\n1\ndeux\n");
}

#[test]
fn a_file_not_in_utf_8_is_read_and_written_back_in_utf_8() {
    let (_d, path) = card();
    put(&path, b"cl\xE9\nfin\n");
    assert_eq!(read_notes(&path).unwrap(), ["cl\u{e9}", "fin"]);
    change_note(&path, 1, "fin", "FIN").unwrap();
    assert_eq!(bytes(&path), "cl\u{e9}\nFIN\n".as_bytes());
}

#[test]
fn what_cannot_be_seen_is_left_out() {
    let (_d, path) = card();
    put(
        &path,
        "a\u{1b}[31m\u{202e}b\u{200b}\u{feff}\u{7f}c\n\u{200b}\n".as_bytes(),
    );
    assert_eq!(read_notes(&path).unwrap(), ["a[31mbc"]);
}

#[test]
fn a_file_too_big_is_refused_and_left_alone() {
    let (_d, path) = card();
    let full = vec![b'a'; NOTES_MAX];
    put(&path, &full);
    assert_eq!(read_notes(&path).unwrap()[0].len(), NOTES_MAX);
    assert!(add_note(&path, "b").is_err(), "it would no longer open");
    assert_eq!(bytes(&path), full);
    let over = vec![b'a'; NOTES_MAX + 1];
    put(&path, &over);
    assert!(read_notes(&path).is_err());
    assert!(add_note(&path, "b").is_err());
    assert!(change_note(&path, 0, "a", "b").is_err());
    assert_eq!(bytes(&path), over);
}

#[test]
fn a_write_that_fails_says_so() {
    let (d, path) = card();
    // A file where the folder should be: nothing can be written under it.
    std::fs::write(d.path().join("Notes"), b"x").unwrap();
    let e = add_note(&path, "secret").unwrap_err();
    assert!(!e.to_string().contains("secret"));
    assert_eq!(std::fs::read(d.path().join("Notes")).unwrap(), b"x");
}

#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    let (_d, path) = card();
    std::fs::create_dir_all(&path).unwrap();
    assert!(read_notes(&path).is_err());
    assert!(add_note(&path, "b").is_err());
}

#[test]
fn the_case_of_the_name_does_not_matter() {
    let (d, path) = card();
    put(&d.path().join("Notes/GBA/EMERALD.TXT"), b"un\n");
    let found = note_file(d.path(), Platform::Gba, "Emerald");
    assert_eq!(found.file_name().unwrap(), "EMERALD.TXT");
    add_note(&found, "deux").unwrap();
    assert_eq!(
        std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
        1
    );
}
