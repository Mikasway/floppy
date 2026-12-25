//! Finding games by the words of their title, across every console.
//!
//! Titles and the typed text go through the words the series are told by (see `series`):
//! accents, capitals, punctuation, tags and "the" do not count, and "VII" is "7". The typed
//! words come in any order, each the start of a word of the title or of a run of them: "yoshis"
//! is "Yoshi's", "megaman" is "Mega Man". A run keeps the title's order, or "superman" would
//! find every Super game with a man in it.

use std::collections::HashSet;

use crate::series::{all_words, roman};

/// A shorter text is not looked for as the start of a run in a title's middle.
const RUN_MIN: usize = 3;
/// How many typed words may be one of the title's ("mega man" for "Megaman").
const JOINED_MAX: usize = 3;
/// How many typed letters, each alone, may be one of the title's: "s.t.a.l.k.e.r.".
const INITIALS_MAX: usize = 8;
/// The Roman numbers a title's words are read by: X is left a letter.
const ROMANS: [&str; 19] = [
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "xi", "xii", "xiii", "xiv", "xv",
    "xvi", "xvii", "xviii", "xix", "xx",
];

struct Word {
    text: String,
    /// A number's other writing: "7" for "vii", "vii" for "7".
    other: Option<&'static str>,
    roman: bool,
    /// One of a name's initials: the I of "V.I.P." is no number.
    initial: bool,
}

impl Word {
    fn new(text: String) -> Word {
        let figures = roman(&text);
        Word {
            other: figures.or_else(|| ROMANS.into_iter().find(|r| roman(r) == Some(&text))),
            roman: figures.is_some(),
            initial: false,
            text,
        }
    }

    /// A run may leave it out.
    fn small(&self) -> bool {
        matches!(self.text.as_str(), "the" | "and")
    }

    fn number(&self) -> bool {
        self.roman || self.text.bytes().all(|b| b.is_ascii_digit())
    }

    fn one_letter(&self) -> bool {
        self.text.len() == 1 && self.text.as_bytes()[0].is_ascii_alphabetic()
    }
}

/// Letters in a row are a name's initials once one of them is in no number: "V.I.P.", but
/// not "I+V".
fn mark_initials(words: &mut [Word]) {
    for row in words.chunk_by_mut(|a, b| a.one_letter() && b.one_letter()) {
        let named = row.iter().any(|w| w.one_letter() && !w.roman);
        row.iter_mut().for_each(|w| w.initial = named);
    }
}

pub struct Index {
    titles: Vec<Vec<Word>>,
}

impl Index {
    pub fn new<'a>(titles: impl IntoIterator<Item = &'a str>) -> Index {
        let words = |title| {
            let mut words: Vec<Word> = all_words(title).into_iter().map(Word::new).collect();
            mark_initials(&mut words);
            words
        };
        Index {
            titles: titles.into_iter().map(words).collect(),
        }
    }

    /// The places of the titles `text` finds: those that start with it, then those that hold
    /// its words. Within each, the order the titles were given in.
    pub fn find(&self, text: &str) -> Vec<usize> {
        let mut typed = all_words(text);
        typed.retain(|w| w != "the");
        if typed.is_empty() {
            return Vec::new();
        }
        let whole = typed.concat();
        let joined: Vec<Vec<String>> = (0..typed.len())
            .map(|at| {
                let letters = typed[at..].iter().take_while(|w| w.len() == 1).count();
                let most = letters.clamp(JOINED_MAX, INITIALS_MAX).min(typed.len() - at);
                (1..=most).map(|n| typed[at..at + n].concat()).collect()
            })
            .collect();
        let (mut starts, mut holds) = (Vec::new(), Vec::new());
        for (at, title) in self.titles.iter().enumerate() {
            if starts_with(title, &whole) {
                starts.push(at);
            } else if holds_run(title, &whole) || holds_words(title, &joined) {
                holds.push(at);
            }
        }
        starts.append(&mut holds);
        starts
    }
}

fn starts_with(title: &[Word], text: &str) -> bool {
    let first = title.iter().position(|w| w.text != "the");
    first.is_some_and(|at| {
        let from = |text: &str| runs(&title[at..], text, Run::default(), true, &mut Tried::new());
        from(text) || without_the(title, text).is_some_and(from)
    })
}

