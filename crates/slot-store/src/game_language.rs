//! The language the games find their console set to, chosen in Settings > Game. A DS, a PSP and a
//! Dreamcast had one in their own settings, and many European games follow it without asking.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::Language;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GameLanguage {
    /// Floppy's own language.
    #[default]
    Floppy,
    French,
    English,
    German,
    Spanish,
    Italian,
}

impl GameLanguage {
    pub const ALL: [GameLanguage; 6] = [
        GameLanguage::Floppy,
        GameLanguage::French,
        GameLanguage::English,
        GameLanguage::German,
        GameLanguage::Spanish,
        GameLanguage::Italian,
    ];

    /// As `Config/slot.state` has it; card/System/external/psp-language.sh reads it too.
    pub fn key(self) -> &'static str {
        match self {
            GameLanguage::Floppy => "floppy",
            GameLanguage::French => "fr",
            GameLanguage::English => "en",
            GameLanguage::German => "de",
            GameLanguage::Spanish => "es",
            GameLanguage::Italian => "it",
        }
    }

    pub fn parse(s: &str) -> Option<GameLanguage> {
        GameLanguage::ALL.into_iter().find(|l| l.key() == s.trim())
    }

    pub fn step(self, right: bool) -> GameLanguage {
        let n = GameLanguage::ALL.len();
        let i = self as usize;
        GameLanguage::ALL[(i + if right { 1 } else { n - 1 }) % n]
    }

    /// The language itself, never `Floppy`.
    pub fn spoken(self, floppy: Language) -> GameLanguage {
        match (self, floppy) {
            (GameLanguage::Floppy, Language::French) => GameLanguage::French,
            (GameLanguage::Floppy, Language::English) => GameLanguage::English,
            (picked, _) => picked,
        }
    }

    /// Its English name, as PPSSPP and melonDS spell it.
    pub fn name(self) -> &'static str {
        match self {
            GameLanguage::French => "French",
            GameLanguage::Floppy | GameLanguage::English => "English",
            GameLanguage::German => "German",
            GameLanguage::Spanish => "Spanish",
            GameLanguage::Italian => "Italian",
        }
    }

    /// Its number in a DS's settings.
    pub fn ds(self) -> i32 {
        match self {
            GameLanguage::Floppy | GameLanguage::English => 1,
            GameLanguage::French => 2,
            GameLanguage::German => 3,
            GameLanguage::Italian => 4,
            GameLanguage::Spanish => 5,
        }
    }
}

static SPOKEN: AtomicU8 = AtomicU8::new(GameLanguage::English as u8);

/// What the next game starts in (Settings sets it, the cores read it).
pub fn set_game_language(picked: GameLanguage, floppy: Language) {
    SPOKEN.store(picked.spoken(floppy) as u8, Ordering::Relaxed);
}

/// Never `Floppy`.
pub fn game_language() -> GameLanguage {
    GameLanguage::ALL[usize::from(SPOKEN.load(Ordering::Relaxed))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_follow_floppy_until_a_language_is_picked() {
        assert_eq!(game_language(), GameLanguage::English);
        set_game_language(GameLanguage::default(), Language::French);
        assert_eq!(game_language(), GameLanguage::French);
        set_game_language(GameLanguage::Italian, Language::French);
        assert_eq!(game_language(), GameLanguage::Italian);
        set_game_language(GameLanguage::Floppy, Language::English);
        assert_eq!(game_language(), GameLanguage::English);
    }

    #[test]
    fn every_language_is_reached_both_ways_and_read_back() {
        for (i, l) in GameLanguage::ALL.into_iter().enumerate() {
            assert_eq!(l as usize, i);
            assert_eq!(l.step(true).step(false), l);
            assert_eq!(GameLanguage::parse(l.key()), Some(l));
        }
        assert_eq!(GameLanguage::parse("xx"), None);
    }
}
