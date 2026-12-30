//! The games of the card in a list to tick: those a parent picks one by one for the child, opened
//! from Settings and kept as the collection [`KID_GAMES`], or those of an empty collection, opened
//! from the wall. With Kid Shelf on it, a locked child has these games and no
//! other. An invite keeps to the child's one shelf, this one or another.

use std::collections::HashMap;

use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{
    clean_label, make_collection, put_in_collection, read_collections, Collection, NotMade, Platform, KID_GAMES,
    KID_SHELF_ALL, KID_SHELF_PICKED,
};
use slot_ui::QuickRow;

use super::shelf_collections::FULL;
use super::{App, Phase};
use crate::collection_list::TickRow;
use crate::collection_shelves::collection_key;

/// How far L1 and R1 jump.
const PAGE: usize = 6;

/// The open list: the games of the card, by title, and the row picked.
pub(super) struct KidGames {
    /// The collection they go in, opened from the wall. None for the child's.
    of: Option<String>,
    games: Vec<(Platform, String)>,
    rows: Vec<TickRow>,
    at: usize,
}

impl KidGames {
    /// The row a press goes to. Left and right go to the next letter.
    fn moved(&self, btn: Btn) -> usize {
        let (at, last) = (self.at, self.rows.len() - 1);
        let letter = |i: usize| self.rows[i].label.chars().next().map(|c| c.to_lowercase().to_string());
        match btn {
            Btn::Up => at.checked_sub(1).unwrap_or(last),
            Btn::Down => if at == last { 0 } else { at + 1 },
            Btn::L1 => at.saturating_sub(PAGE),
            Btn::R1 => (at + PAGE).min(last),
            Btn::Right => (at..=last).find(|&i| letter(i) != letter(at)).unwrap_or(last),
            Btn::Left => {
                let before = (0..at).rev().find(|&i| letter(i) != letter(at)).unwrap_or(0);
                (0..=before).rev().take_while(|&i| letter(i) == letter(before)).last().unwrap_or(0)
            }
            _ => at,
        }
    }
}

impl App {
    /// The parent's list. A name in other capitals is the same file on the card.
    fn kid_collection(&self) -> Option<&Collection> {
        self.collections.iter().find(|c| c.name.eq_ignore_ascii_case(KID_GAMES))
    }

    /// The collection the open list ticks.
    fn ticked_collection(&self) -> Option<&Collection> {
        match self.kid_games.as_ref().and_then(|list| list.of.as_ref()) {
            Some(name) => self.collections.iter().find(|c| c.name == *name),
            None => self.kid_collection(),
        }
    }

    pub(super) fn kid_picked(&self) -> bool {
        self.state.kid_shelf == KID_SHELF_PICKED
    }

    /// A locked child has the games of one shelf and no other. All Games is every shelf.
    pub(super) fn kid_held_to_shelf(&self) -> bool {
        self.kid_one_shelf() && self.state.kid_shelf != KID_SHELF_ALL
    }

    /// An invite to this game is not for the child: it is off the one shelf they have.
    pub(super) fn kid_kept_from(&self, stem: &str, platform: Platform) -> bool {
        self.kid_held_to_shelf() && self.invite_seat(stem, platform).is_none()
    }

    /// The key of the child's one shelf on the wall. No shelf has the empty one.
    pub(super) fn kid_shelf_key(&self) -> String {
        match self.kid_picked() {
            true => self.kid_collection().map(|c| collection_key(&c.name)).unwrap_or_default(),
            false => self.state.kid_shelf.clone(),
        }
    }

    pub(super) fn open_kid_games(&mut self) {
        self.open_game_ticks(None);
    }

    pub(super) fn open_game_ticks(&mut self, of: Option<String>) {
        let mut games: Vec<(String, Platform, String)> =
            self.carts().map(|c| (clean_label(&c.stem), c.platform, c.stem.clone())).collect();
        if games.is_empty() {
            return self.refuse();
        }
        games.sort_by_cached_key(|(title, platform, stem)| (title.to_lowercase(), platform.dir_name(), stem.clone()));
        let mut same: HashMap<(&str, Platform), usize> = HashMap::new();
        for (title, platform, _) in &games {
            *same.entry((title, *platform)).or_default() += 1;
        }
        let rows = games
            .iter()
            .map(|(title, platform, stem)| {
                // Two versions of a game are told apart by the whole name of their files.
                let name = if same[&(title.as_str(), *platform)] > 1 { stem } else { title };
                TickRow { label: format!("{name} ({})", platform.dir_name()), count: None, on: Some(false) }
            })
            .collect();
        let games = games.into_iter().map(|(_, platform, stem)| (platform, stem)).collect();
        self.kid_games = Some(KidGames { of, games, rows, at: 0 });
        self.tick_kid_games();
    }

