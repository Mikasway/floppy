//! `Config/status.txt`: where the player is with a game.

mod common;

use std::path::Path;

use common::tmp_root;
use slot_store::GameStatus::{OnHold, Playing, ToTry};
use slot_store::{GameStatus, GameStatuses, Platform, Recent, LIST_MAX};

const GBA: Platform = Platform::Gba;

fn put(root: &Path, text: impl AsRef<[u8]>) {
    std::fs::write(root.join("Config/status.txt"), text).unwrap();
}

fn text(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config/status.txt")).unwrap_or_default()
}

fn give(root: &Path, stem: &str, status: Option<GameStatus>) -> GameStatuses {
    GameStatuses::give(root, GBA, stem, status).unwrap()
}

#[test]
fn a_game_has_one_status_and_the_last_marked_is_at_the_end() {
    let d = tmp_root();
    assert_eq!(GameStatuses::read(d.path()), GameStatuses::default());
    give(d.path(), "Zelda", Some(ToTry));
    give(d.path(), "Édition Émeraude (France)", Some(OnHold));
    let now = give(d.path(), "Zelda", Some(Playing));
    assert_eq!(text(d.path()), "hold gba/Édition Émeraude (France)\nplaying gba/Zelda\n");
    assert_eq!((now.of(GBA, "Zelda"), now.games().len()), (Some(Playing), 2));
    assert_eq!(now, GameStatuses::read(d.path()));
    assert_eq!(give(d.path(), "Zelda", None).of(GBA, "Zelda"), None);
    assert_eq!(text(d.path()), "hold gba/Édition Émeraude (France)\n");
}

#[test]
fn the_same_name_on_two_consoles_is_two_games() {
    let d = tmp_root();
    give(d.path(), "Tetris", Some(ToTry));
    let now = GameStatuses::give(d.path(), Platform::Gb, "Tetris", Some(OnHold)).unwrap();
    assert_eq!((now.of(GBA, "Tetris"), now.of(Platform::Gb, "Tetris")), (Some(ToTry), Some(OnHold)));
    let now = give(d.path(), "Tetris", None);
    assert_eq!((now.of(GBA, "Tetris"), now.of(Platform::Gb, "Tetris")), (None, Some(OnHold)));
}

#[test]
fn what_this_slot_does_not_know_stays_as_it_is() {
    let d = tmp_root();
    let newer = "replaying gba/Metroid\nhold dreamcast/Shenmue\nsomething else\n";
    put(d.path(), newer);
    let now = give(d.path(), "Zelda", Some(Playing));
    assert_eq!(text(d.path()), format!("{newer}playing gba/Zelda\n"));
    assert_eq!((now.of(GBA, "Metroid"), now.games().len()), (None, 1));
    GameStatuses::follow(d.path(), GBA, "Metroid", Some("Fusion")).unwrap();
    assert!(text(d.path()).starts_with("replaying gba/Fusion\nhold dreamcast/Shenmue\nsomething else\n"));
    // One status a game: the word it had goes when it is given another here.
    give(d.path(), "Fusion", Some(ToTry));
    assert_eq!(text(d.path()), "hold dreamcast/Shenmue\nsomething else\nplaying gba/Zelda\ntry gba/Fusion\n");
}

#[test]
fn a_file_changed_by_hand_reads() {
    let d = tmp_root();
    put(d.path(), b"\xEF\xBB\xBFplaying gba/Mario\r\ntry gba/Zelda\r\n\r\nhold gba/Pok\xE9mon\r\nplaying GBA/Zelda");
    let now = GameStatuses::read(d.path());
    // Of two lines of a game, the last.
    assert_eq!((now.of(GBA, "Zelda"), now.of(GBA, "Pokémon")), (Some(Playing), Some(OnHold)));
    assert_eq!((now.of(GBA, "Mario"), now.games().len()), (Some(Playing), 3));
    give(d.path(), "Zelda", Some(ToTry));
    assert_eq!(text(d.path()), "playing gba/Mario\nhold gba/Pokémon\ntry gba/Zelda\n");
}

