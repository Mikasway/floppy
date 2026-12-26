mod common;

use std::path::Path;

use common::tmp_root;
use slot_store::{play_date, PlayLog, Platform, Recent, Turn};

const DAY: u64 = 1_766_700_000;

fn game(platform: Platform, stem: &str) -> Recent {
    Recent { platform, stem: stem.into() }
}

fn gba(stem: &str) -> Recent {
    game(Platform::Gba, stem)
}

fn turn(game: Recent, secs: u64, at: Option<u64>) -> Turn {
    Turn { game, secs, at }
}

fn put(root: &Path, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config/played.txt"), text).unwrap();
}

fn text(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config/played.txt")).unwrap()
}

/// Each game with its time and date, as a new start reads them.
fn read(root: &Path) -> Vec<(String, u64, u64)> {
    let log = PlayLog::read(root, &[]);
    assert!(!log.unread());
    log.games().iter().map(|p| (p.game.stem.clone(), p.secs, p.at)).collect()
}

fn line(stem: &str, secs: u64, at: u64) -> (String, u64, u64) {
    (stem.to_string(), secs, at)
}

#[test]
fn what_is_written_is_read_back_the_last_played_first() {
    let d = tmp_root();
    let name = "Pokémon - Édition Émeraude 12 34 (France) (Rev 1)";
    PlayLog::write(d.path(), &[], &[turn(gba("Zelda"), 0, Some(DAY))]).unwrap();
    PlayLog::write(d.path(), &[], &[turn(gba(name), 90, Some(DAY + 60))]).unwrap();
    let kept = PlayLog::write(d.path(), &[], &[turn(gba("Zelda"), 61, None)]).unwrap();
    assert_eq!(read(d.path()), [line("Zelda", 61, DAY), line(name, 90, DAY + 60)]);
    assert_eq!(kept, PlayLog::read(d.path(), &[]));
    assert_eq!(text(d.path()), format!("61 {DAY} gba/Zelda\n90 {} gba/{name}\n", DAY + 60));
}

#[test]
fn a_damaged_line_costs_only_itself() {
    let d = tmp_root();
    put(d.path(), "\u{feff}5 6 gba/Zelda\r\n12 gba/Half\n\nnothing\n1 2 xyz/Other\n9 9 gba/\ngba/12 34 Alone\n-4 1 gba/Less\n7 8 gb/Tetris");
    let want = [line("Zelda", 5, 6), line("12 34 Alone", 0, 0), line("Tetris", 7, 8)];
    assert_eq!(read(d.path()), want);
}

#[test]
fn a_file_that_does_not_read_is_never_written_over() {
    let d = tmp_root();
    std::fs::create_dir_all(d.path().join("Config/played.txt/kept")).unwrap();
    let log = PlayLog::read(d.path(), &[gba("Zelda")]);
    assert!(log.unread() && log.games().is_empty());
    assert!(PlayLog::write(d.path(), &[], &[turn(gba("Zelda"), 60, None)]).is_err());
    assert!(PlayLog::follow(d.path(), Platform::Gba, "Zelda", None).is_err());
    assert!(d.path().join("Config/played.txt/kept").exists());
}

/// Unlike a folder, the card would take a write over this one.
#[test]
fn a_file_past_its_bound_is_never_written_over() {
    let d = tmp_root();
    let long = "60 7 gba/Zelda\n".repeat(slot_store::LIST_MAX as usize / 15 + 1);
    put(d.path(), &long);
    assert!(PlayLog::read(d.path(), &[gba("Zelda")]).unread());
    assert!(PlayLog::write(d.path(), &[], &[turn(gba("Zelda"), 60, None)]).is_err());
    assert!(PlayLog::follow(d.path(), Platform::Gba, "Zelda", None).is_err());
    assert!(text(d.path()) == long, "written over");
}

#[test]
fn the_eleventh_game_is_still_known() {
    let d = tmp_root();
    for n in 0..30 {
        PlayLog::write(d.path(), &[], &[turn(gba(&format!("Game {n}")), 60, Some(DAY))]).unwrap();
    }
    let games = read(d.path());
    assert_eq!((games.len(), &games[0].0[..], &games[29].0[..]), (30, "Game 29", "Game 0"));
}

