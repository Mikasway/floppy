//! A word left in the shelter when the newest version of a save, or of a resume state, is not
//! there: the older one it holds, or nothing, must not pass for it. It goes in whatever the room
//! left, is said at the next start with its card, and goes once a newer version is safe or it
//! was heard. A slot from before it looks at no such file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use slot_store::{atomic_write, Core, Platform};

use super::{
    kind_words, name_stem, parse_print, print, print_word, Kept, Kind, Missing, Opened, Print,
    Shelter, EXT, UNREADABLE,
};
use crate::card_here::read_id;
use crate::sync::proto;

pub(super) const EXT_LOST: &str = "lost";
const MAGIC: &str = "slot-lost 1 ";
/// Why, for a save: the card refused it.
const SAVE: &str = "card error";
/// Why, for a resume state: the save itself is not in question.
const MOMENT: &str = "last moment lost";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    card: String,
    /// [`Kind::Sav`] or [`Kind::Resume`].
    kind: Kind,
    platform: Platform,
    stem: String,
    /// The save the card had, to know it by when its identity is gone.
    was: Option<Option<Print>>,
    /// See [`Kept::lost_id`].
    lost_id: bool,
    /// What the shelter holds in place of the lost one: with anything else there, this word is
    /// from before it.
    beside: Option<Print>,
    last: Print,
}

impl Word {
    /// `None` for what is no game's last version: a state that gave way, or is to be copied.
    fn of(card: &str, kept: &Kept, beside: Option<Print>) -> Option<Word> {
        Some(Word {
            card: card.to_owned(),
            kind: kind_of(kept.kind)?,
            platform: kept.platform,
            stem: kept.stem.clone(),
            was: kept.was,
            lost_id: kept.lost_id,
            beside,
            last: print(&kept.bytes),
        })
    }

    fn stem_for(&self, card: &str) -> String {
        name_stem(card, self.kind, self.platform, &self.stem)
    }

    fn name(&self) -> String {
        format!("{}.{EXT_LOST}", self.stem_for(&self.card))
    }

    fn is_of(&self, kept: &Kept) -> bool {
        kind_of(kept.kind) == Some(self.kind) && self.same_game(kept.platform, &kept.stem)
    }

    fn same_game(&self, platform: Platform, stem: &str) -> bool {
        self.platform == platform && self.stem == stem
    }

    fn missing(&self) -> Missing {
        Missing {
            file: Some(format!("{}.sav", self.stem)),
            cause: if self.kind == Kind::Sav { SAVE } else { MOMENT },
        }
    }

    fn file(&self) -> Vec<u8> {
        let (kind, core) = kind_words(self.kind);
        let text = format!(
            "card {}\nkind {kind}\ncore {core}\nsystem {}\nwas {}\nnameless {}\nbeside {}\nlast {}\nstem {}\n",
            self.card,
            self.platform.dir_name(),
            print_word(self.was),
            self.lost_id,
            print_word(Some(self.beside)),
            proto::hex(&self.last),
            self.stem,
        );
        format!("{MAGIC}{}\n{text}", proto::hex(&print(text.as_bytes()))).into_bytes()
    }

    /// `None` when damaged.
    fn parse(file: &[u8]) -> Option<Word> {
        let file = std::str::from_utf8(file).ok()?;
        let (sum, text) = file.strip_prefix(MAGIC)?.split_once('\n')?;
        if proto::hex(&print(text.as_bytes())) != sum {
            return None;
        }
        let mut at = text;
        let mut field = |key: &str| {
            let (line, rest) = at.split_once('\n')?;
            at = rest;
            line.strip_prefix(key)?.strip_prefix(' ')
        };
        let card = field("card")?.to_owned();
        let kind = match (field("kind")?, field("core")?) {
            ("sav", _) => Kind::Sav,
            ("resume", core) => Kind::Resume(Core::parse(core)?),
            _ => return None,
        };
        let system = field("system")?;
        let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
        let was = parse_print(field("was")?)?;
        let lost_id = field("nameless")?.parse().ok()?;
        let beside = parse_print(field("beside")?)??;
        let last = parse_print(field("last")?)???;
        // Last, and whole: a name may hold anything.
        let stem = at.strip_prefix("stem ")?.strip_suffix('\n')?.to_owned();
        if stem.contains(['/', '\\', '\0']) {
            return None;
        }
        Some(Word {
            card,
            kind,
            platform,
            stem,
            was,
            lost_id,
            beside,
            last,
        })
    }
}

fn kind_of(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Sav | Kind::Aside => Some(Kind::Sav),
        Kind::Resume(_) => Some(kind),
        Kind::AsideState(_) | Kind::Unseen(_) => None,
    }
}

/// Those of this card.
#[derive(Default)]
pub(super) struct Words {
    there: BTreeMap<String, Word>,
    /// From an earlier run, by file name, each with what is said for it: they stay until then.
    said: Vec<(Missing, String)>,
}

