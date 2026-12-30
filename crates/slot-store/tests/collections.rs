//! `Collections/<name>.txt`: the shelves a player fills by hand.

mod common;

use std::path::Path;

use common::tmp_root;
use slot_store::{
    collection_name_ok, delete_collection, follow_collections, import_collection, CollectionImport, make_collection, make_empty_collection, move_in_collection,
    put_in_collection, read_collections, rename_collection, Beside, NotMade, Platform, Recent, COLLECTIONS_MAX, COLLECTION_BYTES_MAX, COLLECTION_LETTERS,
    set_collection_cover, COLLECTION_LINES_MAX,
};

const GBA: Platform = Platform::Gba;

#[test]
fn the_cover_survives_edits_and_rejects_paths() {
    let d = tmp_root();
    let root = d.path();
    put(root, "Mix.txt", "\u{feff}cover=old.png\r\ngba/Alpha\r\n# keep this\r\n");
    let chosen = set_collection_cover(root, "Mix", Some("Soirée.PNG")).unwrap();
    assert_eq!(chosen.cover.as_deref(), Some("Soirée.PNG"));
    let original = bytes(root, "Mix.txt");
    assert!(set_collection_cover(root, "Mix", Some("../Soirée.PNG")).is_err());
    assert_eq!(bytes(root, "Mix.txt"), original);
    let edited = put_in_collection(root, "Mix", GBA, "Bravo", true).unwrap();
    let moved = move_in_collection(root, "Mix", &edited.games[1], Beside::Before, &edited.games[0]).unwrap();
    assert_eq!(moved.cover, chosen.cover);
    rename_collection(root, "Mix", "Evening").unwrap();
    assert_eq!(read_collections(root)[0].cover, chosen.cover);
    assert!(set_collection_cover(root, "Evening", None).unwrap().cover.is_none());
    assert!(text(root, "Evening.txt").contains("# keep this\r\n"));
    assert!(!text(root, "Evening.txt").contains("cover="));
    assert_eq!(stems(root, "Evening"), ["Bravo", "Alpha"]);
}

fn put(root: &Path, file: &str, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(root.join("Collections")).unwrap();
    std::fs::write(root.join("Collections").join(file), text).unwrap();
}

fn bytes(root: &Path, file: &str) -> Vec<u8> {
    std::fs::read(root.join("Collections").join(file)).unwrap()
}

fn text(root: &Path, file: &str) -> String {
    String::from_utf8(bytes(root, file)).unwrap()
}

fn names(root: &Path) -> Vec<String> {
    read_collections(root).into_iter().map(|c| c.name).collect()
}

fn stems(root: &Path, name: &str) -> Vec<String> {
    let all = read_collections(root);
    let one = all.into_iter().find(|c| c.name == name).expect("the collection is read");
    one.games.into_iter().map(|g| g.stem).collect()
}

fn files(root: &Path) -> usize {
    std::fs::read_dir(root.join("Collections")).map_or(0, |d| d.count())
}

#[test]
fn a_collection_is_made_with_its_first_game_and_keeps_the_order_they_came_in() {
    let d = tmp_root();
    assert!(read_collections(d.path()).is_empty());
    make_collection(d.path(), "Pour l'été", GBA, "Zelda").unwrap();
    let now = put_in_collection(d.path(), "Pour l'été", GBA, "Advance Wars", true).unwrap();
    assert_eq!(now, read_collections(d.path())[0]);
    put_in_collection(d.path(), "Pour l'été", GBA, "Zelda", true).unwrap();
    assert_eq!(text(d.path(), "Pour l'été.txt"), "gba/Zelda\ngba/Advance Wars\n");
    put_in_collection(d.path(), "Pour l'été", GBA, "Zelda", false).unwrap();
    assert_eq!(stems(d.path(), "Pour l'été"), ["Advance Wars"]);
    put_in_collection(d.path(), "Pour l'été", GBA, "Advance Wars", false).unwrap();
    assert_eq!(text(d.path(), "Pour l'été.txt"), "", "empty, it is still there");
    assert_eq!(names(d.path()), ["Pour l'été"]);
}

