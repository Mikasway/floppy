//! Finding games by the words of their title, across every console.
//!
//! Titles and the typed text go through the words the series are told by (see `series`):
//! accents, capitals, punctuation, tags and "the" do not count, and "VII" is "7".

use crate::series::{plain_words, roman, title_words};

/// The least letters looked for across the words of a title's middle ("mariokart").
const GLUED_MIN: usize = 3;

pub struct Index {
    titles: Vec<Vec<String>>,
}

impl Index {
    pub fn new<'a>(titles: impl IntoIterator<Item = &'a str>) -> Index {
        Index {
            titles: titles.into_iter().map(title_words).collect(),
        }
    }

    /// The places of the titles `text` finds: those that start with it, then those with a word
    /// starting with each of its words. Within each, the order the titles were given in.
    pub fn find(&self, text: &str) -> Vec<usize> {
        let typed = plain_words(text);
        if typed.is_empty() {
            return Vec::new();
        }
        let glued = typed.concat();
        let (mut starts, mut holds) = (Vec::new(), Vec::new());
        for (at, title) in self.titles.iter().enumerate() {
            if starts_with(title, &typed, &glued) {
                starts.push(at);
            } else if holds_words(title, &typed, &glued) {
                holds.push(at);
            }
        }
        starts.append(&mut holds);
        starts
    }
}

/// Whether `word` answers a typed word: it starts with it, or is the number it writes.
fn answers(word: &str, typed: &str) -> bool {
    word.starts_with(typed) || roman(typed) == Some(word)
}

fn starts_with(title: &[String], typed: &[String], glued: &str) -> bool {
    let whole = |word: &str, typed: &str| word == typed || roman(typed) == Some(word);
    let (last, before) = typed
        .split_last()
        .expect("a text of no word is not looked for");
    let in_order = title.len() >= typed.len()
        && title.iter().zip(before).all(|(w, t)| whole(w, t))
        && answers(&title[before.len()], last);
    in_order || runs_from(title, glued)
}

fn holds_words(title: &[String], typed: &[String], glued: &str) -> bool {
    typed.iter().all(|t| title.iter().any(|w| answers(w, t)))
        || (glued.len() >= GLUED_MIN && (1..title.len()).any(|at| runs_from(&title[at..], glued)))
}

/// Whether `words`, run together, start with `glued`.
fn runs_from(words: &[String], glued: &str) -> bool {
    let mut rest = glued;
    for word in words {
        if word.starts_with(rest) {
            return true;
        }
        match rest.strip_prefix(word.as_str()) {
            Some(more) => rest = more,
            None => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
