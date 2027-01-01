// From Slot. for the TrimUI Brick (github.com/LordNordyx/slot-brick, GPL-3.0).
//! Matching ROM file names against No-Intro names, as libretro writes them (the
//! characters `&*/:`<>?\|"` replaced by `_`), for Cart Art's label lookup. ROMs on a card
//! are often named differently, so this matches on a normalised title and then picks the
//! best region and release.

use unicode_normalization::UnicodeNormalization;

/// A name as libretro stores it on disk.
pub fn libretro_name(name: &str) -> String {
    name.chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

/// The title with tags, punctuation, accents, case and "the" removed:
/// "Legend of Zelda, The - Link's Awakening DX (USA, Europe) (SGB Enhanced)"
/// and "the_legend_of_zelda_links_awakening_dx" both give "legendofzeldalinksawakeningdx".
pub fn title_key(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    let mut depth = 0u32;
    for c in name.nfd() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '&' if depth == 0 => plain.push_str(" and "),
            '\'' | '’' => {}
            c if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("the"))
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Every comma-separated tag inside ( ) and [ ].
fn tags(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for c in name.chars() {
        match (c, &mut cur) {
            ('(' | '[', _) => cur = Some(String::new()),
            (')' | ']', Some(t)) => {
                out.extend(
                    t.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
                cur = None;
            }
            (c, Some(t)) => t.push(c),
            _ => {}
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Region {
    Usa,
    World,
    Europe,
    Japan,
    Germany,
    France,
    Spain,
    Italy,
}

fn regions(name: &str) -> Vec<Region> {
    let mut out = Vec::new();
    for tag in tags(name) {
        match tag.as_str() {
            "USA" => out.push(Region::Usa),
            "World" => out.push(Region::World),
            "Europe" | "EU" => out.push(Region::Europe),
            "Japan" => out.push(Region::Japan),
            "Germany" => out.push(Region::Germany),
            "France" => out.push(Region::France),
            "Spain" => out.push(Region::Spain),
            "Italy" => out.push(Region::Italy),
            // GoodTools: (U), (E), (J), (G), (UE), (JU) ...
            t if !t.is_empty() && t.len() <= 3 && t.chars().all(|c| "UEJWGFSI".contains(c)) => {
                for c in t.chars() {
                    out.push(match c {
                        'U' => Region::Usa,
                        'E' => Region::Europe,
                        'J' => Region::Japan,
                        'G' => Region::Germany,
                        'F' => Region::France,
                        'S' => Region::Spain,
                        'I' => Region::Italy,
                        _ => Region::World,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

const UNWANTED: [&str; 9] = [
    "Beta",
    "Proto",
    "Demo",
    "Sample",
    "Kiosk",
    "Pirate",
    "Unl",
    "Hack",
    "Aftermarket",
];
/// Re-releases: fine, but the original cartridge is preferred.
const REISSUE: [&str; 4] = ["Virtual Console", "Switch Online", "Alternate", "Promo"];

/// `asked`: the ROM's own tags. A ROM tagged (Hack) or (Beta) wants one of those.
fn score(candidate: &str, wanted: &[Region], asked: &[String]) -> i32 {
    let tags = tags(candidate);
    let mut score = 0;
    let unwanted = |t: &String| {
        UNWANTED
            .iter()
            .any(|u| t.starts_with(u) && !asked.iter().any(|a| a.starts_with(u)))
    };
    if tags.iter().any(unwanted) {
        score -= 100;
    }
    if tags.iter().any(|t| REISSUE.contains(&t.as_str())) {
        score -= 5;
    }
    let have = regions(candidate);
    if !wanted.is_empty() && have.iter().any(|r| wanted.contains(r)) {
        score += 50;
    }
    score += have
        .iter()
        .map(|r| match r {
            Region::Usa => 30,
            Region::World => 25,
            Region::Europe => 20,
            Region::Japan => 10,
            Region::Germany | Region::France | Region::Spain | Region::Italy => 15,
        })
        .max()
        .unwrap_or(0);
    score - tags.len() as i32
}

/// Below this many characters a title prefix is too vague to trust ("zelda").
const PREFIX_MIN: usize = 8;

/// The libretro name for a ROM named `stem`, if any of `names` is a good match.
pub fn best_match<'a>(stem: &str, names: &'a [String]) -> Option<&'a str> {
    same_title_match(stem, names).or_else(|| matching(stem, names, true))
}

/// Every picture that may stand for a ROM named `stem`, the best first: its own name, then the same
/// title of the same region, of a region that shares a language, of any other.
pub fn cover_names<'a>(stem: &str, names: &'a [String]) -> Vec<&'a str> {
    let Some(best) = best_match(stem, names) else {
        return Vec::new();
    };
    let (wanted, spoken, asked) = (regions(stem), languages(stem), tags(stem));
    let unwanted = |name: &str| {
        let odd = |t: &String| UNWANTED.iter().any(|u| t.starts_with(u) && !asked.iter().any(|a| a.starts_with(u)));
        tags(name).iter().any(odd)
    };
    let (key, exact) = (loose_key(best), libretro_name(stem));
    let rank = |name: &str| {
        let near = match () {
            _ if regions(name).iter().any(|r| wanted.contains(r)) => 0,
            _ if languages(name).iter().any(|l| spoken.contains(l)) => 1,
            _ => 2,
        };
        (!name.eq_ignore_ascii_case(&exact), near, -score(name, &wanted, &asked))
    };
    let mut same: Vec<&str> = names.iter().map(String::as_str).filter(|n| loose_key(n) == key && !unwanted(n)).collect();
    same.sort_by_key(|name| (rank(name), name.len(), *name));
    same
}

/// The languages a name gives, else those its regions are sold in.
fn languages(name: &str) -> Vec<String> {
    let two = |t: &String| t.len() == 2 && t.chars().all(char::is_alphabetic) && t.ends_with(|c: char| c.is_lowercase());
    let given: Vec<String> = tags(name).into_iter().filter(two).collect();
    if !given.is_empty() {
        return given;
    }
    let sold = |region: Region| -> &[&str] {
        match region {
            Region::Usa | Region::World => &["En"],
            Region::Europe => &["En", "Fr", "De", "Es", "It"],
            Region::Japan => &["Ja"],
            Region::Germany => &["De"],
            Region::France => &["Fr"],
            Region::Spain => &["Es"],
            Region::Italy => &["It"],
        }
    };
    regions(name).into_iter().flat_map(sold).map(|l| l.to_string()).collect()
}

/// As best_match, but only a name with the very same title: never a longer one that begins
/// with it. For lists full of hacks and homebrew ("Super Metroid Legacy"), where a game
/// missing from the list must not take a look-alike's place.
pub fn same_title_match<'a>(stem: &str, names: &'a [String]) -> Option<&'a str> {
    matching(stem, names, false).or_else(|| match_alternate_title(stem, names))
}

fn match_alternate_title<'a>(stem: &str, names: &'a [String]) -> Option<&'a str> {
    const TITLES: &[&[&str]] = &[
        &["Antarctic Adventure", "Kekkyoku Nankyoku Daibouken"],
        &["Contra", "Probotector"],
        &[
            "Contra III - The Alien Wars",
            "Super Probotector - Alien Rebels",
        ],
        &["EarthBound", "Mother 2", "Mother 2 - Gyiyg no Gyakushuu"],
        &[
            "Kirby Super Star",
            "Kirby's Fun Pak",
            "Hoshi no Kirby Super Deluxe",
        ],
        &["Star Fox", "Starwing"],
        &[
            "Zelda no Densetsu - Kamigami no Triforce",
            "Legend of Zelda - A Link to the Past",
        ],
    ];
    let key = loose_key(stem);
    let titles = TITLES
        .iter()
        .find(|titles| titles.iter().any(|title| loose_key(title) == key))?;
    let wanted = regions(stem);
    let asked = tags(stem);
    names
        .iter()
        .filter(|name| {
            let candidate = loose_key(name);
            titles.iter().any(|title| loose_key(title) == candidate)
                && !tags(name)
                    .iter()
                    .chain(&asked)
                    .any(|tag| UNWANTED.iter().any(|kind| tag.starts_with(kind)))
        })
        .max_by_key(|name| score(name, &wanted, &asked))
        .map(String::as_str)
}

fn matching<'a>(stem: &str, names: &'a [String], longer: bool) -> Option<&'a str> {
    let exact = libretro_name(stem);
    if let Some(n) = names.iter().find(|n| n.eq_ignore_ascii_case(&exact)) {
        return Some(n);
    }
    let key = title_key(stem);
    if key.is_empty() {
        return None;
    }
    let wanted = regions(stem);
    let asked = tags(stem);
    let pick = |pool: Vec<&'a String>| {
        pool.into_iter()
            .max_by(|a, b| {
                score(a, &wanted, &asked)
                    .cmp(&score(b, &wanted, &asked))
                    .then(b.len().cmp(&a.len()))
                    .then(b.cmp(a))
            })
            .map(String::as_str)
    };
    // A ROM that says it is a hack only gets art made for a hack, never the original's.
    let is_hack = |tags: &[String]| tags.iter().any(|t| t.starts_with("Hack"));
    let hack = is_hack(&asked);
    let keyed: Vec<(&String, String)> = names
        .iter()
        .filter(|n| !hack || is_hack(&tags(n)))
        .map(|n| (n, title_key(n)))
        .collect();
    let same: Vec<&String> = keyed
        .iter()
        .filter(|(_, k)| *k == key)
        .map(|(n, _)| *n)
        .collect();
    if !same.is_empty() {
        return pick(same);
    }
    let loose = loose_key(stem);
    if loose.is_empty() {
        return None;
    }
    let mut closest = usize::MAX;
    let mut closest_title = String::new();
    let mut candidates = Vec::new();
    let mut ambiguous = false;
    for (name, _) in keyed {
        let candidate = loose_key(name);
        let Some(extra) = candidate.len().checked_sub(loose.len()) else {
            continue;
        };
        let matches = if extra == 0 {
            candidate == loose
        } else {
            longer
                && loose.len() >= PREFIX_MIN
                && (candidate.starts_with(&loose) || candidate.ends_with(&loose))
        };
        if !matches {
            continue;
        }
        if extra < closest {
            closest = extra;
            closest_title = candidate.clone();
            candidates.clear();
            ambiguous = false;
        }
        if extra == closest {
            ambiguous |= closest_title != candidate;
            candidates.push(name);
        }
    }
    if ambiguous {
        None
    } else {
        pick(candidates)
    }
}

// Adapted from Slot for Android's LooseNames.kt (GPL-3.0).
fn loose_key(name: &str) -> String {
    let base = name.split(['(', '[']).next().unwrap_or(name);
    let plain: String = base
        .nfkd()
        .filter(|&c| !unicode_normalization::char::is_combining_mark(c) && c != '\'' && c != '’')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let mut words: Vec<_> = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && *w != "the" && *w != "and")
        .collect();
    let article = |w: &&str| {
        matches!(
            *w,
            "a" | "an" | "le" | "la" | "les" | "der" | "die" | "das" | "el" | "il"
        )
    };
    if words.len() > 1 && words.first().is_some_and(article) {
        words.remove(0);
    }
    if words.len() > 1 && words.last().is_some_and(article) {
        words.pop();
    }
    words
        .into_iter()
        .map(|word| match word {
            "ii" => "2",
            "iii" => "3",
            "iv" => "4",
            "v" => "5",
            "vi" => "6",
            "vii" => "7",
            "viii" => "8",
            "ix" => "9",
            _ => word,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eu_prefers_the_european_box_over_the_us_one() {
        for (stem, title, suffix) in [
            ("Croc - Legend of The Gobbos (EU)", "Croc - Legend of the Gobbos", ""),
            ("Diablo (EU)", "Diablo", " (En,Fr,De,Sv)"),
        ] {
            let names = ["USA", "Europe"].map(|region| format!("{title} ({region}){suffix}"));
            assert_eq!(cover_names(stem, &names)[0], names[1]);
        }
    }

    #[test]
    fn a_missing_cover_is_looked_for_in_the_same_language_before_the_others() {
        let names = [
            "Croc (Japan)",
            "Croc (USA)",
            "Croc (USA) (Demo)",
            "Croc (Germany)",
            "Croc (Europe) (En,Fr)",
            "Croc 2 (France)",
        ]
        .map(str::to_string);
        assert_eq!(
            cover_names("Croc (France)", &names),
            ["Croc (Europe) (En,Fr)", "Croc (USA)", "Croc (Germany)", "Croc (Japan)"]
        );
        assert_eq!(cover_names("Croc (Japan)", &names)[0], "Croc (Japan)");
        assert_eq!(cover_names("Croc (Europe)", &names)[..2], ["Croc (Europe) (En,Fr)", "Croc (USA)"]);
        assert!(cover_names("Gex (France)", &names).is_empty());
    }

    #[test]
    fn loose_names_keep_region_and_reject_ambiguous_titles() {
        let names = [
            "Final Fantasy VII (USA)",
            "Final Fantasy VII (Europe)",
            "Final Fantasy VIII (USA)",
        ]
        .map(str::to_string);
        assert_eq!(
            best_match("Final Fantasy 7 (E)", &names),
            Some(names[1].as_str())
        );
        assert_eq!(best_match("Final Fantasy", &names), None);
        assert_eq!(best_match("Final Fantasy 7 (Hack)", &names), None);
        assert_eq!(
            same_title_match("Final Fantasy 8", &names),
            Some(names[2].as_str())
        );
        assert_eq!(
            same_title_match("Starwing (Europe)", &["Star Fox (USA)".into()]),
            Some("Star Fox (USA)")
        );
        assert_eq!(best_match("Mega Man 10", &["Mega Man X".into()]), None);
    }
}
