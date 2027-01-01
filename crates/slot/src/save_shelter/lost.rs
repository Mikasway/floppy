//! A word left in the shelter when the newest version of a save, or of a resume state, is not
//! there: the older one it holds, or nothing, must not pass for it. It goes in whatever the room
//! left, is said at the next start with its card, and goes once a newer version is safe or it
//! was heard. A slot from before it looks at no such file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sha2::Digest;
use slot_store::{atomic_write, Core, Platform};

use super::{
    key_of, kind_words, name_hash, own_kind, parse_print, print, print_word, Kept, Kind, Missing, OnDisk,
    Opened, Print, Shelter, NO_NAME, UNREADABLE,
};
use crate::card_here::{same, Marks, Same, Serial, When};
use crate::core_file::CoreFile;
use crate::sync::proto;

pub(super) const EXT_LOST: &str = "lost";
/// For [`Kind::Own`], that a slot from before one cannot name.
fn ext_lost_own(file: CoreFile) -> &'static str {
    match file {
        CoreFile::Romset => "lost-romset",
        CoreFile::Cabinet => "lost-neo-nv",
        CoreFile::Cartridge => "lost-neo-srm",
        CoreFile::MemoryCard => "lost-neo-mcr",
    }
}

fn is_lost_own(ext: &std::ffi::OsStr) -> bool {
    CoreFile::ALL.into_iter().any(|file| ext == ext_lost_own(file))
}
const MAGIC: &str = "slot-lost 1 ";
/// Why, for a save: the card refused it.
const SAVE: &str = "card error";
/// Why, for a resume state: the save itself is not in question.
const MOMENT: &str = "last moment lost";

#[derive(Clone, PartialEq)]
pub(super) struct Word {
    /// The card it is for.
    of: Marks,
    /// [`Kind::Sav`], [`Kind::Own`] or [`Kind::Resume`].
    kind: Kind,
    platform: Platform,
    stem: String,
    /// The save the card had, for one that nothing tells any more: see [`Kept::was`].
    was: Option<Option<Print>>,
    /// What the shelter holds in place of the lost one: with anything else there, this word is
    /// from before it.
    beside: Option<Print>,
    last: Print,
}

impl Word {
    /// `None` for what is no game's last version: a state that gave way, or is to be copied.
    fn new(of: Marks, kept: &Kept, beside: Option<Print>) -> Option<Word> {
        Some(Word {
            of,
            kind: kind_of(kept.kind)?,
            platform: kept.platform,
            stem: kept.stem.clone(),
            was: kept.was,
            beside,
            last: print(&kept.bytes),
        })
    }

    pub(super) fn of(&self) -> &Marks {
        &self.of
    }

    /// As [`super::name_of`] has it for a kind with one file for each game, without `.` and what
    /// follows. For no card, what it is.
    fn stem_for(&self, card: &str) -> String {
        let of = name_hash(card, self.kind, self.platform, &self.stem);
        proto::hex(&of.finalize())[..32].to_owned()
    }

    fn name(&self) -> String {
        let ext = match self.kind {
            Kind::Own(file) => ext_lost_own(file),
            _ => EXT_LOST,
        };
        format!("{}.{ext}", self.stem_for(&key_of(&self.of)))
    }

    fn is_what(&self, file: &OnDisk) -> bool {
        file.what == format!("{}.{}", self.stem_for(""), self.kind.ext())
    }

    fn is_of(&self, kept: &Kept) -> bool {
        kind_of(kept.kind) == Some(self.kind) && self.same_game(kept.platform, &kept.stem)
    }

    fn same_game(&self, platform: Platform, stem: &str) -> bool {
        self.platform == platform && self.stem == stem
    }

    fn missing(&self) -> Missing {
        Missing {
            file: Some(self.kind.file(&self.stem)),
            cause: if self.kind.is_state() { MOMENT } else { SAVE },
        }
    }

