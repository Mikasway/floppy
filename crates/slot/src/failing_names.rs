//! Whose turn it is on the alarm, when more than one file did not make it to the card.

use slot_input::Millis;
use slot_store::clean_label;

/// A file, and why it is not on the card.
pub type Named = (String, &'static str);

/// The game `stem` as the alarm names it. What ends it in brackets stays: a patched version is not
/// its original, and each has its own save.
pub fn game(stem: &str) -> String {
    let name = clean_label(stem);
    match stem.rfind(" [").map(|at| &stem[at..]) {
        Some(version) if stem.ends_with(']') && name != stem => name + version,
        _ => name,
    }
}

const TURN_MS: Millis = 4_000;

#[derive(Default)]
pub struct FailingNames {
    /// The file of the one shown.
    shown: Option<String>,
    /// Where it was among the others, for the next one to follow should it go.
    at: usize,
    since: Millis,
}

impl FailingNames {
    /// The one of `all` whose turn it is, the one that follows when it has just gone.
    pub fn pick(&self, all: &[Named]) -> Option<Named> {
        all.get(self.place(all)).cloned()
    }

    /// Gives the next one its turn once this one had its own.
    pub fn tick(&mut self, all: &[Named], now: Millis) {
        let mut at = self.place(all);
        let file = |at: usize| all.get(at).map(|(file, _)| file.clone());
        if file(at) != self.shown {
            self.since = now;
        } else if now.saturating_sub(self.since) >= TURN_MS {
            at = if at + 1 < all.len() { at + 1 } else { 0 };
            self.since = now;
        }
        self.shown = file(at);
        self.at = at;
    }

    fn place(&self, all: &[Named]) -> usize {
        let Some(shown) = &self.shown else {
            return 0;
        };
        // Why it failed may have changed since: it is still the one shown.
        let still = all.iter().position(|(file, _)| file == shown);
        still.unwrap_or(if self.at < all.len() { self.at } else { 0 })
    }
}