#[test]
fn a_file_that_does_not_read_is_never_written_over() {
    let d = tmp_root();
    let big = "#".repeat(LIST_MAX as usize + 1);
    put(d.path(), &big);
    assert_eq!(GameStatuses::read(d.path()), GameStatuses::default());
    assert!(GameStatuses::give(d.path(), GBA, "Zelda", Some(ToTry)).is_err());
    assert!(GameStatuses::follow(d.path(), GBA, "Zelda", None).is_err());
    assert!(text(d.path()) == big);
}

#[test]
fn a_list_that_would_not_read_back_is_not_written() {
    let d = tmp_root();
    let full = format!("try gba/{}\n", "a".repeat(LIST_MAX as usize - 9));
    put(d.path(), &full);
    assert!(GameStatuses::give(d.path(), GBA, "Zelda", Some(ToTry)).is_err());
    assert!(text(d.path()) == full);
}

#[test]
fn a_game_renamed_or_deleted_takes_its_line_along() {
    let d = tmp_root();
    let before = "try gba/Zelda\nhold gb/Zelda\nplaying gba/Old\nhold gba/Mario\n";
    put(d.path(), before);
    let follow = |stem, to| GameStatuses::follow(d.path(), GBA, stem, to).unwrap();
    follow("Nobody", Some("Zelda"));
    follow("Zelda", Some("Zelda"));
    assert_eq!(text(d.path()), before);
    // `Old` was of a game that is gone.
    follow("Zelda", Some("Old"));
    assert_eq!(text(d.path()), "try gba/Old\nhold gb/Zelda\nhold gba/Mario\n");
    follow("Old", None);
    assert_eq!(text(d.path()), "hold gb/Zelda\nhold gba/Mario\n");
}

#[test]
fn nothing_to_change_does_not_write() {
    let d = tmp_root();
    give(d.path(), "Zelda", None);
    GameStatuses::follow(d.path(), GBA, "Zelda", None).unwrap();
    assert!(!d.path().join("Config/status.txt").exists());
}

/// The statuses of another card.
fn theirs(lines: &str) -> GameStatuses {
    let d = tmp_root();
    put(d.path(), lines);
    GameStatuses::read(d.path())
}

fn joined(root: &Path, lines: &str, finished: &[&str]) -> usize {
    let finished: Vec<_> = finished.iter().map(|s| Recent { platform: GBA, stem: s.to_string() }).collect();
    let coming = GameStatuses::coming(root, &theirs(lines), &finished).unwrap().games().len();
    assert_eq!(GameStatuses::join(root, &theirs(lines), &finished).unwrap(), coming, "as it was told");
    coming
}

#[test]
fn the_statuses_of_another_card_come_for_the_games_that_have_none_here() {
    let d = tmp_root();
    put(d.path(), "hold gba/Alpha\nlater gba/Newer\n");
    let bag = "try gba/Alpha\nplaying gba/Beta\ntry gba/Newer\nhold gb/Alpha\nplaying gba/Done\n";
    assert_eq!(joined(d.path(), bag, &["Done"]), 2);
    let want = "hold gba/Alpha\nlater gba/Newer\nplaying gba/Beta\nhold gb/Alpha\n";
    assert_eq!(text(d.path()), want);
    assert_eq!(joined(d.path(), bag, &["Done"]), 0, "nothing more the second time");
    assert_eq!(text(d.path()), want);
}

#[test]
fn a_card_with_no_status_takes_all_of_another_but_the_words_it_does_not_know() {
    let d = tmp_root();
    assert_eq!(joined(d.path(), "try gba/Alpha\nlater gba/Beta\nnonsense\nhold gba/Alpha\n", &[]), 1);
    assert_eq!(text(d.path()), "hold gba/Alpha\n", "the last of two");
}

#[test]
fn statuses_that_do_not_read_here_are_not_joined() {
    let d = tmp_root();
    let long = "try gba/Zelda\n".repeat(LIST_MAX as usize / 14 + 1);
    put(d.path(), &long);
    assert!(GameStatuses::coming(d.path(), &theirs("hold gba/Alpha\n"), &[]).is_err());
    assert!(GameStatuses::join(d.path(), &theirs("hold gba/Alpha\n"), &[]).is_err());
    assert!(text(d.path()) == long, "written over");
}