#[test]
fn every_console_goes_in_the_same_collection() {
    let d = tmp_root();
    make_collection(d.path(), "Mix", GBA, "Même nom").unwrap();
    for platform in Platform::ALL {
        put_in_collection(d.path(), "Mix", platform, "Même nom", true).unwrap();
    }
    let games = read_collections(d.path()).remove(0).games;
    assert_eq!(games.len(), Platform::ALL.len());
    for platform in Platform::ALL {
        assert!(games.iter().any(|g| g.platform == platform && g.stem == "Même nom"), "{platform:?}");
        let left = put_in_collection(d.path(), "Mix", platform, "Même nom", false).unwrap();
        assert!(!left.games.iter().any(|g| g.platform == platform), "{platform:?}");
    }
}

#[test]
fn a_name_no_card_or_computer_takes_is_refused() {
    let long = "é".repeat(COLLECTION_LETTERS);
    for good in ["RPG", "Années 90", "Console", "COM", "COM10", "nulle part", "Mr. Do", &long] {
        assert!(collection_name_ok(good), "{good:?}");
    }
    let past = "é".repeat(COLLECTION_LETTERS + 1);
    let bad = [
        "", " ", "a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b", "a\nb", ".caché", "fin.", "fin ",
        "CON", "nul", "Aux.jeux", "com1", "LPT9", "prn .x", "order", "Finished Games", "JEUX TERMINÉS", &past,
    ];
    let d = tmp_root();
    for name in bad {
        assert!(!collection_name_ok(name), "{name:?}");
        assert!(matches!(make_collection(d.path(), name, GBA, "Zelda"), Err(NotMade::Name)), "{name:?}");
    }
    assert_eq!(files(d.path()), 0);
}

#[test]
fn a_name_already_there_is_refused_whatever_its_case_and_the_file_is_left_alone() {
    let d = tmp_root();
    put(d.path(), "Été.txt", "gba/Zelda\n");
    put(d.path(), "Trop gros.TXT", "x".repeat(COLLECTION_BYTES_MAX + 1));
    for name in ["Été", "été", "ÉTÉ", "trop gros"] {
        assert!(matches!(make_collection(d.path(), name, GBA, "Fusion"), Err(NotMade::Taken)), "{name}");
    }
    assert_eq!(text(d.path(), "Été.txt"), "gba/Zelda\n");
    assert_eq!(bytes(d.path(), "Trop gros.TXT").len(), COLLECTION_BYTES_MAX + 1);
}

#[test]
fn there_are_64_collections_at_most_by_name() {
    let d = tmp_root();
    for i in (0..COLLECTIONS_MAX).rev() {
        put(d.path(), &format!("n{i:02}.txt"), "gba/Zelda\n");
    }
    assert_eq!(names(d.path()), (0..COLLECTIONS_MAX).map(|i| format!("n{i:02}")).collect::<Vec<_>>());
    assert!(matches!(make_collection(d.path(), "Une autre", GBA, "Zelda"), Err(NotMade::Full)));
    assert_eq!(files(d.path()), COLLECTIONS_MAX);
    put(d.path(), "a.txt", "gba/Zelda\n");
    assert_eq!((names(d.path()).len(), names(d.path())[0].as_str()), (COLLECTIONS_MAX, "a"));
}

#[test]
fn a_file_at_its_bounds_is_read_and_one_past_them_is_never_written() {
    let d = tmp_root();
    let full = |n: usize| (0..n).map(|i| format!("gba/{i}\n")).collect::<String>();
    put(d.path(), "Lignes.txt", full(COLLECTION_LINES_MAX));
    put(d.path(), "Trop.txt", full(COLLECTION_LINES_MAX + 1));
    put(d.path(), "Octets.txt", "#".repeat(COLLECTION_BYTES_MAX));
    put(d.path(), "Lourd.txt", "#".repeat(COLLECTION_BYTES_MAX + 1));
    put(d.path(), "Bon.txt", "gba/Zelda\n");
    assert_eq!(names(d.path()), ["Bon", "Lignes", "Octets"], "the others do without them");
    assert_eq!(stems(d.path(), "Lignes").len(), COLLECTION_LINES_MAX);
    for name in ["Lignes", "Trop", "Octets", "Lourd"] {
        let before = bytes(d.path(), &format!("{name}.txt"));
        assert!(put_in_collection(d.path(), name, GBA, "Zelda", true).is_err(), "{name}");
        assert_eq!(bytes(d.path(), &format!("{name}.txt")), before, "{name}");
    }
    follow_collections(d.path(), GBA, "1", Some("Un"));
    assert_eq!(text(d.path(), "Trop.txt"), full(COLLECTION_LINES_MAX + 1));
    assert!(stems(d.path(), "Lignes").contains(&"Un".to_string()));
}

