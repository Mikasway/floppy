//! The words slot draws, in the language the player picked.
//!
//! Strings stay English in the code, where tests and saved settings read them; they become
//! French only on their way to the screen, in `text::fit` and the few faces that measure a
//! string before they fit it. A string with no French is drawn as it is.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::i18n_fr::{EXACT, TEMPLATES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Fr,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(1);

pub fn set_lang(lang: Lang) {
    // SLOT_LANG pins the language over the saved setting: the host tests read English.
    let lang = match std::env::var("SLOT_LANG").as_deref() {
        Ok("en") => Lang::En,
        Ok("fr") => Lang::Fr,
        _ => lang,
    };
    LANG.store(
        match lang {
            Lang::Fr => 0,
            Lang::En => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        0 => Lang::Fr,
        _ => Lang::En,
    }
}

struct Table {
    exact: HashMap<&'static str, &'static str>,
    upper: HashMap<String, String>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let exact: HashMap<_, _> = EXACT.iter().copied().collect();
        let mut upper = HashMap::new();
        for (en, fr) in EXACT {
            upper
                .entry(en.to_uppercase())
                .or_insert_with(|| fr.to_uppercase());
        }
        Table { exact, upper }
    })
}

/// The pieces of `s` that stand where `pattern` has `{}` (any text) or `{n}` (digits only, so
/// "{n} of {n}" never reads "Secret of Mana"), if `s` reads as the pattern.
fn holes<'a>(pattern: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let numeric = pattern.contains("{n}");
    let pattern = pattern.replace("{n}", "{}");
    let parts: Vec<&str> = pattern.split("{}").collect();
    let mut rest = s.strip_prefix(parts[0])?;
    let mut out = Vec::new();
    for (i, part) in parts.iter().enumerate().skip(1) {
        let last = i == parts.len() - 1;
        let at = if last {
            if !rest.ends_with(part) {
                return None;
            }
            rest.len() - part.len()
        } else {
            rest.find(part)?
        };
        let hole = &rest[..at];
        if hole.is_empty() || (numeric && !hole.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        out.push(hole);
        rest = &rest[at + part.len()..];
    }
    Some(out)
}

fn fill(pattern: &str, holes: &[&str]) -> String {
    let pattern = pattern.replace("{n}", "{}");
    let mut out = String::new();
    for (i, part) in pattern.split("{}").enumerate() {
        if i > 0 {
            out.push_str(holes.get(i - 1).copied().unwrap_or(""));
        }
        out.push_str(part);
    }
    out
}

/// `s` in the player's language.
pub fn tr(s: &str) -> Cow<'_, str> {
    match lang() {
        Lang::En => Cow::Borrowed(s),
        Lang::Fr => french(s),
    }
}

fn french(s: &str) -> Cow<'_, str> {
    if s.is_empty() {
        return Cow::Borrowed(s);
    }
    let t = table();
    if let Some(fr) = t.exact.get(s) {
        return Cow::Borrowed(fr);
    }
    if let Some(fr) = t.upper.get(s) {
        return Cow::Owned(fr.clone());
    }
    for (en, fr) in TEMPLATES {
        if let Some(h) = holes(en, s) {
            return Cow::Owned(fill(fr, &h));
        }
        let upper = en.to_uppercase();
        if let Some(h) = holes(&upper, s) {
            return Cow::Owned(fill(&fr.to_uppercase(), &h));
        }
    }
    Cow::Borrowed(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_reads_back_as_itself() {
        let tr = french;
        assert_eq!(tr("Settings"), "Réglages");
        assert_eq!(tr("SETTINGS"), "RÉGLAGES");
        assert_eq!(tr("Added to Favorites"), "Ajouté à Favorites");
        assert_eq!(tr("Added 3 to RPG"), "3 ajoutés à RPG");
        assert_eq!(tr("Same as Console GBA"), "Comme la console GBA");
        assert_eq!(tr("Zelda"), "Zelda");
        assert_eq!(tr("Secret of Mana"), "Secret of Mana", "a title read as a count");
        assert_eq!(tr("3 of 12"), "3 sur 12");
        assert_eq!(tr("5 min ago"), "il y a 5 min");
        for (en, fr) in EXACT {
            assert_eq!(tr(fr), *fr, "{en} -> {fr} translates again");
        }
    }

    #[test]
    fn every_menu_row_and_control_value_is_in_french() {
        // Names, and words French spells the same way.
        let same = [
            "Game Boy", "Game Boy Advance", "Game Boy Color", "Gamebit", "RomM", "Wi-Fi", "Port",
            "Palette", "Saturation", "Français", "English", "NES", "Super Nintendo", "Mega Drive",
            "Master System", "Game Gear", "PlayStation", "PSP", "Neo Geo", "RetroAchievements",
        ];
        for row in crate::quick_menu::QuickRow::ALL {
            let label = row.label();
            if label.is_empty() || same.contains(&label) {
                continue;
            }
            assert!(EXACT.iter().any(|(en, _)| *en == label), "{row:?}: {label:?} has no French");
        }
        assert_eq!(french("UP"), "HAUT");
        assert_eq!(french("SEL+UP"), "SEL+HAUT");
        assert_eq!(french("NONE"), "AUCUN");
        assert_eq!(french("Select Button"), "Bouton Select");
        // The button bound to a control, not the verb "Select" (Sélectionner) of the legends.
        assert_eq!(french("SELECT"), "SELECT");
        assert_eq!(french("START"), "START");
        assert_eq!(french("Start"), "Lancer");
        // One word for the picture filters, menu row, shortcuts and toasts alike.
        assert_eq!(french("SHADER"), "FILTRE");
        assert_eq!(french("Shader: Simpletex"), "Filtre : Simpletex");
        assert_eq!(french("SEL+SELECT"), "SEL+SELECT");
    }
}
