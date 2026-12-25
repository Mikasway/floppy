//! Automatic series collections: the series a game belongs to (Zelda, Final Fantasy,
//! Mario...) worked out from its file name, and its release year from a table built off
//! libretro-database, so a series can be listed in release order.
//!
//! Both tables are embedded text files (`data/series.txt`, `data/years.txt`), read once on
//! first use; a malformed line is skipped, never fatal.
//!
//! Normalisation, shared word for word with `tools/series/build_years.py` (the years table
//! is keyed on it, so both must agree):
//! 1. Unicode NFD; combining marks U+0300..U+036F dropped ("Pokémon" -> "Pokemon").
//! 2. Anything inside ( ) or [ ] dropped (region, revision, disc, dump tags).
//! 3. `&` read as the word "and"; every other character that is not an ASCII letter or
//!    digit is a word break; letters lowercased.
//! 4. The word "the" dropped ("Legend of Zelda, The - ..." = "The Legend of Zelda ...").
//! 5. Roman numerals i..xx except x read as numbers ("vii" -> "7"); "x" stays a letter
//!    (Mega Man X).
//! 6. A trailing "disc N" / "disk N" / "cd N" dropped.
//!
//! The year key is these words joined with nothing between them, so "Megaman - Battle
//! Network" and "Mega Man Battle Network" share a key; only two numbers in a row keep a
//! `-` between them, so "Final Fantasy I+II" ("finalfantasy1-2") is not "Final Fantasy XII"
//! ("finalfantasy12").

use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

const SERIES_TABLE: &str = include_str!("../data/series.txt");
const YEARS_TABLE: &str = include_str!("../data/years.txt");

/// Plausible release years; anything else in the table is ignored.
const YEAR_MIN: u16 = 1970;
const YEAR_MAX: u16 = 2030;

/// A game of a series: its position in the list given to [`group_series`] and its release
/// year when the table knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeriesGame {
    pub index: usize,
    pub year: Option<u16>,
}

/// A series with at least two games, in release order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Series {
    pub name: &'static str,
    pub games: Vec<SeriesGame>,
}

struct Keyword {
    words: Vec<String>,
    anchored: bool,
    /// A `!` keyword: a title it matches is never in this series.
    negative: bool,
}

struct SeriesRule {
    name: &'static str,
    keywords: Vec<Keyword>,
}

pub(crate) fn roman(word: &str) -> Option<&'static str> {
    Some(match word {
        "i" => "1",
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "xi" => "11",
        "xii" => "12",
        "xiii" => "13",
        "xiv" => "14",
        "xv" => "15",
        "xvi" => "16",
        "xvii" => "17",
        "xviii" => "18",
        "xix" => "19",
        "xx" => "20",
        _ => return None,
    })
}

/// The words of a title before its numbers are read (steps 1 to 4 of the module comment).
pub(crate) fn plain_words(title: &str) -> Vec<String> {
    let mut plain = String::with_capacity(title.len());
    let mut depth = 0u32;
    for c in title.nfd() {
        match c {
            '(' | '[' => {
                depth += 1;
                plain.push(' ');
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                plain.push(' ');
            }
            _ if depth > 0 => {}
            '\u{300}'..='\u{36f}' => {}
            '&' => plain.push_str(" and "),
            c if c.is_ascii_alphanumeric() => plain.push(c.to_ascii_lowercase()),
            _ => plain.push(' '),
        }
    }
    plain
        .split(' ')
        .filter(|w| !w.is_empty() && *w != "the")
        .map(str::to_string)
        .collect()
}

/// The normalised words of a title (see the module comment).
pub(crate) fn title_words(title: &str) -> Vec<String> {
    let mut words = plain_words(title);
    for w in &mut words {
        if let Some(number) = roman(w) {
            *w = number.to_string();
        }
    }
    let n = words.len();
    if n >= 2
        && matches!(words[n - 2].as_str(), "disc" | "disk" | "cd")
        && words[n - 1].bytes().all(|b| b.is_ascii_digit())
    {
        words.truncate(n - 2);
    }
    words
}

fn join_key(words: &[String]) -> String {
    let numeric = |w: &str| w.bytes().all(|b| b.is_ascii_digit());
    let mut key = String::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 && numeric(&words[i - 1]) && numeric(w) {
            key.push('-');
        }
        key.push_str(w);
    }
    key
}