#[test]
fn a_folder_in_the_place_of_a_file_stops_nothing() {
    let d = tmp_root();
    std::fs::create_dir_all(d.path().join("Collections/Dossier.txt")).unwrap();
    put(d.path(), "Bon.txt", "gba/Zelda\n");
    assert_eq!(names(d.path()), ["Bon"]);
    assert!(put_in_collection(d.path(), "Dossier", GBA, "Zelda", true).is_err());
    assert!(matches!(make_collection(d.path(), "Dossier", GBA, "Zelda"), Err(NotMade::Taken)));
}

#[test]
fn a_file_made_on_a_computer_is_read_and_its_other_lines_stay_as_they_are() {
    let d = tmp_root();
    // Notepad's mark, Windows' line ends, ANSI accents, a line of a newer slot, no end to the last.
    let had = b"\xEF\xBB\xBFgba/Zelda\r\n\r\ncover=\xC9t\xE9.png\r\nGBA/Pok\xE9mon\r\nnew/Thing\r\ngba/Zelda\r\ngb/Catrap";
    put(d.path(), "PC.txt", had);
    assert_eq!(stems(d.path(), "PC"), ["Zelda", "Pokémon", "Catrap"]);
    put_in_collection(d.path(), "PC", GBA, "Fusion", true).unwrap();
    assert_eq!(bytes(d.path(), "PC.txt"), [&had[..], b"\ngba/Fusion\n"].concat());
    put_in_collection(d.path(), "PC", GBA, "Zelda", false).unwrap();
    let left = b"\r\ncover=\xC9t\xE9.png\r\nGBA/Pok\xE9mon\r\nnew/Thing\r\ngb/Catrap\ngba/Fusion\n";
    assert_eq!(bytes(d.path(), "PC.txt"), left);
    follow_collections(d.path(), GBA, "Pokémon", Some("Émeraude"));
    let named = "gba/Émeraude\r\n".as_bytes();
    assert_eq!(bytes(d.path(), "PC.txt"), [&left[..17], named, &left[30..]].concat());
}

#[test]
fn a_game_renamed_or_deleted_is_followed_in_every_collection() {
    let d = tmp_root();
    put(d.path(), "A.txt", "gba/Zelda\ngb/Zelda\ngba/Fusion\n");
    put(d.path(), "B.txt", "gba/Fusion\ngba/Minish Cap\ngba/Zelda\n");
    put(d.path(), "C.txt", "gba/Minish Cap\n");
    follow_collections(d.path(), GBA, "Zelda", Some("Minish Cap"));
    assert_eq!(text(d.path(), "A.txt"), "gba/Minish Cap\ngb/Zelda\ngba/Fusion\n");
    assert_eq!(text(d.path(), "B.txt"), "gba/Fusion\ngba/Minish Cap\n", "the old one of that name was gone");
    assert_eq!(text(d.path(), "C.txt"), "gba/Minish Cap\n");
    follow_collections(d.path(), GBA, "Minish Cap", None);
    assert_eq!(text(d.path(), "A.txt"), "gb/Zelda\ngba/Fusion\n");
    assert_eq!(text(d.path(), "C.txt"), "");
}