/// Whether some words of `title` in a row, or one alone, start with `text`.
fn holds_run(title: &[Word], text: &str) -> bool {
    let from_any = |text: &str| {
        let mut tried = Tried::new();
        (0..title.len())
            .filter(|&at| title[at].text != "the")
            .any(|at| runs(&title[at..], text, Run::default(), text.len() >= RUN_MIN, &mut tried))
    };
    from_any(text) || without_the(title, text).is_some_and(from_any)
}

/// "thelegend" for "Legend of Zelda, The". What follows, when short, must be whole words of
/// the title, first in it or after its article: "thecat", but not "theme" for "The Metroid".
fn without_the<'a>(title: &[Word], text: &'a str) -> Option<&'a str> {
    let rest = text.strip_prefix("the")?;
    let mut after = (1..title.len()).filter(|&at| title[at - 1].text == "the");
    let known = match rest.len() {
        0..RUN_MIN => after.any(|at| are_words(&title[at..], rest)),
        RUN_MIN => {
            let first = title.iter().any(|w| w.text == "the") && are_words(title, rest);
            first || after.any(|at| are_words(&title[at..], rest))
        }
        _ => title.iter().any(|w| w.text == "the"),
    };
    known.then_some(rest)
}

/// Whether `text` is the first words, whole and run together.
fn are_words(words: &[Word], text: &str) -> bool {
    let mut left = text;
    for word in words {
        match left.strip_prefix(&*word.text) {
            Some("") => return true,
            Some(rest) => left = rest,
            None => return false,
        }
    }
    false
}

/// Whether every typed word is in `title`, alone or joined to those after it.
fn holds_words(title: &[Word], joined: &[Vec<String>]) -> bool {
    let mut held = vec![false; joined.len() + 1];
    held[joined.len()] = true;
    for at in (0..joined.len()).rev() {
        held[at] = (joined[at].iter().enumerate())
            .any(|(more, text)| held[at + more + 1] && holds_run(title, text));
    }
    held[0]
}

/// The number a run's last word was, and how it was read.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Number {
    #[default]
    None,
    Initial,
    Letters,
    Figures,
    /// Not the way it is written.
    Other,
}

impl Number {
    fn of(word: &Word, form: &str) -> Number {
        match word {
            _ if !word.number() => Number::None,
            _ if form != word.text => Number::Other,
            Word { initial: true, .. } => Number::Initial,
            Word { roman: true, .. } => Number::Letters,
            _ => Number::Figures,
        }
    }

    /// Whether the two run together are another number: "I & II" is neither "12" nor "iii",
    /// but the "vi" of "V.I.P." and the "i5" of "M.I.5" are none.
    fn blurs(self, next: Number) -> bool {
        use Number::{Figures, Initial, Letters, None};
        !matches!(
            (self, next),
            (None, _) | (_, None) | (Initial, Initial)
                | (Initial | Letters, Figures) | (Figures, Initial | Letters)
        )
    }
}

/// What a run has read so far.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Run {
    /// None, one, or two for more.
    words: u8,
    /// It has a word of two letters or more, the converted numbers left out.
    real: bool,
    /// A figure of the title was read from Roman letters.
    converted: bool,
    number: Number,
    /// The last word was X, which with letters after it would be another number.
    x: bool,
}

impl Run {
    /// Letters are read as a figure in a word of their own or beside a real word: "manvii",
    /// but not "mix" for "M 9".
    fn sound(self) -> bool {
        !self.converted || self.words == 1 || self.real
    }
}

/// The small words a run came to in vain: words left, letters left, and what it had read.
/// Each can be read or left out, so a title full of them is only walked in a bounded time if
/// no such place is gone through twice.
type Tried = HashSet<(usize, usize, Run)>;