impl Words {
    pub(super) fn is_empty(&self) -> bool {
        self.there.is_empty()
    }
}

impl Shelter {
    /// Says the words left for this card, once its files are taken in and before it is given
    /// them. `drawn`: it had no identity until now, and `renamed` tells whether its files could be
    /// given that one.
    pub(super) fn hear_words(
        &mut self,
        paths: &[PathBuf],
        (drawn, renamed): (bool, bool),
        out: &mut Opened,
    ) {
        let here = self.card.clone();
        let mut words = Vec::new();
        for path in paths {
            if path.extension().is_none_or(|e| e != EXT_LOST) {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            match std::fs::read(path).map(|file| Word::parse(&file)) {
                Ok(Some(word)) => words.push((name.into_owned(), word)),
                bad => {
                    // Something is lost, and which is not known.
                    eprintln!(
                        "slot: shelter: {}: unreadable: {:?}",
                        path.display(),
                        bad.err()
                    );
                    out.miss(None, UNREADABLE);
                    let file = None;
                    let missing = Missing {
                        file,
                        cause: UNREADABLE,
                    };
                    self.words.said.push((missing, name.into_owned()));
                }
            }
        }
        let known: Vec<_> = words
            .iter()
            .map(|(_, w)| (drawn || here.is_none()) && self.goes_with_its_word(w))
            .collect();
        let mut heard: Vec<(String, Word)> = Vec::new();
        for (i, (name, word)) in words.iter().enumerate() {
            // Two cards' own, and which this one is cannot be told.
            let claims: BTreeSet<_> = words
                .iter()
                .zip(&known)
                .filter(|((_, w), known)| **known && w.same_game(word.platform, &word.stem))
                .map(|((_, w), _)| &w.card)
                .collect();
            let its_own = here.as_ref() == Some(&word.card);
            if !its_own && !known[i] {
                continue;
            }
            let contested = self
                .contested
                .contains(&(word.platform.dir_name(), word.stem.clone()));
            if !its_own && (contested || claims.len() > 1) {
                // Said to this one, and left for the other.
                if self.still_lost(word) {
                    let Missing { file, cause } = word.missing();
                    out.miss(file, cause);
                }
                continue;
            }
            if !self.still_lost(word) {
                self.remove(name);
                continue;
            }
            let (mut name, mut word) = (name.clone(), word.clone());
            if let Some(here) = here.as_ref().filter(|_| !its_own && renamed) {
                let new = Word {
                    card: here.clone(),
                    ..word.clone()
                };
                if self.write_word(&new) {
                    self.remove(&name);
                    (name, word) = (new.name(), new);
                }
            }
            heard.push((name, word));
        }
        for (name, word) in &heard {
            // The save counts for more than the exact place in it.
            let save = heard
                .iter()
                .find(|(_, w)| w.kind == Kind::Sav && w.same_game(word.platform, &word.stem));
            let missing = save.map_or(word, |(_, save)| save).missing();
            out.miss(missing.file.clone(), missing.cause);
            self.words.said.push((missing, name.clone()));
        }
        self.words.there.extend(heard);
    }

    /// The card has what it had as it refused the lost one, as [`Shelter::goes_with_the_card`]
    /// has it, or what it was given back since in place of it.
    fn goes_with_its_word(&self, word: &Word) -> bool {
        let kept = Kept {
            kind: word.kind,
            platform: word.platform,
            stem: word.stem.clone(),
            was: word.was,
            ahead: Vec::new(),
            over: None,
            lost_id: word.lost_id,
            bytes: Default::default(),
        };
        let given_back = || word.beside.is_some() && self.on_card(word).ok() == Some(word.beside);
        self.goes_with_the_card(&kept) || given_back()
    }

    fn on_card(&self, word: &Word) -> std::io::Result<Option<Print>> {
        let (root, platform, stem) = (&self.root, word.platform, &word.stem);
        let there = match word.kind {
            Kind::Resume(core) => crate::persist::read_resume(root, platform, core, stem),
            _ => crate::persist::read_sav(root, platform, stem),
        };
        Ok(there?.map(|there| print(&there)))
    }

    /// The power may have gone with the newest safe, and the word not yet taken away.
    fn still_lost(&self, word: &Word) -> bool {
        let cards = [Some(&word.card), self.card.as_ref()];
        let names = cards.into_iter().flatten();
        let names: Vec<_> = names
            .map(|card| format!("{}.{EXT}", word.stem_for(card)))
            .collect();
        if names.iter().any(|name| self.unread.contains(name)) {
            return true;
        }
        let there = names.iter().find_map(|name| self.ours.get(name));
        let there = there.map(|f| print(&f.bytes));
        let Ok(on_card) = self.on_card(word) else {
            return there.is_none() || there == word.beside;
        };
        if on_card == Some(word.last) {
            return false;
        }
        // The older one left the shelter for the card: with another there, the game went on.
        there == word.beside || (there.is_none() && on_card == word.beside)
    }

    /// Leaves a word for each of `all` that is not `safe`, and takes away those that are over.
    pub(super) fn note_lost(&mut self, card: &str, all: &[Kept], safe: &[bool]) {
        let mut lost: BTreeMap<String, Word> = BTreeMap::new();
        for (kept, _) in all.iter().zip(safe).filter(|(_, safe)| !**safe) {
            let Some(kind) = kind_of(kept.kind) else {
                continue;
            };
            let name = name_stem(card, kind, kept.platform, &kept.stem);
            let there = self.ours.get(&format!("{name}.{EXT}"));
            let beside = there.map(|f| print(&f.bytes));
            // Not when only what is said of it could not be written.
            if let Some(word) = Word::of(card, kept, beside).filter(|w| beside != Some(w.last)) {
                // The save held comes before one that gave way.
                lost.entry(word.name()).or_insert(word);
            }
        }
        for (name, word) in &lost {
            if self.words.there.get(name) == Some(word) || !self.write_word(word) {
                continue;
            }
            self.words.said.retain(|(_, said)| said != name);
            self.words.there.insert(name.clone(), word.clone());
        }
        let over: Vec<_> = self
            .words
            .there
            .iter()
            .filter(|(name, word)| !lost.contains_key(*name) && self.is_over(card, word, all, safe))
            .map(|(name, _)| name.clone())
            .collect();
        for name in over {
            self.forget_word(&name);
        }
    }

    fn is_over(&self, card: &str, word: &Word, all: &[Kept], safe: &[bool]) -> bool {
        let its = || all.iter().zip(safe).filter(|(kept, _)| word.is_of(kept));
        let newer = |(kept, safe): (&Kept, &bool)| *safe && Some(print(&kept.bytes)) != word.beside;
        if its().any(newer) {
            return true;
        }
        // From an earlier run, with the older one back: it is still to be heard.
        if self.words.said.iter().any(|(_, name)| *name == word.name()) {
            return false;
        }
        // Held no more: on the card, if that is the one.
        its().next().is_some() || matches!(read_id(&self.root), Ok(Some(id)) if id == card)
    }

    /// `missing` was said for long enough.
    pub fn heard(&mut self, missing: &Missing) {
        let said = std::mem::take(&mut self.words.said);
        let (over, left): (Vec<_>, Vec<_>) = said.into_iter().partition(|(m, _)| m == missing);
        self.words.said = left;
        for (_, name) in over {
            self.forget_word(&name);
        }
    }

    fn forget_word(&mut self, name: &str) {
        if self.remove(name) {
            self.words.there.remove(name);
            self.words.said.retain(|(_, said)| said != name);
        }
    }

    /// Whatever the room left: it is what tells that there was none.
    fn write_word(&self, word: &Word) -> bool {
        let written = std::fs::create_dir_all(&self.dir)
            .and_then(|()| atomic_write(&self.dir.join(word.name()), &word.file()));
        if let Err(e) = &written {
            eprintln!("slot: shelter: {}: lost, not noted: {e}", word.stem);
        }
        written.is_ok()
    }

    /// Takes away what is kept in `name` for another card, and leaves that card a word of it.
    pub(super) fn give_up(&mut self, name: &str) {
        let file = std::fs::read(self.dir.join(name)).ok();
        let word = file
            .and_then(|file| super::parse(&file))
            .and_then(|(card, _, kept)| Word::of(&card, &kept, None));
        // First, were the power to go; or in the room it leaves.
        let noted = word.as_ref().is_none_or(|word| self.write_word(word));
        if self.remove(name) && !noted {
            word.map(|word| self.write_word(&word));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_reads_back_and_a_damaged_one_does_not() {
        for kind in [Kind::Sav, Kind::Resume(Core::Mgba)] {
            for (was, beside) in [
                (None, None),
                (Some(None), Some([4; 32])),
                (Some(Some([5; 32])), None),
            ] {
                let word = Word {
                    card: "ab".repeat(16),
                    kind,
                    platform: Platform::Gba,
                    stem: "Pok\u{e9}mon - Emerald (USA)".into(),
                    was,
                    lost_id: beside.is_some(),
                    beside,
                    last: [6; 32],
                };
                let file = word.file();
                assert!(file.len() < 1024);
                assert_eq!(Word::parse(&file), Some(word));
                for at in [0, 20, file.len() - 2] {
                    let mut bad = file.clone();
                    bad[at] ^= 1;
                    assert_eq!(Word::parse(&bad), None, "byte {at}");
                }
                assert_eq!(Word::parse(&file[..file.len() - 1]), None);
            }
        }
    }
}
