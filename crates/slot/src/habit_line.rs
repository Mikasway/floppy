//! Why a game is where it is on its shelf, in a few words under its title.

use slot_store::{civil_from_days, ShelfSort};
use slot_ui::i18n::{lang, tr, Lang};

const DAY: i64 = 86_400;

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

const MONTHS_FR: [&str; 12] = [
    "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre",
    "octobre", "novembre", "décembre",
];

/// What is known of a game that was played, or of one that came since slot keeps the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Habit {
    pub secs: u64,
    /// The console's own time when it was last started, or when it came; none when the clock was
    /// wrong then.
    pub at: Option<i64>,
}

/// `now` is the console's own time, none when its clock is not set. Nothing by name.
pub fn habit_line(sort: ShelfSort, habit: Option<Habit>, now: Option<i64>) -> Option<String> {
    let line = match (sort, habit) {
        (ShelfSort::Name, _) => return None,
        (ShelfSort::Added, None) => "Already on the card".to_string(),
        (ShelfSort::Added, Some(habit)) => return Some(dated(&ADDED, habit.at, now)),
        (_, None) => "No play recorded".to_string(),
        (ShelfSort::LastPlayed, Some(habit)) => return Some(dated(&PLAYED, habit.at, now)),
        (ShelfSort::PlayTime, Some(habit)) => play_time(habit.secs),
    };
    Some(tr(&line).into_owned())
}

/// The words of a day: not known, today, yesterday, then before a date in English and in French.
struct Words {
    unknown: &'static str,
    today: &'static str,
    yesterday: &'static str,
    on: [&'static str; 2],
}

const PLAYED: Words = Words {
    unknown: "Already played",
    today: "Played today",
    yesterday: "Played yesterday",
    on: ["Played", "Joué le"],
};

const ADDED: Words = Words {
    unknown: "Added, date unknown",
    today: "Added today",
    yesterday: "Added yesterday",
    on: ["Added", "Ajouté le"],
};

fn dated(words: &Words, at: Option<i64>, now: Option<i64>) -> String {
    let day = |secs: i64| secs.div_euclid(DAY);
    let (at, now) = match (at.map(day), now.map(day)) {
        // A day still to come: the clock was set back since.
        (Some(at), Some(now)) if at <= now => (at, now),
        _ => return tr(words.unknown).into_owned(),
    };
    match now - at {
        0 => tr(words.today).into_owned(),
        1 => tr(words.yesterday).into_owned(),
        _ => on_day(words.on, at, civil_from_days(now).0),
    }
}

fn on_day([en, fr]: [&str; 2], day: i64, this_year: i64) -> String {
    let (year, month, day) = civil_from_days(day);
    let month = month as usize - 1;
    let year = (year != this_year).then_some(year);
    match lang() {
        Lang::En => {
            let year = year.map_or(String::new(), |y| format!(", {y}"));
            format!("{en} {} {day}{year}", MONTHS[month])
        }
        Lang::Fr => {
            let first = if day == 1 { "er" } else { "" };
            let year = year.map_or(String::new(), |y| format!(" {y}"));
            format!("{fr} {day}{first} {}{year}", MONTHS_FR[month])
        }
    }
}

fn play_time(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60) {
        // Played before slot counted.
        _ if secs == 0 => "Already played".to_string(),
        (0, 0) => "Less than a minute played".to_string(),
        (0, min) => format!("{min} min played"),
        (hours, 0) => format!("{hours} h played"),
        (hours, min) => format!("{hours} h {min:02} played"),
    }
}