#[test]
fn the_files_of_before_are_left_aside() {
    let d = tmp_root();
    for file in ["order.txt", "Finished Games.txt", "Jeux terminés.txt", ".Mix.txt.1.2.tmp", "photo.png"] {
        put(d.path(), file, "gba/Zelda\n");
    }
    put(d.path(), "Puzzlers.txt", "gba/Apotris\n");
    assert_eq!(names(d.path()), ["Puzzlers"]);
    follow_collections(d.path(), GBA, "Zelda", None);
    assert_eq!(text(d.path(), "Finished Games.txt"), "gba/Zelda\n");
}

#[test]
fn a_collection_gone_from_the_card_is_not_made_again_by_a_tick() {
    let d = tmp_root();
    assert!(put_in_collection(d.path(), "Partie", GBA, "Zelda", true).is_err());
    assert!(!d.path().join("Collections").exists());
}

/// Nothing is left of a write the card refused, and what was there still is.
#[test]
fn a_card_that_refuses_the_folder_makes_nothing() {
    let d = tmp_root();
    std::fs::write(d.path().join("Collections"), "a file").unwrap();
    assert!(matches!(make_collection(d.path(), "Mix", GBA, "Zelda"), Err(NotMade::Card(_))));
    assert_eq!(std::fs::read_to_string(d.path().join("Collections")).unwrap(), "a file");
}

fn gba(stem: &str) -> Recent {
    Recent { platform: GBA, stem: stem.into() }
}

#[test]
fn a_game_moves_beside_another_and_every_other_line_stays() {
    let d = tmp_root();
    put(d.path(), "Mine.txt", "gba/A\n# mine\ngba/Hidden\ngba/B\ngba/C");
    let go = |stem: &str, side: Beside, by: &str| {
        move_in_collection(d.path(), "Mine", &gba(stem), side, &gba(by)).unwrap();
        text(d.path(), "Mine.txt")
    };
    // The last line had no end: no two games share a line.
    assert_eq!(go("C", Beside::Before, "A"), "gba/C\ngba/A\n# mine\ngba/Hidden\ngba/B\n");
    assert_eq!(go("A", Beside::After, "B"), "gba/C\n# mine\ngba/Hidden\ngba/B\ngba/A\n");
    // One that is not there moves nothing, and none moves beside itself.
    let still = "gba/C\n# mine\ngba/Hidden\ngba/B\ngba/A\n";
    assert_eq!(go("Gone", Beside::After, "B"), still);
    assert_eq!(go("A", Beside::Before, "Gone"), still);
    assert_eq!(go("A", Beside::Before, "A"), still);
    assert!(move_in_collection(d.path(), "None", &gba("A"), Beside::After, &gba("B")).is_err());
}

#[test]
fn a_game_listed_twice_moves_once_and_the_mark_of_notepad_stays_first() {
    let d = tmp_root();
    put(d.path(), "Mine.txt", "\u{feff}gba/A\r\ngba/B\r\ngba/A\r\ngba/C\r\n");
    let now = move_in_collection(d.path(), "Mine", &gba("A"), Beside::After, &gba("B")).unwrap();
    assert_eq!(now.games, [gba("B"), gba("A"), gba("C")]);
    assert_eq!(text(d.path(), "Mine.txt"), "\u{feff}gba/B\r\ngba/A\r\ngba/C\r\n");
}

#[test]
fn a_collection_takes_a_new_name_with_its_file_as_it_is() {
    let d = tmp_root();
    let body = "gba/A\n# mine\n";
    put(d.path(), "Mine.txt", body);
    put(d.path(), "Other.txt", "gba/B\n");
    assert!(matches!(rename_collection(d.path(), "Mine", "a/b"), Err(NotMade::Name)));
    assert!(matches!(rename_collection(d.path(), "Mine", "order"), Err(NotMade::Name)));
    assert!(matches!(rename_collection(d.path(), "Mine", "OTHER"), Err(NotMade::Taken)));
    assert!(matches!(rename_collection(d.path(), "Gone", "New"), Err(NotMade::Card(_))));
    assert_eq!((text(d.path(), "Mine.txt"), text(d.path(), "Other.txt")), (body.into(), "gba/B\n".into()));
    // Its own name in other letters is not taken.
    rename_collection(d.path(), "Mine", "MINE").unwrap();
    assert_eq!(names(d.path()), ["MINE", "Other"]);
    rename_collection(d.path(), "MINE", "Yours").unwrap();
    assert_eq!(names(d.path()), ["Other", "Yours"]);
    assert_eq!((text(d.path(), "Yours.txt").as_str(), files(d.path())), (body, 2));
}

