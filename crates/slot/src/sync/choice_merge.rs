//! Two consoles' notes of a game, statuses, hidden games or play time, made one. Nothing here touches the card.
//!
//! `base` is what both held at the last sync, `None` when that is not known: then no line of
//! either goes. A file one console has not got says nothing: it may never have had it.

use super::files::merge_lines;
use slot_store::PlayLog;
use std::collections::{HashMap, HashSet};

/// Notes: what either wrote stays, what either took away goes. A note changed on both is there
/// twice, once as each left it. Those that come go on top, as a new note does.
pub fn notes(base: Option<&str>, mine: Option<&str>, theirs: Option<&str>) -> String {
    let (mine, theirs) = match one_side(base, mine, theirs) {
        Ok(text) => return text.to_string(),
        Err(both) => both,
    };
    if base.is_none() {
        // One text has all of the other: nothing to add to it, nor to its shape.
        if let Some(all) = [(mine, theirs), (theirs, mine)].into_iter().find(|(a, b)| holds(a, b)) {
            return all.0.to_string();
        }
    }
    let base = base.unwrap_or("");
    let [in_b, in_m, in_t] =
        [base, mine, theirs].map(|text| text.lines().map(bare).collect::<HashSet<&str>>());
    let new = theirs
        .lines()
        .map(bare)
        .filter(|l| !l.is_empty() && !in_m.contains(l) && !in_b.contains(l));
    let mut out: String = new.flat_map(|l| [l, "\n"]).collect();
    let stays = |l: &&str| {
        let l = bare(l);
        l.is_empty() || !in_b.contains(l) || in_t.contains(l)
    };
    let mine = mine.trim_start_matches('\u{feff}');
    out.extend(mine.split_inclusive('\n').filter(stays));
    out
}

/// Statuses, `word console/name` a line: one a game. Given on both since, the one of the file
/// written last stays.
// ponytail: the date is the file's, not the line's; one a line if the wrong one ever wins.
pub fn statuses(
    base: Option<&str>,
    mine: Option<&str>,
    theirs: Option<&str>,
    theirs_newer: bool,
) -> String {
    let (mine, theirs) = match one_side(base, mine, theirs) {
        Ok(text) => return text.to_string(),
        Err(both) => both,
    };
    let text = merge_lines(base, Some(mine), Some(theirs));
    let there: HashSet<&str> = text.lines().collect();
    let winner = if theirs_newer { theirs } else { mine };
    let won: HashMap<&str, &str> = winner
        .lines()
        .map(bare)
        .filter(|l| there.contains(l))
        .filter_map(|l| Some((game(l)?, l)))
        .collect();
    text.lines()
        .filter(|l| game(l).and_then(|g| won.get(g)).is_none_or(|w| w == l))
        .flat_map(|l| [l, "\n"])
        .collect()
}

/// Hidden games and shelves, one a line: as Favorites, but a file missing shows nothing again.
/// In the order the console writes them: the next one hidden moves no line.
pub fn hidden(base: Option<&str>, mine: Option<&str>, theirs: Option<&str>) -> String {
    let (mine, theirs) = match one_side(base, mine, theirs) {
        Ok(text) => return text.to_string(),
        Err(both) => both,
    };
    let text = merge_lines(base, Some(mine), Some(theirs));
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines.sort_unstable();
    lines.concat()
}

/// What was played, by the rule of a moving bag: of a game on both, the longest time and the last
/// date. Mine as it is when they bring nothing.
// ponytail: a game played on two consoles between two syncs counts the longest time only, never
// both added; one counter a console if that ever bothers.
pub fn played(mine: Option<&str>, theirs: Option<&str>) -> String {
    let mine = mine.unwrap_or("");
    let theirs = PlayLog::parse(theirs.unwrap_or("").as_bytes()).believable();
    let joined = PlayLog::parse(mine.as_bytes()).joined(&theirs);
    joined.map_or_else(|| mine.to_string(), |log| log.text())
}

/// Whether what was played says more than `there` to a console that has it.
pub fn played_more(now: &str, there: Option<&str>) -> bool {
    let there = PlayLog::parse(there.unwrap_or("").as_bytes());
    there.joined(&PlayLog::parse(now.as_bytes()).believable()).is_some()
}

/// The text when only one side has something to say, or both texts.
fn one_side<'a>(
    base: Option<&str>,
    mine: Option<&'a str>,
    theirs: Option<&'a str>,
) -> Result<&'a str, (&'a str, &'a str)> {
    match (mine, theirs) {
        (None, None) => Ok(""),
        (Some(one), None) | (None, Some(one)) => Ok(one),
        (Some(mine), Some(theirs)) if mine == theirs || base == Some(theirs) => Ok(mine),
        (Some(mine), Some(theirs)) if base == Some(mine) => Ok(theirs),
        (Some(mine), Some(theirs)) => Err((mine, theirs)),
    }
}

/// Whether `text` has every line of `had`, those that come back and the empty ones included, in
/// the same order.
pub fn holds(text: &str, had: &str) -> bool {
    let mut lines = text.lines().map(bare);
    had.lines().map(bare).all(|l| lines.any(|there| there == l))
}

