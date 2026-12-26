mod common;

use common::tmp_root;
use slot_store::{
    order, read_slot_state, write_slot_state, Arrivals, Cart, PlayLog, Platform, Recent, ShelfSort, SlotState, Turn,
};

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}").into(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn log(turns: &[(&str, u64, u64)]) -> PlayLog {
    let mut log = PlayLog::default();
    for &(stem, secs, at) in turns {
        let game = Recent { platform: Platform::Gba, stem: stem.into() };
        log.add(&Turn { game, secs, at: Some(at) });
    }
    log
}

fn sorted(stems: &[&str], sort: ShelfSort, log: &PlayLog) -> (Vec<String>, usize) {
    let carts: Vec<Cart> = stems.iter().map(|s| cart(Platform::Gba, s)).collect();
    let (order, played) = order(&carts, sort, log, &Arrivals::default());
    (order.into_iter().map(|i| carts[i].stem.clone()).collect(), played)
}

const GAMES: [&str; 5] = ["Zelda", "1943", "metroid", "Advance Wars", "Fusion"];
const BY_NAME: [&str; 5] = ["1943", "Advance Wars", "Fusion", "metroid", "Zelda"];

#[test]
fn by_name_nothing_played_counts() {
    let played = log(&[("Zelda", 500, 1), ("Fusion", 100, 2)]);
    assert_eq!(sorted(&GAMES, ShelfSort::Name, &played), (BY_NAME.map(String::from).to_vec(), 0));
}

#[test]
fn with_nothing_played_every_order_is_by_name() {
    for sort in ShelfSort::ALL {
        let got = sorted(&GAMES, sort, &PlayLog::default());
        assert_eq!(got, (BY_NAME.map(String::from).to_vec(), 0), "{sort:?}");
    }
}

#[test]
fn the_last_played_comes_first_whatever_the_clock_said() {
    // Fusion was started last, by a clock gone back to 1970.
    let played = log(&[("Zelda", 5, 1_766_700_000), ("metroid", 900, 1_766_800_000), ("Fusion", 0, 0)]);
    let want = ["Fusion", "metroid", "Zelda", "1943", "Advance Wars"].map(String::from).to_vec();
    assert_eq!(sorted(&GAMES, ShelfSort::LastPlayed, &played), (want, 3));
}

#[test]
fn the_longest_played_comes_first_and_a_tie_goes_by_name() {
    let played = log(&[("Fusion", 60, 1), ("Advance Wars", 60, 2), ("Zelda", 3_600, 3), ("1943", 0, 4)]);
    // 1943 was started and no time is known: it stays among those by name.
    let want = ["Zelda", "Advance Wars", "Fusion", "1943", "metroid"].map(String::from).to_vec();
    assert_eq!(sorted(&GAMES, ShelfSort::PlayTime, &played), (want, 3));
}

#[test]
fn a_game_of_another_console_takes_nothing_from_its_namesake() {
    let carts = [cart(Platform::Snes, "Aladdin"), cart(Platform::Gba, "Aladdin")];
    let (order, played) = order(&carts, ShelfSort::LastPlayed, &log(&[("Aladdin", 5, 1)]), &Arrivals::default());
    assert_eq!((order, played), (vec![1, 0], 1));
}

#[test]
fn the_last_to_come_goes_first_and_those_already_there_by_name() {
    let d = tmp_root();
    let lines = "0 gba/Fusion\n1766700000 gba/metroid\ngba/Zelda\ngba/Advance Wars\ngba/1943\n";
    std::fs::write(d.path().join("Config/added.txt"), lines).unwrap();
    let carts: Vec<Cart> = GAMES.iter().map(|s| cart(Platform::Gba, s)).collect();
    let added = Arrivals::note(d.path(), &carts, 5);
    let (order, new) = order(&carts, ShelfSort::Added, &log(&[("Zelda", 5, 1)]), &added);
    let got: Vec<&str> = order.into_iter().map(|i| carts[i].stem.as_str()).collect();
    assert_eq!((got, new), (vec!["Fusion", "metroid", "1943", "Advance Wars", "Zelda"], 2));
}

#[test]
fn the_choice_survives_a_restart_and_by_name_is_not_written() {
    let d = tmp_root();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let text = || std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    for sort in ShelfSort::ALL {
        let state = SlotState { shelf_sort: sort, ..SlotState::default() };
        write_slot_state(d.path(), &state).unwrap();
        assert_eq!(read_slot_state(d.path()).shelf_sort, sort);
        assert_eq!(text().contains("shelf_sort"), sort != ShelfSort::Name);
    }
    std::fs::write(d.path().join("Config/slot.state"), text().replace("=added", "=sideways")).unwrap();
    assert_eq!(read_slot_state(d.path()).shelf_sort, ShelfSort::Name);
}

#[test]
fn left_and_right_go_round_the_four() {
    for (from, to) in [(0, 1), (1, 2), (2, 3), (3, 0)].map(|(a, b)| (ShelfSort::ALL[a], ShelfSort::ALL[b])) {
        assert_eq!((from.step(true), to.step(false)), (to, from));
    }
}
