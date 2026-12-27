//! The short list that puts a game in the player's collections, open over the shelf (Y held). The
//! last row makes a new one. START on a collection opens its page, to rename or delete it.

use slot_input::{Action, Btn};
use slot_store::Platform;
use slot_ui::{
    delete_legends, footer_ink, message_detail_face, message_title_face, studio_legend, StudioGlyph, UndoFace,
};

use crate::prompt_faces::prompt_faces;

pub const NEW: &str = "New Collection";
pub const HINT: &str = "START creates the collection";
pub const RENAME: &str = "Rename";
pub const RENAME_HINT: &str = "START renames the collection";
/// The rows of a collection's page.
pub const ACTS: [&str; 2] = [RENAME, "Delete"];
/// How far L1 and R1 jump in a long list.
const PAGE: usize = 6;

/// A row of a list to tick, as [`crate::auto_collection_faces`] draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickRow {
    pub label: String,
    pub count: Option<usize>,
    /// None when there is nothing to tick.
    pub on: Option<bool>,
}

/// The page of a collection, known by its name: its place in the list can change meanwhile.
struct About {
    name: String,
    /// The row of [`ACTS`].
    at: usize,
    /// Whether to delete it is being asked.
    asks: bool,
}

pub struct CollectionList {
    pub platform: Platform,
    pub stem: String,
    at: usize,
    about: Option<About>,
}

/// What a press asks of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    /// The collection of this place.
    Turn(usize),
    /// The page of the collection of this place.
    About(usize),
    Make,
    Rename(String),
    Delete(String),
    Close,
}

impl CollectionList {
    pub fn open(platform: Platform, stem: String) -> CollectionList {
        CollectionList { platform, stem, at: 0, about: None }
    }

    /// The row picked, the one that makes a collection coming after the `made` ones.
    pub fn at(&self, made: usize) -> usize {
        match &self.about {
            Some(about) => about.at,
            None => self.at.min(made),
        }
    }

    /// Back on the list, on this row.
    pub fn pick(&mut self, at: usize) {
        self.at = at;
        self.about = None;
    }

    pub fn open_about(&mut self, name: String) {
        self.about = Some(About { name, at: 0, asks: false });
    }

    /// The collection whose page is open.
    pub fn about(&self) -> Option<&str> {
        self.about.as_ref().map(|a| a.name.as_str())
    }

    pub fn asks(&self) -> bool {
        self.about.as_ref().is_some_and(|a| a.asks)
    }

    pub fn input(&mut self, action: Action, made: usize) -> Asked {
        if action == Action::QuickMenu {
            return Asked::Close;
        }
        if self.about.is_some() {
            return self.about_input(action);
        }
        let (at, count) = (self.at(made), made + 1);
        self.at = match action {
            Action::GbaDown(Btn::Up) => (at + count - 1) % count,
            Action::GbaDown(Btn::Down) => (at + 1) % count,
            Action::GbaDown(Btn::L1) => at.saturating_sub(PAGE),
            Action::GbaDown(Btn::R1) => (at + PAGE).min(made),
            Action::GbaDown(Btn::A) if at < made => return Asked::Turn(at),
            Action::GbaDown(Btn::Start) if at < made => return Asked::About(at),
            Action::GbaDown(Btn::A) => return Asked::Make,
            Action::GbaDown(Btn::B) => return Asked::Close,
            _ => return Asked::Nothing,
        };
        Asked::Nothing
    }

    fn about_input(&mut self, action: Action) -> Asked {
        let Some(about) = &mut self.about else {
            return Asked::Nothing;
        };
        match action {
            Action::GbaDown(Btn::X) if about.asks => return Asked::Delete(about.name.clone()),
            Action::GbaDown(Btn::B) if about.asks => about.asks = false,
            _ if about.asks => {}
            Action::GbaDown(Btn::Up | Btn::Down) => about.at = (about.at + 1) % ACTS.len(),
            Action::GbaDown(Btn::A) if ACTS[about.at] == RENAME => return Asked::Rename(about.name.clone()),
            Action::GbaDown(Btn::A) => about.asks = true,
            Action::GbaDown(Btn::B) => self.about = None,
            _ => {}
        }
        Asked::Nothing
    }
}

/// START, too wide for the footer beside Back: it stands at the top of the list, always dark.
pub fn options_legend() -> UndoFace {
    studio_legend(StudioGlyph::Start, "Options", footer_ink(false), true)
}

/// Whether to delete the collection.
pub fn delete_faces() -> Vec<UndoFace> {
    let lines = vec![message_title_face("Delete this collection?"), message_detail_face("Its games stay on the card.")];
    prompt_faces(lines, delete_legends)
}
