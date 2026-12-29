//! The words a title is found by: accents, capitals and punctuation do not count, nor what is
//! inside ( ) or [ ] (region, revision, disc, dump tags). `&` reads as "and".

use unicode_normalization::UnicodeNormalization;

/// A Roman number in figures. "x" stays a letter (Mega Man X).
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

/// A name as lists are put in order: neither accents nor capitals count.
pub fn order_key(name: &str) -> String {
    name.nfd().filter(|c| !matches!(c, '\u{300}'..='\u{36f}')).collect::<String>().to_lowercase()
}

/// Every word of a title, "the" too.
pub(crate) fn all_words(title: &str) -> Vec<String> {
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
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}
