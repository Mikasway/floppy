use slot::romm::links::{follow, load, note, server_key, Link, GAMES};
use slot::romm::save_book::{Agreed, Book, SAVES};
use slot::romm::save_place::Kind;
use slot_store::Platform;
use tempfile::tempdir;

fn link(rom_id: u64, stem: &str) -> Link {
    Link {
        rom_id,
        size: 3,
        server: server_key("https://a"),
        platform: Platform::Gba,
        stem: stem.into(),
    }
}

#[test]
fn a_game_is_found_again_and_a_damaged_line_costs_only_itself() {
    let d = tempdir().unwrap();
    assert_eq!(load(d.path()).unwrap(), []);
    note(d.path(), link(1, "Pokémon\tÉmeraude")).unwrap();
    note(d.path(), link(2, "Metroid")).unwrap();
    let path = d.path().join(GAMES);
    let mut bytes = b"\xff\xfe\nnope\n5\t3\tx\tNOWHERE/Game\n".to_vec();
    bytes.extend(std::fs::read(&path).unwrap());
    std::fs::write(&path, bytes).unwrap();
    let want = [link(1, "Pokémon\tÉmeraude"), link(2, "Metroid")];
    assert_eq!(load(d.path()).unwrap(), want);
}

#[test]
fn a_link_follows_its_game_and_goes_with_it() {
    let d = tempdir().unwrap();
    note(d.path(), link(1, "Old")).unwrap();
    note(d.path(), link(2, "Other")).unwrap();
    follow(d.path(), Platform::Gb, "Old", None);
    follow(d.path(), Platform::Gba, "Old", Some("New"));
    assert_eq!(load(d.path()).unwrap(), [link(2, "Other"), link(1, "New")]);
    follow(d.path(), Platform::Gba, "New", None);
    assert_eq!(load(d.path()).unwrap(), [link(2, "Other")]);
}

#[test]
fn one_game_has_one_id_and_one_id_one_game() {
    let d = tempdir().unwrap();
    note(d.path(), link(1, "A")).unwrap();
    note(d.path(), link(1, "B")).unwrap();
    note(d.path(), link(2, "B")).unwrap();
    assert_eq!(load(d.path()).unwrap(), [link(2, "B")]);
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    let d = tempdir().unwrap();
    std::fs::create_dir_all(d.path().join(GAMES)).unwrap();
    assert!(note(d.path(), link(1, "A")).is_err());
    follow(d.path(), Platform::Gba, "A", None);
    assert!(d.path().join(GAMES).is_dir());
}

#[test]
fn the_address_of_the_server_is_in_neither_file() {
    let d = tempdir().unwrap();
    let key = server_key("https://romm.example.com:8443");
    assert_ne!(key, server_key("https://romm.example.com"));
    let link = Link {
        server: key.clone(),
        ..link(1, "A")
    };
    note(d.path(), link).unwrap();
    let agreed = Agreed {
        print: [7; 32],
        save_id: 9,
    };
    let mut book = Book::default();
    book.note(d.path(), &key, 1, Kind::Plain, agreed.clone()).unwrap();
    assert_eq!(Book::load(d.path()).of(&key, 1, Kind::Plain), Some(&agreed));
    assert_eq!(Book::load(d.path()).of("another", 1, Kind::Plain), None);
    for file in [GAMES, SAVES] {
        let text = std::fs::read_to_string(d.path().join(file)).unwrap();
        assert!(!text.contains("example"), "{file}");
    }
}
