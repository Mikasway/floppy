//! The question asked when a game is started that two consoles played each on its own: the save
//! in place, or the one of this console. Nothing changes on the card before the answer.

use std::io::{Error, Result};
use std::path::Path;
use std::thread::JoinHandle;

use slot_store::Cart;
use slot_ui::SaveWords;

use crate::save_choice::settle::{settle, Pick};
use crate::save_choice::{sfo, Choice};
use crate::sync::files::mtime_of;

pub struct SaveQuestion {
    game: String,
    /// The game being started, and whether it is from its save rather than its resume state.
    cart: Cart,
    pub(crate) clean: bool,
    picked: Pick,
    words: SaveWords,
    work: Option<JoinHandle<Result<()>>>,
}

impl SaveQuestion {
    /// `date` says a time as the console does, `None` when it cannot be right.
    pub fn new(
        root: &Path,
        choice: &Choice,
        cart: Cart,
        clean: bool,
        date: impl Fn(u64) -> Option<String>,
    ) -> Self {
        let there = choice.files.iter().filter_map(|f| {
            let meta = std::fs::metadata(root.join(&f.path)).ok()?;
            Some(mtime_of(&meta))
        });
        let words = SaveWords {
            game: psp_title(root, choice),
            from: choice.from_name.clone(),
            dates: [there.max().and_then(&date), date(choice.mine_time)],
        };
        SaveQuestion {
            game: choice.game.clone(),
            cart,
            clean,
            picked: Pick::InPlace,
            words,
            work: None,
        }
    }

    pub fn words(&self) -> &SaveWords {
        &self.words
    }

    pub fn picked(&self) -> Pick {
        self.picked
    }

    /// The answer is being carried out: nothing can be pressed.
    pub fn working(&self) -> bool {
        self.work.is_some()
    }

    /// Whether `cart` is the game being started: a patched one has the file of its original.
    pub(crate) fn is_for(&self, cart: &Cart) -> bool {
        self.cart.rom == cart.rom && self.cart.stem == cart.stem
    }

    pub(crate) fn point(&mut self, pick: Pick) {
        self.picked = pick;
    }

    /// Carries the answer out beside the screen: a save folder can hold megabytes.
    pub(crate) fn answer(&mut self, root: &Path) -> Result<()> {
        let (root, game, pick) = (root.to_path_buf(), self.game.clone(), self.picked);
        let work = std::thread::Builder::new().name("save-choice".into());
        self.work = Some(work.spawn(move || settle(&root, &game, pick))?);
        Ok(())
    }

    /// How it went, once it is over.
    pub(crate) fn done(&mut self) -> Option<Result<()>> {
        let work = self.work.take_if(|w| w.is_finished())?;
        Some(joined(work))
    }

    /// The question goes without an answer; one already given is carried out to its end.
    pub(crate) fn leave(self) {
        if let Some(Err(e)) = self.work.map(joined) {
            eprintln!("slot: save choice: {}: still waits: {e}", self.game);
        }
    }
}

fn joined(work: JoinHandle<Result<()>>) -> Result<()> {
    work.join().unwrap_or_else(|_| Err(Error::other("it stopped half way")))
}

/// Which PSP game the save is of: it is asked at the first one started, which may be another.
/// Never its disc id, which says nothing to a player: "unknown" when its title does not read.
fn psp_title(root: &Path, choice: &Choice) -> Option<String> {
    choice.game.strip_prefix(crate::save_choice::PSP)?;
    let sfo = choice.files.iter().filter(|f| f.path.to_ascii_uppercase().ends_with("/PARAM.SFO"));
    let title = sfo.flat_map(|f| [&f.path, &f.copy]).find_map(|p| sfo::title_in(&root.join(p)));
    let shown = title.map(|t| slot_ui::drawable(&t)).unwrap_or_default();
    // A title in letters the console does not have leaves a digit or a dash.
    match shown.chars().filter(|c| c.is_alphabetic()).count() {
        0 | 1 => Some(slot_ui::i18n::tr("Unknown PSP game").into_owned()),
        _ => Some(shown),
    }
}