#[test]
fn the_recents_are_taken_once_when_there_is_no_file() {
    let d = tmp_root();
    let recents = [gba("Zelda"), game(Platform::Gb, "Tetris")];
    let log = PlayLog::read(d.path(), &recents);
    assert_eq!(log.games().len(), 2);
    assert!(!d.path().join("Config/played.txt").exists(), "reading wrote the file");
    PlayLog::write(d.path(), &recents, &[turn(gba("Metroid"), 0, Some(DAY))]).unwrap();
    let want = [line("Metroid", 0, DAY), line("Zelda", 0, 0), line("Tetris", 0, 0)];
    assert_eq!(read(d.path()), want);
    // Later recents are none of its business.
    PlayLog::write(d.path(), &[gba("Other")], &[turn(gba("Zelda"), 5, None)]).unwrap();
    assert_eq!(read(d.path()).len(), 3);
}

#[test]
fn the_same_name_on_two_consoles_is_two_games() {
    let d = tmp_root();
    for (platform, secs) in [(Platform::Gba, 60), (Platform::Snes, 120), (Platform::Gba, 1)] {
        PlayLog::write(d.path(), &[], &[turn(game(platform, "Aladdin"), secs, None)]).unwrap();
    }
    assert_eq!(text(d.path()), "61 0 gba/Aladdin\n120 0 snes/Aladdin\n");
}

#[test]
fn a_renamed_game_keeps_its_time_and_a_removed_one_goes() {
    let d = tmp_root();
    let lines = "10 1 gba/Zelda\n20 2 gb/Zelda\n30 3 gba/Metroid\n";
    put(d.path(), lines);
    PlayLog::follow(d.path(), Platform::Gba, "Zelda", Some("Link")).unwrap();
    assert_eq!(text(d.path()), "10 1 gba/Link\n20 2 gb/Zelda\n30 3 gba/Metroid\n");
    // Onto a name already there: one line, the longest time.
    PlayLog::follow(d.path(), Platform::Gba, "Metroid", Some("Link")).unwrap();
    assert_eq!(text(d.path()), "30 3 gba/Link\n20 2 gb/Zelda\n");
    PlayLog::follow(d.path(), Platform::Gb, "Zelda", None).unwrap();
    PlayLog::follow(d.path(), Platform::Gb, "Unknown", Some("X")).unwrap();
    assert_eq!(text(d.path()), "30 3 gba/Link\n");
}

#[test]
fn a_rename_makes_no_file() {
    let d = tmp_root();
    PlayLog::follow(d.path(), Platform::Gba, "Zelda", Some("Link")).unwrap();
    assert!(!d.path().join("Config/played.txt").exists());
}

#[test]
fn a_date_no_set_clock_gives_is_not_kept() {
    for wrong in [-5, 0, 86_400, 1_600_000_000, 9_999_999_999] {
        assert_eq!(play_date(wrong), 0, "{wrong}");
    }
    assert_eq!(play_date(DAY as i64), DAY);
}

/// The file of another card, as it is read there.
fn theirs(text: &str) -> PlayLog {
    let d = tmp_root();
    put(d.path(), text);
    PlayLog::read(d.path(), &[])
}

#[test]
fn two_cards_joined_lose_nothing_and_add_up_nothing() {
    let d = tmp_root();
    put(d.path(), "100 9 gba/Zelda\n50 5 gba/Wario\n7 3 gba/Mine\n");
    let other = theirs("40 8 gba/Wario\n300 6 gba/Theirs\n200 2 gba/Zelda\n");
    assert!(PlayLog::join(d.path(), &[], &other).unwrap());
    // The last date and the longest time of each, and the last played first.
    let want = "200 9 gba/Zelda\n50 8 gba/Wario\n300 6 gba/Theirs\n7 3 gba/Mine\n";
    assert_eq!(text(d.path()), want);
    assert!(!PlayLog::join(d.path(), &[], &other).unwrap());
    assert_eq!(text(d.path()), want);
}