#[test]
fn a_collection_goes_only_once_its_copy_is_kept() {
    let d = tmp_root();
    put(d.path(), "Mine.txt", "gba/A\n");
    let refused = delete_collection(d.path(), "Mine", |_| Err(std::io::Error::other("full")));
    assert!(refused.is_err());
    assert_eq!(text(d.path(), "Mine.txt"), "gba/A\n", "gone without its copy");
    let mut kept = String::new();
    delete_collection(d.path(), "Mine", |path| {
        kept = std::fs::read_to_string(d.path().join(path))?;
        Ok(())
    })
    .unwrap();
    assert_eq!((kept.as_str(), files(d.path())), ("gba/A\n", 0));
    assert!(delete_collection(d.path(), "Mine", |_| Ok(())).is_err());
}

/// Known by its size alone: nothing of it is read.
#[test]
fn a_file_past_its_bound_is_turned_down_whatever_it_holds() {
    let d = tmp_root();
    put(d.path(), "Big.txt", "gba/A\n");
    let big = std::fs::File::options().write(true).open(d.path().join("Collections/Big.txt")).unwrap();
    big.set_len(COLLECTION_BYTES_MAX as u64 + 1).unwrap();
    assert!(read_collections(d.path()).is_empty());
    let e = put_in_collection(d.path(), "Big", GBA, "B", true).unwrap_err();
    assert_eq!((e.kind(), e.to_string().as_str()), (std::io::ErrorKind::InvalidData, "file past its bound"));
}

/// Notepad's "Unicode": a line put at its end would be read by nobody, and spoil the rest.
#[test]
fn a_file_in_utf16_is_left_as_it_is() {
    let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let marked = [b"\xFF\xFE".to_vec(), wide("gba/Alpha\r\n")].concat();
    for had in [marked, wide("gba/Alpha\r\n")] {
        let d = tmp_root();
        let root = d.path();
        put(root, "Mix.txt", &had);
        assert!(names(root).is_empty(), "a file that does not read has no shelf");
        assert!(put_in_collection(root, "Mix", GBA, "Bravo", true).is_err());
        assert!(set_collection_cover(root, "Mix", Some("Bravo.png")).is_err());
        let import = import_collection(root, "Mix", b"gba/Bravo\n", |_| panic!("nothing to keep")).unwrap();
        assert!(matches!(import, CollectionImport::Left), "{import:?}");
        assert_eq!(bytes(root, "Mix.txt"), had);
    }
}

#[test]
fn zeros_at_the_end_do_not_hide_the_games_before_them() {
    let d = tmp_root();
    put(d.path(), "Mix.txt", b"gba/Alpha\n\0\0\0\0");
    assert_eq!(stems(d.path(), "Mix"), ["Alpha"]);
}

#[test]
fn a_cover_named_in_ansi_is_read() {
    let d = tmp_root();
    put(d.path(), "Mix.txt", b"cover=\xC9t\xE9.png\r\ngba/Alpha\r\n");
    assert_eq!(read_collections(d.path())[0].cover.as_deref(), Some("Été.png"));
}

#[test]
fn an_empty_collection_is_made_once_and_erases_nothing() {
    let d = tempfile::tempdir().unwrap();
    make_empty_collection(d.path(), "Plus tard").unwrap();
    let path = d.path().join("Collections/Plus tard.txt");
    assert_eq!(std::fs::read(&path).unwrap(), b"");
    assert_eq!(read_collections(d.path()).len(), 1);
    std::fs::write(&path, "gba/Zelda\n").unwrap();
    assert!(matches!(make_empty_collection(d.path(), "plus TARD"), Err(NotMade::Taken)));
    assert!(matches!(make_empty_collection(d.path(), "../dehors"), Err(NotMade::Name)));
    assert_eq!(std::fs::read(&path).unwrap(), b"gba/Zelda\n");
}