/// Whether `words`, run together from the first one, start with `text`. `cut`: a run of
/// several words may stop inside the last.
fn runs(words: &[Word], text: &str, run: Run, cut: bool, tried: &mut Tried) -> bool {
    #[cfg(test)]
    tests::STEPS.set(tests::STEPS.get() + 1);
    let Some((word, more)) = words.split_first() else {
        return false;
    };
    if run.words > 0 && word.small() {
        if !tried.insert((words.len(), text.len(), run)) {
            return false;
        }
        if runs(more, text, run, cut, tried) {
            return true;
        }
    }
    let mut read = |form: &str, converted: bool| {
        let number = Number::of(word, form);
        if run.number.blurs(number) {
            return false;
        }
        let now = Run {
            words: (run.words + 1).min(2),
            real: run.real || !converted && form.len().min(text.len()) >= 2,
            converted: run.converted || converted,
            number,
            x: word.text == "x",
        };
        // A number in letters is read whole: "vi" is not the start of "vii".
        let letters = word.roman != (Some(form) == word.other);
        match text.strip_prefix(form) {
            Some("") => now.sound(),
            Some(rest) => runs(more, rest, now, cut, tried),
            None => {
                let part = !(letters && word.other.is_some()) && form.starts_with(text);
                part && now.sound() && (cut || now.words == 1)
            }
        }
    };
    read(&word.text, false)
        || (word.other).is_some_and(|form| (!run.x || word.roman) && read(form, !word.roman))
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many words were read.
        pub static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn found<'a>(titles: &[&'a str], text: &str) -> Vec<&'a str> {
        let index = Index::new(titles.iter().copied());
        index.find(text).into_iter().map(|i| titles[i]).collect()
    }

    #[test]
    fn a_title_that_starts_with_the_text_comes_first() {
        let titles = [
            "Dr. Mario (World)",
            "Mario Kart",
            "Super Mario World",
            "Marionette",
        ];
        assert_eq!(
            found(&titles, "mario"),
            [
                "Mario Kart",
                "Marionette",
                "Dr. Mario (World)",
                "Super Mario World"
            ]
        );
    }

    #[test]
    fn words_are_found_in_any_order_by_their_start() {
        let zelda = "Legend of Zelda, The - A Link to the Past (France)";
        let titles = [zelda, "Zelda II - The Adventure of Link", "Links Golf"];
        assert_eq!(found(&titles, "zelda past"), [zelda]);
        assert_eq!(found(&titles, "past zelda"), [zelda]);
        assert_eq!(found(&titles, "li zel"), [zelda, titles[1]]);
    }

    #[test]
    fn accents_capitals_punctuation_and_the_do_not_count() {
        let titles = [
            "Pokémon - Version Émeraude",
            "The Legend of Zelda",
            "Mr. Do!",
            "Q & A",
        ];
        for text in ["pokemon", "POKÉMON", "emeraude"] {
            assert_eq!(found(&titles, text), [titles[0]], "{text}");
        }
        for text in ["the legend", "legend of the zelda"] {
            assert_eq!(found(&titles, text), [titles[1]], "{text}");
        }
        assert_eq!(found(&titles, "mr do"), [titles[2]]);
        assert_eq!(found(&titles, "q and a"), [titles[3]]);
    }

    #[test]
    fn a_roman_number_is_its_figure_and_still_the_start_of_a_word() {
        let titles = [
            "Final Fantasy VII",
            "Final Fantasy VI",
            "Viewpoint",
            "Mega Man 7",
        ];
        assert_eq!(found(&titles, "final fantasy 7"), [titles[0]]);
        assert_eq!(found(&titles, "final fantasy vii"), [titles[0]]);
        assert_eq!(found(&titles, "mega man vii"), [titles[3]]);
        assert_eq!(found(&titles, "vi"), [titles[2], titles[1]]);
    }

    #[test]
    fn words_typed_without_their_space_are_found() {
        let titles = [
            "Mega Man X",
            "Legend of Zelda, The - Link's Awakening",
            "Super Mario Kart",
        ];
        assert_eq!(found(&titles, "megaman"), [titles[0]]);
        assert_eq!(found(&titles, "megamanx"), [titles[0]]);
        assert_eq!(found(&titles, "link awakening"), [titles[1]]);
        assert_eq!(found(&titles, "linksawak"), [titles[1]]);
        assert_eq!(found(&titles, "mariokart"), [titles[2]]);
    }

    #[test]
    fn the_middle_of_a_word_finds_nothing() {
        assert!(found(&["Super Mario World"], "ario").is_empty());
        assert!(found(&["Super Mario World"], "mario golf").is_empty());
    }

    #[test]
    fn nothing_to_look_for_finds_nothing() {
        for text in ["", "   ", "the", "The the", "-!?", "()", "(usa)"] {
            assert!(
                found(&["The The", "Mario", "- !"], text).is_empty(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_title_of_no_latin_letter_is_left_alone() {
        assert!(found(&["ゼルダの伝説", ""], "zelda").is_empty());
    }

    #[test]
    fn five_thousand_titles_are_all_looked_at() {
        let titles: Vec<String> = (0..5_000)
            .map(|i| format!("Game {i} - Part of Many"))
            .collect();
        let index = Index::new(titles.iter().map(String::as_str));
        assert_eq!(index.find("many").len(), 5_000);
        assert_eq!(index.find("game 4999"), [4_999]);
    }

    /// The seven of the first review, then the same ways of typing met elsewhere.
    #[test]
    fn a_title_is_found_however_its_words_are_run_together() {
        for (title, texts) in [
            ("Mega Man 7", &["megaman vii", "megamanvii", "vii megaman"][..]),
            ("R-Type III - The Third Lightning", &["rtype iii", "rtype 3", "rtypeiii", "rtype3"]),
            ("Street Fighter II", &["streetfighterii", "streetfighter2", "ii streetfighter"]),
            ("V-Rally 3", &["vrally", "vrally3", "vrallyiii", "3 vrally"]),
            ("Super Mario World 2 - Yoshi's Island", &["mario yoshis", "yoshisisland", "yoshi's"]),
            ("Kirby's Dream Land", &["kirbys land", "land kirbys", "kirbysdream"]),
            ("Mega Man Battle Network", &["megaman network", "network megaman"]),
            ("Yoshis Island", &["yoshi's island", "island yoshi's"]),
            ("Megaman Battle", &["mega man battle", "battle mega man"]),
            ("Legend of Zelda, The - A Link to the Past", &["linktothepast", "thelegend", "linktopast"]),
            ("Sonic & Knuckles", &["sonicknuckles", "sonicandknuckles", "knuckles sonic"]),
            ("Disney's Aladdin", &["disneys", "aladdin disneys"]),
            ("Ys I & II", &["ys 1 2", "ii ysi"]),
            ("Mega Man X 4", &["megaman x4", "x4", "4 megamanx"]),
        ] {
            for text in texts {
                assert_eq!(found(&[title], text), [title], "{text}");
            }
        }
    }

    const TITLES: [&str; 43] = [
        "Mega Man 7", "Mega Man X", "Mega Man Battle Network 3 - Blue Version",
        "R-Type III - The Third Lightning", "Street Fighter II' Turbo - Hyper Fighting",
        "V-Rally 3", "Super Mario World 2 - Yoshi's Island", "Kirby's Dream Land 2",
        "Legend of Zelda, The - A Link to the Past", "Legend of Zelda, The - Link's Awakening DX",
        "Zelda II - The Adventure of Link", "Final Fantasy VI", "Final Fantasy XII",
        "Dragon Quest III - Soshite Densetsu e...", "Castlevania III - Dracula's Curse",
        "Donkey Kong Country 2 - Diddy's Kong Quest", "Pok\u{e9}mon - Version \u{c9}meraude",
        "Sonic & Knuckles", "Sonic the Hedgehog 3", "Phantasy Star IV", "Ys III - Wanderers from Ys",
        "F-Zero - GP Legend", "Dr. Mario", "Q*bert", "Pac-Man", "Mr. Do!",
        "Tony Hawk's Pro Skater 2", "Disney's Aladdin", "Rock n' Roll Racing", "NBA Jam 99",
        "Teenage Mutant Ninja Turtles IV - Turtles in Time", "Contra III - The Alien Wars",
        "Ninja Gaiden Shadow", "Tom Clancy's Rainbow Six", "1942", "T.M.N.T.", "L'Entra\u{ee}neur",
        "Shin Megami Tensei II", "Harry Potter and the Sorcerer's Stone", "Metal Slug 5",
        "King of Fighters '98, The - The Slugfest", "Crash Bandicoot 2 - Cortex Strikes Back", "Tekken 3",
    ];

    /// A title's words as a player types them: no accent, no apostrophe, no "the", and its
    /// numbers as `figures` or as letters.
    fn typed(title: &str, figures: bool) -> Vec<String> {
        const NUMBERS: [(&str, &str); 9] = [
            ("i", "1"), ("ii", "2"), ("iii", "3"), ("iv", "4"), ("v", "5"), ("vi", "6"),
            ("vii", "7"), ("viii", "8"), ("xii", "12"),
        ];
        let plain = title.replace('\'', "").replace(['\u{e9}', '\u{c9}'], "e");
        let plain = plain.replace('\u{ee}', "i").to_lowercase();
        plain
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty() && *w != "the")
            .map(|w| match NUMBERS.iter().find(|n| n.0 == w || n.1 == w) {
                Some(n) if figures => n.1.to_string(),
                Some(n) => n.0.to_string(),
                None => w.to_string(),
            })
            .collect()
    }

    #[test]
    fn real_titles_are_found_in_any_order_in_pairs_and_by_either_number() {
        let mut lost = Vec::new();
        let mut asked = 0;
        for title in TITLES {
            let index = Index::new(TITLES);
            for figures in [true, false] {
                let words = typed(title, figures);
                for first in [1, 2] {
                    let (head, tail) = words.split_at(first.min(words.len()));
                    let pairs: Vec<String> = std::iter::once(head.concat())
                        .chain(tail.chunks(2).map(|p| p.concat()))
                        .collect();
                    for groups in [&words, &pairs] {
                        for turn in 0..groups.len() {
                            let mut order = groups.clone();
                            order.rotate_left(turn);
                            for back in [false, true] {
                                if back {
                                    order.reverse();
                                }
                                let text = order.join(" ");
                                asked += 1;
                                if !index.find(&text).iter().any(|&at| TITLES[at] == title) {
                                    lost.push(format!("{title}: {text}"));
                                }
                            }
                        }
                    }
                }
                if index.find(&words.concat()).is_empty() {
                    lost.push(format!("{title}: {}", words.concat()));
                }
            }
        }
        assert!(asked > 500, "{asked}");
        assert!(lost.is_empty(), "{} lost:\n{}", lost.len(), lost.join("\n"));
    }

    #[test]
    fn what_is_no_answer_stays_out() {
        for (text, titles) in [
            // X is the letter, and a number is read in a word of its own or beside real words.
            ("x", &["Final Fantasy 10", "Tekken 3"][..]),
            ("mix", &["Mega Man IX", "M 9", "Mega Man 9"]),
            ("dive", &["D 4 Elements", "Mega Man IV", "D IV"]),
            ("xiv", &["Mega Man X 4"]),
            ("final fantasy xii", &["Final Fantasy X-2"]),
            ("the", &["The The", "Legend of Zelda, The", "Theme Park"]),
            ("theme", &["Legend of Zelda, The - Metroid"]),
            // Two numbers in a row are not one.
            ("final fantasy 12", &["Final Fantasy I+II"]),
            ("final fantasy iii", &["Final Fantasy I+II"]),
            // Six is not the start of 64, nor VI the start of VII.
            ("mario vi", &["Mario 64", "Mario VII"]),
            // Run together, words keep the title's order.
            ("superman", &["Mega Man Super", "Super Mega Man"]),
            ("ario", &["Mario"]),
        ] {
            assert!(found(titles, text).is_empty(), "{text}: {:?}", found(titles, text));
        }
    }

    #[test]
    fn a_title_in_initials_is_found_whatever_letters_they_are() {
        let mut lost = Vec::new();
        for (title, texts) in [
            ("V.I.P.", &["vip", "v.i.p.", "v i p", "vi p"][..]),
            ("L.I.V.E. Racer", &["live", "liveracer", "racer live", "l.i.v.e."]),
            ("E.V.I.L. 2", &["evil", "evil2", "evil ii", "2 evil"]),
            ("Agent of M.I.5", &["mi5", "agent mi5", "m.i.5"]),
            ("The C.I.V. Files", &["civ", "civfiles", "files civ"]),
            ("T.M.N.T.", &["tmnt", "t.m.n.t."]),
            ("S.T.U.N. Runner", &["stun", "runner stun", "stunrunner"]),
            ("1942 II", &["1942ii", "1942 2"]),
            ("VIP Racer", &["v.i.p.", "racer v.i.p."]),
            ("Stalker Runner", &["runner s.t.a.l.k.e.r.", "s.t.a.l.k.e.r."]),
        ] {
            for text in texts {
                if found(&[title], text).is_empty() {
                    lost.push(format!("{title}: {text}"));
                }
            }
        }
        assert!(lost.is_empty(), "{lost:#?}");
        for (text, title) in [
            ("final fantasy iv", "Final Fantasy I+V"),
            ("final fantasy vi", "Final Fantasy V & I"),
            ("51p", "V.I.P."),
            ("v1p", "V.I.P."),
            ("mix", "M.I. 10"),
        ] {
            assert!(found(&[title], text).is_empty(), "{title}: {text}");
        }
    }

    #[test]
    fn a_short_word_run_with_the_article_is_found() {
        let mut lost = Vec::new();
        for (title, texts) in [
            ("Dr. Seuss' The Cat in the Hat", &["thecat", "thehat", "thecat hat", "seuss thecat"][..]),
            ("The Cat in the Hat", &["thecat", "thehat", "thecatinthehat", "hat thecat"]),
            ("Cat in the Hat, The", &["thecat", "thehat"]),
            ("The V.I.P. Room", &["thevip", "theviproom"]),
            ("The 7th Saga", &["the7th", "saga the7th"]),
            ("Escape from the Io", &["theio"]),
            ("Legend of Zelda, The", &["thelegend", "thelegendofzelda"]),
        ] {
            for text in texts {
                if found(&[title], text).is_empty() {
                    lost.push(format!("{title}: {text}"));
                }
            }
        }
        assert!(lost.is_empty(), "{lost:#?}");
        for (text, title) in [
            ("them", "The Mask"),
            ("theme", "The Metroid"),
            ("themes", "The Mesa"),
            ("then", "Super Metroid, The - Next"),
            ("thecat", "Cat Woman"),
            ("thecat", "The Dog and Cat"),
        ] {
            assert!(found(&[title], text).is_empty(), "{title}: {text}");
        }
    }

    /// Words that are nothing but starts of one another try every way through.
    #[test]
    fn a_text_made_to_be_slow_is_not() {
        let title = "the a ".repeat(40);
        let text = "a ".repeat(200) + "b";
        let start = std::time::Instant::now();
        assert!(found(&[&title], &text).is_empty());
        assert!(found(&[&title], &("thea".repeat(39) + "b")).is_empty());
        assert!(start.elapsed().as_millis() < 1_000, "{:?}", start.elapsed());
    }

    /// The bound itself: a few times the words by the letters, however many small words.
    #[test]
    fn the_steps_grow_as_the_words_by_the_letters() {
        for unit in ["and ", "a & ", "the and ", "and i ", "i and v "] {
            for (many, few) in [(8, 4), (16, 8), (32, 16), (62, 31), (62, 5), (200, 40)] {
                let title = unit.repeat(many);
                let text = unit.replace('&', "and").replace(' ', "").repeat(few) + "z";
                let words = all_words(&title).len();
                STEPS.set(0);
                assert!(found(&[&title], &text).is_empty());
                let (steps, most) = (STEPS.get(), 8 * words * text.len());
                assert!(steps <= most, "{unit}x {many}, {few} typed: {steps} steps, {most} at most");
            }
        }
    }

    /// Every "and" of a title can be read or left out: 62 of them hold more ways than a
    /// console walks in a day.
    #[test]
    fn small_words_said_over_and_over_are_answered() {
        for (title, text) in [
            ("and ".repeat(62), "and".repeat(10) + "x"),
            ("&amp;".repeat(50), "&amp;".repeat(12) + "b"),
            ("a &".repeat(80), "and".repeat(20) + "x"),
            ("the and ".repeat(31), "theand".repeat(9) + "x"),
            ("and ".repeat(62), "and ".repeat(30) + "x"),
        ] {
            let (say, heard) = std::sync::mpsc::channel();
            let asked = format!("{title:.24}... : {text}");
            std::thread::spawn(move || say.send(found(&[&title], &text).len()));
            let answer = heard.recv_timeout(std::time::Duration::from_secs(10));
            assert_eq!(answer, Ok(0), "{asked}");
        }
    }
}
