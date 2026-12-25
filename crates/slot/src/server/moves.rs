//! What the page does to the games' names while it is open, in order. An application that holds
//! lists the card refused has it kept, to do the same to them once the page is closed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use slot_store::{Platform, Recent};

/// A game renamed, or with no new name deleted with all it left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Move {
    pub platform: Platform,
    pub from: String,
    pub to: Option<String>,
}

impl Move {
    /// As `refs` does to the lists on the card.
    pub fn apply(&self, list: &mut Vec<Recent>) {
        let it = |r: &Recent| r.platform == self.platform && r.stem == self.from;
        let Some(to) = &self.to else {
            return list.retain(|r| !it(r));
        };
        for r in list.iter_mut().filter(|r| it(r)) {
            r.stem.clone_from(to);
        }
        let mut seen = HashSet::new();
        list.retain(|r| seen.insert(r.clone()));
    }
}

/// The cards whose moves are kept.
fn kept() -> MutexGuard<'static, HashMap<PathBuf, Vec<Move>>> {
    static KEPT: LazyLock<Mutex<HashMap<PathBuf, Vec<Move>>>> = LazyLock::new(Mutex::default);
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// At each opening of the page: from none, or not at all.
pub(crate) fn keep_moves(root: &Path, keep: bool) {
    match keep {
        true => kept().insert(root.to_owned(), Vec::new()),
        false => kept().remove(root),
    };
}

pub(super) fn note(root: &Path, platform: Platform, from: &str, to: Option<&str>) {
    if let Some(moves) = kept().get_mut(root) {
        moves.push(Move { platform, from: from.to_owned(), to: to.map(str::to_owned) });
    }
}

/// Once the page is closed.
pub(crate) fn take_moves(root: &Path) -> Vec<Move> {
    kept().remove(root).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_are_kept_in_order_from_the_opening_and_only_when_asked() {
        let (root, other) = (Path::new("moves/one"), Path::new("moves/other"));
        note(root, Platform::Gba, "Before", None);
        assert_eq!(take_moves(root), vec![]);
        keep_moves(root, true);
        note(root, Platform::Gba, "Last time", None);
        keep_moves(root, true);
        note(root, Platform::Gba, "A", None);
        note(other, Platform::Gba, "C", None);
        note(root, Platform::Gba, "B", Some("A"));
        let named = |from: &str, to: Option<&str>| Move {
            platform: Platform::Gba,
            from: from.into(),
            to: to.map(Into::into),
        };
        assert_eq!(take_moves(root), vec![named("A", None), named("B", Some("A"))]);
        assert_eq!(take_moves(root), vec![]);
        assert_eq!(take_moves(other), vec![]);
        keep_moves(root, true);
        keep_moves(root, false);
        note(root, Platform::Gba, "D", None);
        assert_eq!(take_moves(root), vec![]);
    }

    #[test]
    fn a_move_touches_its_console_alone_and_leaves_a_game_once() {
        let game = |platform, stem: &str| Recent { platform, stem: stem.into() };
        let mut list = vec![
            game(Platform::Gba, "A"),
            game(Platform::Gb, "A"),
            game(Platform::Gba, "B"),
        ];
        let to_b = Move { platform: Platform::Gba, from: "A".into(), to: Some("B".into()) };
        to_b.apply(&mut list);
        assert_eq!(list, vec![game(Platform::Gba, "B"), game(Platform::Gb, "A")]);
    }
}
