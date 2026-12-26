//! The kept copies of the game in front, and the one the player puts back. The card is read and
//! written beside the screen: `Backups` can hold a lot, on a slow card.

use std::io::{Error, Result};
use std::path::Path;
use std::thread::JoinHandle;

use slot_store::Cart;
use slot_ui::{SaveList, SaveRow};

use crate::save_restore::folders::Why;
use crate::save_restore::list::{give_back, list, Listed};
use crate::save_restore::Origin;

enum Work {
    Reads(JoinHandle<Listed>),
    Gives(JoinHandle<Result<()>>),
}

/// What came of it, for who opened it.
#[derive(Debug)]
pub enum Done {
    /// There is a list to show.
    Listed,
    Empty(Option<Why>),
    Given(Result<()>),
}

pub struct CopiesScreen {
    cart: Cart,
    /// The copy of each row but the first, the save in place.
    ids: Vec<String>,
    shown: Option<SaveList>,
    work: Option<Work>,
}

impl CopiesScreen {
    pub fn open(root: &Path, cart: Cart) -> Result<CopiesScreen> {
        let (from, of) = (root.to_path_buf(), cart.clone());
        let work = std::thread::Builder::new().name("save-copies".into());
        let work = Work::Reads(work.spawn(move || list(&from, &of))?);
        Ok(CopiesScreen { cart, ids: Vec::new(), shown: None, work: Some(work) })
    }

    /// `None` while the card is read.
    pub fn shown(&self) -> Option<&SaveList> {
        self.shown.as_ref()
    }

    /// The card is read or written: nothing can be pressed.
    pub fn working(&self) -> bool {
        self.work.is_some()
    }

    /// Whether the row picked is a copy: the first is the save in place.
    pub fn on_copy(&self) -> bool {
        self.shown.as_ref().is_some_and(|list| list.picked > 0)
    }

    pub(crate) fn step(&mut self, down: bool) {
        if let Some(list) = &mut self.shown {
            list.picked = match down {
                true => (list.picked + 1).min(list.rows.len() - 1),
                false => list.picked.saturating_sub(1),
            };
        }
    }

    /// Puts the copy picked back. Nothing on the row of the save in place.
    pub(crate) fn put_back(&mut self, root: &Path) -> Result<()> {
        let picked = self.shown.as_ref().map_or(0, |list| list.picked);
        let Some(id) = picked.checked_sub(1).and_then(|at| self.ids.get(at)).cloned() else {
            return Ok(());
        };
        let (root, cart) = (root.to_path_buf(), self.cart.clone());
        let work = std::thread::Builder::new().name("save-copies".into());
        self.work = Some(Work::Gives(work.spawn(move || give_back(&root, &cart, &id))?));
        Ok(())
    }

    /// What the work came to, once it is over. `date` says a time as the console does, `None`
    /// when it cannot be right.
    pub(crate) fn done(&mut self, date: impl Fn(u64) -> Option<String>) -> Option<Done> {
        let over = |w: &mut Work| match w {
            Work::Reads(w) => w.is_finished(),
            Work::Gives(w) => w.is_finished(),
        };
        Some(match self.work.take_if(over)? {
            Work::Reads(work) => match work.join() {
                Ok(listed) if listed.copies.is_empty() => Done::Empty(listed.why),
                Ok(listed) => {
                    self.show(listed, date);
                    Done::Listed
                }
                Err(_) => Done::Given(Err(stopped())),
            },
            Work::Gives(work) => Done::Given(joined(work)),
        })
    }

    fn show(&mut self, listed: Listed, date: impl Fn(u64) -> Option<String>) {
        let here = match listed.here {
            Some(time) => date(time),
            None => Some(slot_ui::i18n::tr("No save").into_owned()),
        };
        let copies = listed.copies.iter();
        let copies = copies.map(|c| SaveRow { name: before(c.origin), date: date(c.time) });
        let rows = [SaveRow { name: "In place", date: here }].into_iter().chain(copies).collect();
        self.ids = listed.copies.into_iter().map(|c| c.id).collect();
        let game = slot_store::clean_label(&self.cart.stem);
        self.shown = Some(SaveList { game, rows, picked: 0 });
    }

    /// The screen goes; a save being put back is waited for.
    pub(crate) fn leave(self) {
        if let Some(Work::Gives(work)) = self.work {
            if let Err(e) = joined(work) {
                eprintln!("slot: copies: not given back: {e}");
            }
        }
    }
}

fn joined(work: JoinHandle<Result<()>>) -> Result<()> {
    work.join().unwrap_or_else(|_| Err(stopped()))
}

fn stopped() -> Error {
    Error::other("it stopped half way")
}

fn before(origin: Origin) -> &'static str {
    match origin {
        Origin::Sync => "Before a sync",
        Origin::Web => "Before an upload",
        Origin::Load => "Before a state",
        Origin::Link => "Before a link",
        Origin::Restore => "Before put back",
        Origin::Console => "By the console",
        Origin::Play => "Before playing",
    }
}