    fn file(&self) -> Vec<u8> {
        let (kind, core) = kind_words(self.kind);
        let serial = self.of.serial.as_ref().map(Serial::hex);
        let text = format!(
            "card {}\ndisk {}\nkind {kind}\ncore {core}\nsystem {}\nwas {}\nbeside {}\nlast {}\nstem {}\n",
            self.of.name.as_deref().unwrap_or(NO_NAME),
            serial.unwrap_or(NO_NAME.to_owned()),
            self.platform.dir_name(),
            print_word(self.was),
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
        let name = Some(field("card")?.to_owned()).filter(|name| name != NO_NAME);
        let serial = match field("disk")? {
            NO_NAME => None,
            hex => Some(Serial::from_hex(hex)?),
        };
        let kind = match (field("kind")?, field("core")?) {
            ("sav", _) => Kind::Sav,
            ("resume", core) => Kind::Resume(Core::parse(core)?),
            (word, _) => own_kind(word).filter(|kind| matches!(kind, Kind::Own(_)))?,
        };
        let system = field("system")?;
        let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
        let was = parse_print(field("was")?)?;
        let beside = parse_print(field("beside")?)??;
        let last = parse_print(field("last")?)???;
        // Last, and whole: a name may hold anything.
        let stem = at.strip_prefix("stem ")?.strip_suffix('\n')?.to_owned();
        if stem.contains(['/', '\\', '\0']) {
            return None;
        }
        Some(Word {
            of: Marks { name, serial },
            kind,
            platform,
            stem,
            was,
            beside,
            last,
        })
    }
}

fn kind_of(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::Sav | Kind::Aside => Some(Kind::Sav),
        Kind::Own(file) | Kind::AsideOwn(file) => Some(Kind::Own(file)),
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
    /// The words left here, for whichever card.
    pub(super) fn read_words(
        &mut self,
        paths: &[PathBuf],
        out: &mut Opened,
    ) -> Vec<(String, Word)> {
        let mut words = Vec::new();
        for path in paths {
            if path.extension().is_none_or(|e| e != EXT_LOST && !is_lost_own(e)) {
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            match std::fs::read(path).map(|file| Word::parse(&file)) {
                Ok(Some(word)) => words.push((name.into_owned(), word)),
                bad => {
                    // Something is lost, and which is not known.
                    let (path, e) = (path.display(), bad.err());
                    eprintln!("slot: shelter: {path}: unreadable: {e:?}");
                    out.miss(None, UNREADABLE);
                    let missing = Missing {
                        file: None,
                        cause: UNREADABLE,
                    };
                    self.words.said.push((missing, name.into_owned()));
                }
            }
        }
        words
    }

    /// Says those left for this card, once its files are taken in and before it is given them.
    /// `unsure`: more than one name goes with its number.
    pub(super) fn hear_words(
        &mut self,
        words: Vec<(String, Word)>,
        card: &Marks,
        unsure: bool,
        out: &mut Opened,
    ) {
        let mut heard: Vec<(String, Word)> = Vec::new();
        for (name, word) in words {
            let its = self.card.is_some()
                && !(unsure && word.of.name.is_some())
                && same(&word.of, card, When::Start) == Same::Its;
            if its {
                match self.still_lost(&word) {
                    true => heard.push((name, word)),
                    false => drop(self.remove(&name)),
                }
            } else if card.name.is_none() && self.may_be_told(&word) {
                // It may be this one's, as what goes to `Backups` may: said, and left for its own.
                let Missing { file, cause } = word.missing();
                out.miss(file, cause);
            }
        }
        for (name, word) in &heard {
            // The save counts for more than the exact place in it.
            let save = heard
                .iter()
                .find(|(_, w)| !w.kind.is_state() && w.same_game(word.platform, &word.stem));
            let missing = save.map_or(word, |(_, save)| save).missing();
            out.miss(missing.file.clone(), missing.cause);
            self.words.said.push((missing, name.clone()));
        }
        self.words.there.extend(heard);
    }

    /// The card has the save it had as it refused the lost one, or what it was given back since
    /// in place of it.
    fn may_be_told(&self, word: &Word) -> bool {
        let sav = match word.kind {
            Kind::Own(file) => crate::persist::read_core_file(&self.root, file, &word.stem),
            _ => crate::persist::read_sav(&self.root, word.platform, &word.stem),
        };
        let sav = sav.ok().map(|there| there.map(|there| print(&there)));
        let given_back = || word.beside.is_some() && self.on_card(word).ok() == Some(word.beside);
        (sav.is_some() && sav == word.was) || given_back()
    }

    fn on_card(&self, word: &Word) -> std::io::Result<Option<Print>> {
        let (root, platform, stem) = (&self.root, word.platform, &word.stem);
        let there = match word.kind {
            Kind::Resume(core) => crate::persist::read_resume(root, platform, core, stem),
            Kind::Own(file) => crate::persist::read_core_file(root, file, stem),
            _ => crate::persist::read_sav(root, platform, stem),
        };
        Ok(there?.map(|there| print(&there)))
    }

    /// The power may have gone with the newest safe, and the word not yet taken away.
    fn still_lost(&self, word: &Word) -> bool {
        let cards = [Some(&word.of), self.card.as_ref()];
        let mut names = cards
            .into_iter()
            .flatten()
            .map(|card| format!("{}.{}", word.stem_for(&key_of(card)), word.kind.ext()));
        if names.any(|name| self.unread.contains(&name)) {
            return true;
        }
        let there = self.beside(word);
        let Ok(on_card) = self.on_card(word) else {
            return there.is_none() || there == word.beside;
        };
        if on_card == Some(word.last) {
            return false;
        }
        // The older one left the shelter for the card: with another there, the game went on.
        there == word.beside || (there.is_none() && on_card == word.beside)
    }

    /// What is kept for this card in place of the lost one.
    fn beside(&self, word: &Word) -> Option<Print> {
        let there = self.ours.values().find(|f| word.is_what(f));
        there.map(|f| print(&f.bytes))
    }

    /// Leaves a word for each of `all` that is not `safe`, and takes away those that are over.
    pub(super) fn note_lost(&mut self, card: &Marks, all: &[Kept], safe: &[bool]) {
        let mut lost: BTreeMap<String, Word> = BTreeMap::new();
        for (kept, _) in all.iter().zip(safe).filter(|(_, safe)| !**safe) {
            let Some(mut word) = Word::new(card.clone(), kept, None) else {
                continue;
            };
            word.beside = self.beside(&word);
            // Not when only what is said of it could not be written.
            if word.beside == Some(word.last) {
                continue;
            }
            // In the file it has, whatever its card was known by then.
            let same_thing =
                |w: &Word| w.kind == word.kind && w.same_game(word.platform, &word.stem);
            let before = self.words.there.iter().find(|(_, w)| same_thing(w));
            let name = before.map_or_else(|| word.name(), |(name, _)| name.clone());
            if let Some((_, before)) = before {
                word.of = card.or(&before.of);
            }
            // The save held comes before one that gave way.
            lost.entry(name).or_insert(word);
        }
        for (name, word) in &lost {
            if self.words.there.get(name) == Some(word) || !self.write_word(name, word) {
                continue;
            }
            self.words.said.retain(|(_, said)| said != name);
            self.words.there.insert(name.clone(), word.clone());
        }
        let over: Vec<_> = self
            .words
            .there
            .iter()
            .filter(|(name, word)| !lost.contains_key(*name) && self.is_over(name, word, all, safe))
            .map(|(name, _)| name.clone())
            .collect();
        for name in over {
            self.forget_word(&name);
        }
    }

    fn is_over(&self, name: &str, word: &Word, all: &[Kept], safe: &[bool]) -> bool {
        let its = || all.iter().zip(safe).filter(|(kept, _)| word.is_of(kept));
        let newer = |(kept, safe): (&Kept, &bool)| *safe && Some(print(&kept.bytes)) != word.beside;
        if its().any(newer) {
            return true;
        }
        // From an earlier run, with the older one back: it is still to be heard.
        if self.words.said.iter().any(|(_, said)| said == name) {
            return false;
        }
        // Held no more: on the card, if that is the one.
        its().next().is_some() || self.here.as_ref().is_some_and(|here| !here.gone())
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
    fn write_word(&self, name: &str, word: &Word) -> bool {
        let written = std::fs::create_dir_all(&self.dir)
            .and_then(|()| atomic_write(&self.dir.join(name), &word.file()));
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
            .and_then(|(of, _, kept)| Word::new(of, &kept, None));
        // First, were the power to go; or in the room it leaves.
        let noted = word
            .as_ref()
            .is_none_or(|word| self.write_word(&word.name(), word));
        if self.remove(name) && !noted {
            word.map(|word| self.write_word(&word.name(), &word));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_reads_back_and_a_damaged_one_does_not() {
        for kind in [
            Kind::Sav,
            Kind::Own(CoreFile::Romset),
            Kind::Own(CoreFile::Cabinet),
            Kind::Own(CoreFile::MemoryCard),
            Kind::Resume(Core::Mgba),
        ] {
            for (name, serial, was, beside) in [
                (Some("ab"), None, None, None),
                (Some("ab"), Some("cd"), Some(None), Some([4; 32])),
                (None, Some("cd"), Some(Some([5; 32])), None),
            ] {
                let word = Word {
                    of: Marks {
                        name: name.map(|n| n.repeat(16)),
                        serial: serial.and_then(|s| Serial::of(&s.repeat(16))),
                    },
                    kind,
                    platform: Platform::Gba,
                    stem: "Pok\u{e9}mon - Emerald (USA)".into(),
                    was,
                    beside,
                    last: [6; 32],
                };
                let file = word.file();
                assert!(file.len() < 1024);
                assert!(Word::parse(&file) == Some(word));
                for at in [0, 20, file.len() - 2] {
                    let mut bad = file.clone();
                    bad[at] ^= 1;
                    assert!(Word::parse(&bad).is_none(), "byte {at}");
                }
                assert!(Word::parse(&file[..file.len() - 1]).is_none());
            }
        }
    }
}
