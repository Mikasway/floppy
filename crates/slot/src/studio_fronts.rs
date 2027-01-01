//! The studio's Box Art row: the fronts a disc console's game can wear, tried on its shut case. The
//! choice is written when the studio closes.

use std::path::{Path, PathBuf};

use crate::art::front_choices::Front;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrontRow {
    fronts: Vec<Front>,
    at: Option<usize>,
    /// The file the game wears: none when its box has its title only.
    worn: Option<PathBuf>,
}

impl FrontRow {
    /// `fronts` starts with the worn one, when there is one.
    pub fn new(fronts: Vec<Front>, worn: Option<PathBuf>) -> FrontRow {
        let mut row = FrontRow { fronts, at: None, worn };
        row.reset();
        row
    }

    /// The servers answered: the front being tried stays the one shown.
    pub fn arrived(&mut self, fronts: Vec<Front>) {
        let tried = self.shown().map(|f| f.file.clone());
        self.fronts = fronts;
        self.at = tried.and_then(|file| self.fronts.iter().position(|f| f.file == file));
        if self.at.is_none() {
            self.reset();
        }
    }

    pub fn shown(&self) -> Option<&Front> {
        self.fronts.get(self.at?)
    }

    fn worn_at(&self) -> Option<usize> {
        self.fronts.iter().position(|f| Some(&f.file) == self.worn.as_ref())
    }

    pub fn reset(&mut self) {
        self.at = self.worn_at();
    }

    pub fn step(&mut self, forward: bool) {
        let count = self.fronts.len();
        if count == 0 {
            return;
        }
        self.at = Some(match (self.at, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        });
    }

    /// Whether there is another front to step to.
    pub fn has_others(&self) -> bool {
        self.fronts.len() > usize::from(self.at.is_some())
    }

    /// The front to put on the box: none when it is the one it wears.
    pub fn chosen(&self) -> Option<&Path> {
        let file = &self.shown()?.file;
        (Some(file) != self.worn.as_ref()).then_some(file)
    }

    /// The name of the front shown and its dot among the others.
    pub fn choice(&self) -> (&'static str, usize) {
        self.shown().map_or(("No Box Art", usize::MAX), |f| (f.name, self.at.unwrap_or(0)))
    }

    pub fn dots(&self) -> usize {
        match self.has_others() {
            true => self.fronts.len(),
            false => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(file: &str) -> Front {
        Front { file: file.into(), name: "European" }
    }

    #[test]
    fn the_front_being_tried_stays_when_the_servers_answer() {
        let mut row = FrontRow::new(vec![front("worn"), front("old")], Some("worn".into()));
        assert_eq!(row.chosen(), None);
        row.step(true);
        assert_eq!(row.chosen(), Some(Path::new("old")));
        row.arrived(vec![front("worn"), front("old"), front("new")]);
        assert_eq!((row.chosen(), row.dots()), (Some(Path::new("old")), 3));
        row.step(true);
        row.step(true);
        assert_eq!((row.chosen(), row.choice()), (None, ("European", 0)));
        row.step(false);
        assert_eq!(row.chosen(), Some(Path::new("new")));
        row.reset();
        assert_eq!(row.chosen(), None);
    }

    #[test]
    fn a_game_without_a_front_starts_on_none_and_can_take_one() {
        let mut row = FrontRow::default();
        row.step(true);
        assert!(row.chosen().is_none() && !row.has_others() && row.dots() == 0);
        row.arrived(vec![front("new")]);
        assert!(row.chosen().is_none() && row.has_others());
        row.step(false);
        assert_eq!(row.chosen(), Some(Path::new("new")));
        assert!(!row.has_others());
        row.reset();
        assert!(row.chosen().is_none());
    }
}
