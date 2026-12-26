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

/// What is known of a game that was played.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Habit {
    pub secs: u64,
    /// The console's own time when it was last started; none when the clock was wrong then.
    pub at: Option<i64>,
}

/// `now` is the console's own time, none when its clock is not set. Nothing by name.
pub fn habit_line(sort: ShelfSort, habit: Option<Habit>, now: Option<i64>) -> Option<String> {
    let line = match (sort, habit) {
        (ShelfSort::Name, _) => return None,
        (_, None) => "No play recorded".to_string(),
        (ShelfSort::LastPlayed, Some(habit)) => return Some(last_played(habit.at, now)),
        (ShelfSort::PlayTime, Some(habit)) => play_time(habit.secs),
    };
    Some(tr(&line).into_owned())
}

fn last_played(at: Option<i64>, now: Option<i64>) -> String {
    let day = |secs: i64| secs.div_euclid(DAY);
    let (at, now) = match (at.map(day), now.map(day)) {
        // A day still to come: the clock was set back since.
        (Some(at), Some(now)) if at <= now => (at, now),
        _ => return tr("Already played").into_owned(),
    };
    match now - at {
        0 => tr("Played today").into_owned(),
        1 => tr("Played yesterday").into_owned(),
        _ => played_on(at, civil_from_days(now).0),
    }
}

fn played_on(day: i64, this_year: i64) -> String {
    let (year, month, day) = civil_from_days(day);
    let month = month as usize - 1;
    let year = (year != this_year).then_some(year);
    match lang() {
        Lang::En => {
            let year = year.map_or(String::new(), |y| format!(", {y}"));
            format!("Played {} {day}{year}", MONTHS[month])
        }
        Lang::Fr => {
            let first = if day == 1 { "er" } else { "" };
            let year = year.map_or(String::new(), |y| format!(" {y}"));
            format!("Joué le {day}{first} {}{year}", MONTHS_FR[month])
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
