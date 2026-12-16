//! locales/fr.po is the French; crates/slot-ui/src/i18n_fr.rs is generated from it by
//! tools/i18n-fr.py. A .po edited (by hand or by Weblate) without rerunning the script fails here,
//! a msgstr emptied or marked fuzzy included (the game must then draw the English),
//! and so does a floppy.pot whose msgids drifted from fr.po's.

use slot_ui::i18n::{lang, set_lang, tr, Lang};

const PO: &str = include_str!("../../../locales/fr.po");
const POT: &str = include_str!("../../../locales/floppy.pot");

struct Entry {
    id: String,
    str: String,
    fuzzy: bool,
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    assert!(s.len() >= 2 && s.starts_with('"') && s.ends_with('"'), "not a .po string: {s:?}");
    let mut out = String::new();
    let mut chars = s[1..s.len() - 1].chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            other => panic!("unknown .po escape \\{other:?} in {s:?}"),
        }
    }
    out
}

/// Every entry but the header, in file order.
fn entries(po: &str) -> Vec<Entry> {
    #[derive(PartialEq)]
    enum Field {
        None,
        Id,
        Str,
    }
    let mut out = Vec::new();
    let mut cur: Option<Entry> = None;
    let mut field = Field::None;
    let mut flush = |cur: &mut Option<Entry>| {
        if let Some(e) = cur.take() {
            if !e.id.is_empty() {
                out.push(e);
            }
        }
    };
    for line in po.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let starts_entry = line.starts_with('#') || line.starts_with("msgid ");
        if cur.is_none() || (starts_entry && field != Field::None) {
            flush(&mut cur);
            cur = Some(Entry { id: String::new(), str: String::new(), fuzzy: false });
            field = Field::None;
        }
        let e = cur.as_mut().unwrap();
        if let Some(flags) = line.strip_prefix("#,") {
            e.fuzzy |= flags.split(',').any(|f| f.trim() == "fuzzy");
        } else if line.starts_with('#') {
        } else if let Some(s) = line.strip_prefix("msgid ") {
            e.id = unquote(s);
            field = Field::Id;
        } else if let Some(s) = line.strip_prefix("msgstr ") {
            e.str = unquote(s);
            field = Field::Str;
        } else if line.starts_with('"') {
            match field {
                Field::Id => e.id.push_str(&unquote(line)),
                Field::Str => e.str.push_str(&unquote(line)),
                Field::None => panic!("a string before any msgid: {line:?}"),
            }
        } else {
            panic!("unreadable .po line: {line:?}");
        }
    }
    flush(&mut cur);
    out
}

/// `pattern` with each `{}`/`{n}` replaced, in order, by the next of `values`.
fn fill(pattern: &str, values: &[String]) -> String {
    let pattern = pattern.replace("{n}", "{}");
    let mut out = String::new();
    for (i, part) in pattern.split("{}").enumerate() {
        if i > 0 {
            out.push_str(&values[i - 1]);
        }
        out.push_str(part);
    }
    out
}

/// A stand-in for each hole: digits for `{n}`, a name for `{}`. Any other `{` is plain text,
/// as in the game's `holes()` and the script's `\{n?\}`.
fn holes(pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = pattern;
    while let Some(at) = rest.find('{') {
        rest = &rest[at..];
        if rest.starts_with("{n}") {
            out.push(format!("{}", 7 + out.len()));
            rest = &rest[3..];
        } else if rest.starts_with("{}") {
            out.push(format!("Zelda{}", out.len()));
            rest = &rest[2..];
        } else {
            rest = &rest[1..];
        }
    }
    out
}

#[test]
fn every_translation_in_fr_po_is_what_the_game_draws() {
    // .cargo/config.toml pins SLOT_LANG=en for the host tests; this one reads French.
    std::env::set_var("SLOT_LANG", "fr");
    set_lang(Lang::Fr);
    assert_eq!(lang(), Lang::Fr);

    let po = entries(PO);
    assert!(po.len() > 400, "fr.po read as {} entries", po.len());
    let mut wrong = Vec::new();
    for e in &po {
        let values = holes(&e.id);
        let en = fill(&e.id, &values);
        // Untranslated or fuzzy: the script skips it, so the game must draw the English.
        let fr = if e.str.is_empty() || e.fuzzy { en.clone() } else { fill(&e.str, &values) };
        let got = tr(&en);
        if got != fr {
            wrong.push(format!("{en:?}: fr.po says {fr:?}, the game draws {got:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "fr.po and i18n_fr.rs disagree, run python3 tools/i18n-fr.py:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn floppy_pot_lists_fr_po_msgids_in_order() {
    let po: Vec<String> = entries(PO).into_iter().map(|e| e.id).collect();
    let pot = entries(POT);
    assert!(pot.iter().all(|e| e.str.is_empty()), "floppy.pot has a translation");
    let pot: Vec<String> = pot.into_iter().map(|e| e.id).collect();
    assert_eq!(pot, po);
}
