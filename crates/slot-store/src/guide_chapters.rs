//! Where the chapters of a text guide start. Guides have no marks of their own: a title is a line
//! set apart by a rule of `=` or `-` under it, or between two, or one that says it is a chapter.

/// The most lines a title takes, over its rule.
const TITLE_LINES: usize = 3;
const RULE_MIN: usize = 4;
const SAID: [&str; 4] = ["chapter ", "chapitre ", "part ", "partie "];

/// The lines chapters start at, in order: the rule over the title when there is one.
pub fn guide_chapters(lines: &[String]) -> Vec<u32> {
    let blank = |at: usize| lines.get(at).is_none_or(|l| l.trim().is_empty());
    let mut found: Vec<u32> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let start = if rule(line) {
            over_rule(lines, at)
        } else {
            let apart = (at == 0 || blank(at - 1)) && blank(at + 1);
            (apart && says_chapter(line)).then_some(at)
        };
        if let Some(start) = start.map(|s| s as u32) {
            if found.last().is_none_or(|last| *last < start) {
                found.push(start);
            }
        }
    }
    found
}

/// The title whose last line is just over the rule `at`, if there is one.
fn over_rule(lines: &[String], at: usize) -> Option<usize> {
    let held = lines[..at].iter().rev().take(TITLE_LINES + 1).take_while(|l| title(l)).count();
    if held == 0 || held > TITLE_LINES {
        return None;
    }
    let first = at - held;
    match first.checked_sub(1).map(|i| &lines[i]) {
        Some(over) if rule(over) => Some(first - 1),
        Some(over) if !over.trim().is_empty() => None,
        _ => Some(first),
    }
}

fn rule(line: &str) -> bool {
    let line = line.trim();
    line.chars().count() >= RULE_MIN && line.chars().all(|c| "=-_*~#".contains(c))
}

/// Words, and no row of a table.
fn title(line: &str) -> bool {
    line.chars().any(char::is_alphanumeric) && !line.contains('|') && !rule(line)
}

/// "Chapter 3: The Bridge", not a sentence that starts with the word.
fn says_chapter(line: &str) -> bool {
    let line = line.trim().to_lowercase();
    SAID.iter().any(|word| {
        let number = line.strip_prefix(word).and_then(|rest| rest.split([' ', ':', '.', '-', ',']).next());
        number.is_some_and(|n| {
            !n.is_empty() && (n.chars().all(|c| c.is_ascii_digit()) || n.chars().all(|c| "ivxl".contains(c)))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<u32> {
        guide_chapters(&text.lines().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn a_title_is_over_a_rule_or_between_two() {
        let text = "==========\n MY GUIDE\n by me\n==========\n\ntext\n\n1. Start\n--------\ntext\n\n  2. End [END]\n  ~~~~~~~~~~~~\ntext";
        assert_eq!(found(text), [0, 7, 11]);
    }

    #[test]
    fn a_table_a_paragraph_and_a_rule_alone_are_no_titles() {
        assert_eq!(found("+-----+\n| A |\n+-----+\n\n| B | C |\n---------\n"), []);
        assert_eq!(found("one\ntwo\nthree\nfour\n--------\ntext"), []);
        assert_eq!(found("\n--------\n\n========\n"), []);
    }

    #[test]
    fn a_line_that_says_it_is_a_chapter_is_one_unless_it_is_in_a_list() {
        let text = "Chapter 1 .... 3\nChapter 2 .... 9\n\nChapter 1: The Bridge\n\ntext\n\nChapitre IV\n\nChapter one is long.\n\nPart of it\n";
        assert_eq!(found(text), [3, 7]);
    }

    #[test]
    fn sections_one_after_the_other_are_each_found_once() {
        assert_eq!(found("====\nA\n====\nB\n----\nC\n----\n"), [0, 2, 4]);
    }
}