#[test]
fn what_brings_nothing_does_not_write_the_file() {
    let d = tmp_root();
    let by_hand = "\u{feff}100 9 gba/Zelda\r\n\r\ngba/Wario";
    put(d.path(), by_hand);
    for nothing in ["", "100 9 gba/Zelda\n", "99 8 gba/Zelda\ngba/Wario\n"] {
        assert!(!PlayLog::join(d.path(), &[], &theirs(nothing)).unwrap(), "{nothing}");
        assert_eq!(text(d.path()), by_hand);
    }
}

#[test]
fn a_longer_time_alone_or_a_later_date_alone_is_taken() {
    for (other, want) in [("101 1 gba/Zelda\n", "101 9 gba/Zelda\n"), ("1 10 gba/Zelda\n", "100 10 gba/Zelda\n")] {
        let d = tmp_root();
        put(d.path(), "100 9 gba/Zelda\n");
        assert!(PlayLog::join(d.path(), &[], &theirs(other)).unwrap());
        assert_eq!(text(d.path()), want);
    }
}

/// A game played by a wrong clock was still played after those under it.
#[test]
fn a_game_without_a_date_stays_above_those_it_was_above() {
    let d = tmp_root();
    put(d.path(), "5 0 gba/Mine\n5 9 gba/Zelda\n5 0 gba/Old\n");
    let other = theirs("5 0 gba/Theirs\n5 7 gba/Wario\n5 0 gba/Older\n");
    assert!(PlayLog::join(d.path(), &[], &other).unwrap());
    let order: Vec<String> = read(d.path()).into_iter().map(|(stem, ..)| stem).collect();
    assert_eq!(order, ["Mine", "Zelda", "Theirs", "Wario", "Old", "Older"]);
}

#[test]
fn a_game_of_another_console_is_joined_apart() {
    let d = tmp_root();
    put(d.path(), "10 9 gba/Aladdin\n");
    assert!(PlayLog::join(d.path(), &[], &theirs("20 8 snes/Aladdin\n")).unwrap());
    assert_eq!(text(d.path()), "10 9 gba/Aladdin\n20 8 snes/Aladdin\n");
}

/// The first file of a card says what its recents did.
#[test]
fn a_card_without_a_file_keeps_its_recents_when_joined() {
    let d = tmp_root();
    let recents = [gba("Mine"), gba("Zelda")];
    assert!(PlayLog::join(d.path(), &recents, &theirs("20 8 gba/Zelda\n")).unwrap());
    assert_eq!(text(d.path()), "20 8 gba/Zelda\n0 0 gba/Mine\n");
}

#[test]
fn a_join_that_cannot_be_leaves_the_file() {
    let d = tmp_root();
    let other = theirs("20 8 gba/Theirs\n");
    // Past the bound: not read. Just under it: what is joined would not be read back.
    let line = "7 8 gba/Zelda\n";
    for lines in [slot_store::LIST_MAX as usize / line.len() + 1, 0] {
        let long = match lines {
            0 => format!("7 8 gba/{}\n", "z".repeat(slot_store::LIST_MAX as usize - 10)),
            n => line.repeat(n),
        };
        put(d.path(), &long);
        assert!(PlayLog::join(d.path(), &[], &other).is_err());
        assert!(text(d.path()) == long, "written over");
    }
}

/// How long a write takes with 3 000 games: `cargo test -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, not a check"]
fn how_long_three_thousand_games_take() {
    let d = tmp_root();
    let lines: String = (0..3_000)
        .map(|n| format!("{} {DAY} gba/A Game With a Name of Usual Length {n} (Europe) (En,Fr,De)\n", n * 60))
        .collect();
    put(d.path(), lines);
    let mut took: Vec<f64> = (0..200)
        .map(|n| {
            let one = [turn(gba(&format!("A Game With a Name of Usual Length {n} (Europe) (En,Fr,De)")), 60, None)];
            let began = std::time::Instant::now();
            PlayLog::write(d.path(), &[], &one).unwrap();
            began.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    took.sort_by(f64::total_cmp);
    println!("write: median {:.1} ms, 95 % {:.1} ms, worst {:.1} ms", took[100], took[190], took[199]);
}