/// The key a title is looked up by in the years table: its normalised words run together.
/// "Legend of Zelda, The - Link's Awakening (France)" gives "legendofzeldalinksawakening".
pub fn game_key(title: &str) -> String {
    join_key(&title_words(title))
}

fn parse_series(text: &'static str) -> Vec<SeriesRule> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, keys)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let keywords: Vec<Keyword> = keys
            .split(';')
            .filter_map(|k| {
                let k = k.trim();
                let (negative, k) = match k.strip_prefix('!') {
                    Some(rest) => (true, rest),
                    None => (false, k),
                };
                let (anchored, k) = match k.strip_prefix('^') {
                    Some(rest) => (true, rest),
                    None => (false, k),
                };
                let words = title_words(k);
                (!words.is_empty()).then_some(Keyword {
                    words,
                    anchored,
                    negative,
                })
            })
            .collect();
        if name.is_empty() || keywords.iter().all(|k| k.negative) {
            continue;
        }
        out.push(SeriesRule { name, keywords });
    }
    out
}

fn series_rules() -> &'static [SeriesRule] {
    static RULES: OnceLock<Vec<SeriesRule>> = OnceLock::new();
    RULES.get_or_init(|| parse_series(SERIES_TABLE))
}

fn keyword_matches(words: &[String], k: &Keyword) -> bool {
    if k.anchored {
        return words.starts_with(&k.words);
    }
    words
        .windows(k.words.len())
        .any(|w| w == k.words.as_slice())
}

fn series_of_words(words: &[String]) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for rule in series_rules() {
        let excluded = rule
            .keywords
            .iter()
            .any(|k| k.negative && keyword_matches(words, k));
        if excluded {
            continue;
        }
        for k in rule.keywords.iter().filter(|k| !k.negative) {
            if keyword_matches(words, k) && best.is_none_or(|(len, _)| k.words.len() > len) {
                best = Some((k.words.len(), rule.name));
            }
        }
    }
    best.map(|(_, name)| name)
}

/// The series a title belongs to, matched on whole words: "Zelda II - The Adventure of
/// Link (Europe)" is in "The Legend of Zelda", "Marionette" is in no Mario series.
pub fn series_of(title: &str) -> Option<&'static str> {
    series_of_words(&title_words(title))
}

type YearTable = HashMap<&'static str, HashMap<&'static str, u16>>;

fn parse_years(text: &'static str) -> YearTable {
    let mut out: YearTable = HashMap::new();
    let mut console: Option<&'static str> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            console = (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric()))
                .then_some(name);
            continue;
        }
        let Some(console) = console else { continue };
        let Some((key, year)) = line.split_once(' ') else {
            continue;
        };
        let Ok(year) = year.trim().parse::<u16>() else {
            continue;
        };
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !(YEAR_MIN..=YEAR_MAX).contains(&year)
        {
            continue;
        }
        let years = out.entry(console).or_default();
        let kept = years.entry(key).or_insert(year);
        *kept = (*kept).min(year);
    }
    out
}

fn years() -> &'static YearTable {
    static YEARS: OnceLock<YearTable> = OnceLock::new();
    YEARS.get_or_init(|| parse_years(YEARS_TABLE))
}

fn year_by_key(console: &str, key: &str) -> Option<u16> {
    let console = console.to_ascii_uppercase();
    let lookup = |c: &str| years().get(c).and_then(|t| t.get(key)).copied();
    lookup(&console).or_else(|| match console.as_str() {
        // A Game Boy game is often kept with the Color ones, and the other way round.
        "GB" => lookup("GBC"),
        "GBC" => lookup("GB"),
        _ => None,
    })
}

/// The release year of a game, by console folder name ("GB", "PS1", "NEOGEO", as
/// [`crate::Platform::dir_name`] gives) and title. Only games of a known series are in the
/// table; None when it does not know the game.
pub fn release_year(console: &str, title: &str) -> Option<u16> {
    year_by_key(console, &game_key(title))
}

fn is_extra_disc_name(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    ["(disc ", "(disk ", "(cd ", "[disc ", "[disk "]
        .iter()
        .any(|t| lower.contains(t))
}

/// Tag words of a dump that should not stand for its game when a regular one is there.
const DEMOTED_TAGS: [&str; 12] = [
    "demo",
    "kiosk",
    "beta",
    "proto",
    "prototype",
    "sample",
    "preview",
    "debug",
    "pirate",
    "trial",
    "promo",
    "unl",
];

