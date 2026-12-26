//! The words under the title: why a game is where it is. On its own: the language is the process's.

use std::sync::{Mutex, PoisonError};

use slot::habit_line::{habit_line, Habit};
use slot_store::{days_from_civil, ShelfSort};
use slot_ui::i18n::{set_lang, Lang};

const HOUR: i64 = 3600;

fn said(lang: Lang, sort: ShelfSort, habit: Option<Habit>, now: Option<i64>) -> Option<String> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    std::env::remove_var("SLOT_LANG");
    set_lang(lang);
    habit_line(sort, habit, now)
}

fn time(y: i64, m: i64, d: i64, h: i64) -> i64 {
    days_from_civil(y, m, d) * 24 * HOUR + h * HOUR
}

/// Last played at `at`, seen at `now`: in English, then in French.
fn last(at: Option<i64>, now: Option<i64>) -> [String; 2] {
    let habit = Some(Habit { secs: 4000, at });
    [Lang::En, Lang::Fr].map(|l| said(l, ShelfSort::LastPlayed, habit, now).unwrap_or_default())
}

fn long(secs: u64) -> [String; 2] {
    let habit = Some(Habit { secs, at: Some(time(2026, 8, 10, 9)) });
    let now = Some(time(2026, 8, 12, 9));
    [Lang::En, Lang::Fr].map(|l| said(l, ShelfSort::PlayTime, habit, now).unwrap_or_default())
}

#[test]
fn by_name_it_says_nothing() {
    let habit = Some(Habit { secs: 4000, at: Some(time(2026, 8, 12, 9)) });
    let now = Some(time(2026, 8, 12, 21));
    for habit in [None, habit] {
        assert_eq!(said(Lang::En, ShelfSort::Name, habit, now), None);
    }
}

#[test]
fn today_and_yesterday_go_by_midnight_not_by_hours() {
    let now = time(2026, 8, 12, 1);
    assert_eq!(last(Some(now), Some(now)), ["Played today", "Joué aujourd'hui"]);
    assert_eq!(last(Some(time(2026, 8, 12, 0)), Some(now)), ["Played today", "Joué aujourd'hui"]);
    // Two hours ago, and nearly two days ago.
    assert_eq!(last(Some(time(2026, 8, 11, 23)), Some(now)), ["Played yesterday", "Joué hier"]);
    let late = time(2026, 8, 12, 23);
    assert_eq!(last(Some(time(2026, 8, 11, 0)), Some(late)), ["Played yesterday", "Joué hier"]);
    // The day before is a date.
    assert_eq!(last(Some(time(2026, 8, 10, 23)), Some(now)), ["Played August 10", "Joué le 10 août"]);
}

#[test]
fn yesterday_may_be_last_year() {
    let now = time(2027, 1, 1, 8);
    assert_eq!(last(Some(time(2026, 12, 31, 20)), Some(now)), ["Played yesterday", "Joué hier"]);
}

#[test]
fn another_year_is_said() {
    let now = Some(time(2027, 1, 20, 8));
    assert_eq!(last(Some(time(2027, 1, 1, 8)), now), ["Played January 1", "Joué le 1er janvier"]);
    let far = ["Played December 30, 2026", "Joué le 30 décembre 2026"];
    assert_eq!(last(Some(time(2026, 12, 30, 8)), now), far);
}

#[test]
fn a_wrong_clock_never_gives_a_date() {
    let now = time(2026, 8, 12, 9);
    let known = ["Already played", "Déjà joué"];
    // Not set then; not set now; set back since.
    assert_eq!(last(None, Some(now)), known);
    assert_eq!(last(Some(now), None), known);
    assert_eq!(last(Some(time(2026, 8, 13, 0)), Some(now)), known);
}

#[test]
fn a_game_nothing_is_known_of_says_so() {
    for sort in [ShelfSort::LastPlayed, ShelfSort::PlayTime] {
        let now = Some(time(2026, 8, 12, 9));
        assert_eq!(said(Lang::En, sort, None, now).as_deref(), Some("No play recorded"));
        assert_eq!(said(Lang::Fr, sort, None, now).as_deref(), Some("Aucune partie notée"));
    }
}

/// Come at `at`, seen at `now`: in English, then in French.
fn added(at: Option<i64>, now: Option<i64>) -> [String; 2] {
    let habit = Some(Habit { secs: 0, at });
    [Lang::En, Lang::Fr].map(|l| said(l, ShelfSort::Added, habit, now).unwrap_or_default())
}

#[test]
fn the_day_a_game_came_is_said_like_the_day_it_was_played() {
    let now = Some(time(2026, 8, 12, 1));
    assert_eq!(added(now, now), ["Added today", "Ajouté aujourd'hui"]);
    assert_eq!(added(Some(time(2026, 8, 11, 23)), now), ["Added yesterday", "Ajouté hier"]);
    assert_eq!(added(Some(time(2026, 8, 10, 9)), now), ["Added August 10", "Ajouté le 10 août"]);
    let year = ["Added December 1, 2025", "Ajouté le 1er décembre 2025"];
    assert_eq!(added(Some(time(2025, 12, 1, 9)), now), year);
}

#[test]
fn without_a_right_clock_the_day_a_game_came_is_not_known() {
    let now = time(2026, 8, 12, 9);
    let unknown = ["Added, date unknown", "Ajouté, date inconnue"];
    for (at, now) in [(None, Some(now)), (Some(now), None), (Some(now + 24 * HOUR), Some(now))] {
        assert_eq!(added(at, now), unknown);
    }
}

#[test]
fn a_game_that_was_there_before_the_list_says_so() {
    let now = Some(time(2026, 8, 12, 9));
    assert_eq!(said(Lang::En, ShelfSort::Added, None, now).as_deref(), Some("Already on the card"));
    assert_eq!(said(Lang::Fr, ShelfSort::Added, None, now).as_deref(), Some("Déjà sur la carte"));
}

#[test]
fn the_time_played_is_in_minutes_then_in_hours() {
    // Played before slot counted: it cannot say how long.
    assert_eq!(long(0), ["Already played", "Déjà joué"]);
    let short = ["Less than a minute played", "Moins d'une minute de jeu"];
    assert_eq!(long(1), short);
    assert_eq!(long(59), short);
    assert_eq!(long(60), ["1 min played", "1 min de jeu"]);
    assert_eq!(long(59 * 60 + 59), ["59 min played", "59 min de jeu"]);
    assert_eq!(long(3600), ["1 h played", "1 h de jeu"]);
    assert_eq!(long(3600 + 5 * 60), ["1 h 05 played", "1 h 05 de jeu"]);
    assert_eq!(long(12 * 3600 + 40 * 60 + 30), ["12 h 40 played", "12 h 40 de jeu"]);
    assert_eq!(long(100 * 3600), ["100 h played", "100 h de jeu"]);
    assert_eq!(long(1234 * 3600 + 60), ["1234 h 01 played", "1234 h 01 de jeu"]);
}

#[test]
fn the_clock_changes_nothing_to_the_time_played() {
    let habit = Some(Habit { secs: 120, at: None });
    let line = said(Lang::En, ShelfSort::PlayTime, habit, None);
    assert_eq!(line.as_deref(), Some("2 min played"));
}