fn bare(line: &str) -> &str {
    line.trim_start_matches('\u{feff}').trim()
}

fn game(line: &str) -> Option<&str> {
    line.split_once(' ').map(|(_, game)| game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_notes_of_one_game_are_both_kept() {
        assert_eq!(notes(None, Some("mine\n"), Some("theirs\n")), "theirs\nmine\n");
        // The same note, changed on both.
        let got = notes(Some("key\n"), Some("key: left\n"), Some("key: right\n"));
        assert_eq!(got, "key: right\nkey: left\n");
        // Changed on one, taken away on the other.
        assert_eq!(notes(Some("a\nb\n"), Some("a2\nb\n"), Some("b\n")), "a2\nb\n");
    }

    #[test]
    fn a_note_taken_away_goes_and_a_file_missing_takes_nothing() {
        let base = Some("a\nb\n");
        assert_eq!(notes(base, Some("a\nb\n"), Some("b\n")), "b\n");
        assert_eq!(notes(base, Some("a\nb\nc\n"), Some("b\n")), "b\nc\n");
        assert_eq!(notes(base, Some("a\nb\n"), None), "a\nb\n");
        assert_eq!(notes(base, None, Some("a\nb\n")), "a\nb\n");
        assert_eq!(notes(None, Some("a\n"), Some("")), "a\n");
    }

    #[test]
    fn what_was_written_on_a_computer_keeps_its_shape() {
        let mine = "\u{feff}one\r\n\r\n---\r\ntwo\r\n---";
        assert_eq!(notes(None, Some(mine), Some("new\n")), "new\none\r\n\r\n---\r\ntwo\r\n---");
        // Unchanged there: not a byte moves.
        assert_eq!(notes(Some("x\n"), Some(mine), Some("x\n")), mine);
    }

    #[test]
    fn a_text_holds_another_line_for_line() {
        assert!(holds("new\r\na\n\nb\na\n", "\u{feff}a\n\nb\na"));
        for less in ["a\nb\n", "a\na\n", "b\na\na\n", ""] {
            assert!(!holds(less, "a\nb\na\n"), "{less:?}");
        }
    }

    #[test]
    fn what_is_hidden_is_shown_again_only_when_a_console_said_so() {
        let agreed = "game=gba/A\nshelf=gb\n";
        let base = Some(agreed);
        // A shown here, C hidden there.
        let got = hidden(base, Some("shelf=gb\n"), Some("game=gba/A\ngame=gba/C\nshelf=gb\n"));
        assert_eq!(got, "game=gba/C\nshelf=gb\n");
        // Never synced: all of both.
        assert_eq!(hidden(None, Some("shelf=gb\n"), Some("game=gba/A\n")), "game=gba/A\nshelf=gb\n");
        assert_eq!(hidden(base, None, base), agreed);
        assert_eq!(hidden(base, Some(""), base), "");
    }

    #[test]
    fn play_time_is_the_longest_of_the_two_and_what_nobody_played_is_not_heard() {
        let (day, later) = (1_790_000_000, 1_790_000_900);
        let mine = format!("100 {day} gba/A\n");
        let theirs = format!("40 {later} gba/A\n70 0 gb/B\n");
        let got = played(Some(&mine), Some(&theirs));
        assert_eq!(got, format!("100 {later} gba/A\n70 0 gb/B\n"));
        assert!(played_more(&got, Some(&theirs)) && !played_more(&got, Some(&got)));
        for bad in ["18446744073709551615 0 gba/A\n", "1 99999999999 gba/A\n", "1 4000000000 gba/A\n", "-5 0 gba/A\n", "../x\n"] {
            assert_eq!(played(Some(&mine), Some(bad)), mine, "{bad:?}");
            assert!(!played_more(bad, Some(&mine)), "{bad:?}");
        }
    }

    #[test]
    fn a_game_has_one_status() {
        let base = Some("try gba/A\ntry gba/B\n");
        let (mine, theirs) = ("try gba/B\nplaying gba/A\n", "try gba/B\nhold gba/A\n");
        let both = |newer| statuses(base, Some(mine), Some(theirs), newer);
        assert_eq!(both(false), "try gba/B\nplaying gba/A\n");
        assert_eq!(both(true), "try gba/B\nhold gba/A\n");
        // Changed on one only, whichever file is newer; taken off here, given there.
        for newer in [false, true] {
            let got = statuses(base, Some("try gba/B\nhold gba/A\n"), Some("try gba/A\ntry gba/B\ntry gb/C\n"), newer);
            assert_eq!(got, "try gba/B\nhold gba/A\ntry gb/C\n");
            let got = statuses(base, Some("try gba/B\n"), Some("try gba/B\nhold gba/A\n"), newer);
            assert_eq!(got, "try gba/B\nhold gba/A\n");
            assert_eq!(statuses(base, Some("try gba/A\n"), None, newer), "try gba/A\n");
        }
        // A word or a line of a newer slot passes as it is.
        let got = statuses(None, Some("later gba/A x\nodd\n"), Some("try gb/C\n"), true);
        assert_eq!(got, "later gba/A x\nodd\ntry gb/C\n");
    }
}