/// A demo, beta, prototype or unlicensed dump, by the words of its ( ) and [ ] tags.
fn is_demoted_name(stem: &str) -> bool {
    let mut tags = String::new();
    let mut depth = 0u32;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth > 0 => tags.push(c.to_ascii_lowercase()),
            _ => {}
        }
        if depth == 0 {
            tags.push(' ');
        }
    }
    tags.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| DEMOTED_TAGS.contains(&w))
}

/// Game Boy and Game Boy Color folders hold the same games: one family for counting.
fn console_family(console: &str) -> String {
    match console.to_ascii_uppercase().as_str() {
        "GBC" => "GB".to_string(),
        c => c.to_string(),
    }
}

struct Member<'a> {
    console: String,
    family: String,
    key: String,
    index: usize,
    stem: &'a str,
    /// Demoted (demo, unlicensed...) first, then extra disc: false sorts first.
    rank: (bool, bool),
}

/// The series with at least two games among `games` (console folder name, title without
/// extension), sorted by name. Each series lists its games by release year, then title;
/// games of unknown year come last. The discs of one game (its .m3u and "(Disc N)" files,
/// the same game in two regions, or in both the GB and GBC folders) count once: a regular
/// dump before a demo, beta or unlicensed one, then the .m3u or the first file.
pub fn group_series<'a, I>(games: I) -> Vec<Series>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut by_series: HashMap<&'static str, Vec<Member<'a>>> = HashMap::new();
    for (index, (console, stem)) in games.into_iter().enumerate() {
        let words = title_words(stem);
        let Some(name) = series_of_words(&words) else {
            continue;
        };
        let member = Member {
            console: console.to_ascii_uppercase(),
            family: console_family(console),
            key: join_key(&words),
            index,
            stem,
            rank: (is_demoted_name(stem), is_extra_disc_name(stem)),
        };
        let members = by_series.entry(name).or_default();
        match members
            .iter_mut()
            .find(|m| m.family == member.family && m.key == member.key)
        {
            Some(kept) => {
                if (member.rank, member.stem) < (kept.rank, kept.stem) {
                    *kept = member;
                }
            }
            None => members.push(member),
        }
    }

    let mut out: Vec<Series> = by_series
        .into_iter()
        .filter(|(_, members)| members.len() >= 2)
        .map(|(name, members)| {
            let mut games: Vec<(Option<u16>, (u8, String), SeriesGame)> = members
                .into_iter()
                .map(|m| {
                    let year = year_by_key(&m.console, &m.key);
                    let game = SeriesGame {
                        index: m.index,
                        year,
                    };
                    (year, crate::sort_key(m.stem), game)
                })
                .collect();
            games.sort_by(|a, b| {
                let year = |y: Option<u16>| y.unwrap_or(u16::MAX);
                (year(a.0), &a.1, a.2.index).cmp(&(year(b.0), &b.1, b.2.index))
            });
            Series {
                name,
                games: games.into_iter().map(|(_, _, g)| g).collect(),
            }
        })
        .collect();
    out.sort_by_cached_key(|s| (title_words(s.name).join(" "), s.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_series_lines_are_skipped() {
        let rules = parse_series(
            "# comment\n\nno equals sign\n = nameless\nEmpty =\nOnly the = the; ;\n\
             Only not = !zelda\nZelda = zelda; ^hyrule; !^zelda no\n",
        );
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].name, "Zelda");
        assert_eq!(rules[0].keywords.len(), 3);
        assert!(rules[0].keywords[1].anchored);
        assert!(rules[0].keywords[2].anchored && rules[0].keywords[2].negative);
    }

    #[test]
    fn malformed_year_lines_are_skipped() {
        let years = parse_years(
            "orphan 1990\n[GB]\nok 1991\nnoyear\nbad abc\nold 1800\nfuture 2999\n\
             Upper 1992\nok 1989\nff1-2 1990\n[bad section]\nlost 1993\n[NES]\nnes 1985\n",
        );
        assert_eq!(years["GB"].len(), 2);
        assert_eq!(years["GB"]["ff1-2"], 1990);
        assert_eq!(years["GB"]["ok"], 1989);
        assert_eq!(years["NES"]["nes"], 1985);
        assert!(years.values().all(|t| !t.contains_key("lost")));
    }

    #[test]
    fn the_embedded_tables_load() {
        assert!(series_rules().len() >= 75);
        assert!(years().contains_key("PS1"));
    }
}