    /// The boxes as the collection is.
    fn tick_kid_games(&mut self) {
        let picked: std::collections::HashSet<(Platform, String)> = self
            .ticked_collection()
            .map(|c| c.games.iter().map(|g| (g.platform, g.stem.clone())).collect())
            .unwrap_or_default();
        if let Some(list) = &mut self.kid_games {
            for (row, game) in list.rows.iter_mut().zip(&list.games) {
                row.on = Some(picked.contains(game));
            }
        }
    }

    // ponytail: every row is copied at each picture; hand over the ones on screen if a card of
    // thousands of games makes the list slow.
    pub(super) fn kid_games_view(&self) -> Option<(Vec<TickRow>, usize)> {
        self.kid_games.as_ref().map(|list| (list.rows.clone(), list.at))
    }

    pub(super) fn kid_games_input(&mut self, action: Action) {
        let Some(list) = &mut self.kid_games else {
            return;
        };
        match action {
            Action::GbaDown(Btn::A) => self.turn_kid_game(),
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                if list.of.is_some() {
                    self.phase = Phase::Shelf;
                }
                self.kid_games = None;
            }
            Action::GbaDown(btn) => list.at = list.moved(btn),
            _ => {}
        }
    }

    /// Lets the child have the game, or takes it back. The card refusing, nothing changes.
    fn turn_kid_game(&mut self) {
        let (Some(list), Some(root)) = (&self.kid_games, self.root.clone()) else {
            return;
        };
        let (platform, stem) = list.games[list.at].clone();
        let inside = list.rows[list.at].on == Some(true);
        let gone = list.of.is_some();
        let mut refused = None;
        let done = self.held_saves.card_in().and_then(|()| match self.ticked_collection() {
            Some(had) => put_in_collection(&root, &had.name, platform, &stem, !inside),
            // The page took it away meanwhile.
            None if gone => {
                refused = Some("Collection not saved");
                Err(std::io::ErrorKind::NotFound.into())
            }
            None => match make_collection(&root, KID_GAMES, platform, &stem) {
                Ok(()) => slot_store::read_collection(&root, KID_GAMES),
                Err(NotMade::Card(e)) => Err(e),
                // The card is not at fault: too many collections, or a list that does not read.
                Err(why) => {
                    refused = Some(if matches!(why, NotMade::Full) { FULL } else { "Collection not saved" });
                    Err(std::io::ErrorKind::InvalidData.into())
                }
            },
        });
        if let Some(why) = refused {
            return self.say_collection(slot_ui::i18n::tr(why).into_owned());
        }
        if self.collection_written(done) {
            self.collections = read_collections(&root);
            self.install_collections();
            self.tick_kid_games();
        }
    }

    /// The list goes with its place in the menu, whatever took it away.
    pub(super) fn kid_games_tick(&mut self) {
        if !matches!(self.phase, Phase::QuickMenu { row: QuickRow::KidGames }) {
            self.kid_games = None;
        }
    }

    pub(super) fn draw_kid_games(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let faces = &self.collection_faces;
        let (Some(list), Some(boxes)) = (&self.kid_games, faces.boxes) else {
            return slot_ui::draw_menu_ground(self.canvas(), ground, out);
        };
        if list.at >= faces.lines.len() {
            return slot_ui::draw_menu_ground(self.canvas(), ground, out);
        }
        slot_ui::CheckList {
            lines: &faces.lines,
            boxes,
            selected: list.at,
            pointer: self.quick_menu_faces.as_ref().map(|q| q.name_pointer),
            ground,
            canvas: self.canvas(),
        }
        .draw(out);
    }

    pub(super) fn draw_kid_games_legends(&self, back: (slot_gfx::TexId, u32), y: f32, out: &mut Vec<Draw>) {
        self.draw_side_legend(back, false, y, out);
        if let Some(legends) = self.collection_faces.legends {
            self.draw_side_legend(legends[usize::from(self.light())][1], true, y, out);
        }
    }
}
