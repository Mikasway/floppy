//! The wall of collections: the one shelf of the row for Favorites and every collection of the
//! player's. It has no game of its own. A opens a tile on the shelf it stands for, where B comes
//! back. A locked child has no wall: what they may open stays a shelf of the row, or their one shelf.

use slot_ui::{draw_wall, wall_tint, WallFront, WallKind, WallPlan, WallTile, BANNER_GAMES, TILE_GAMES};

use super::*;
use crate::collection_list::{CollectionList, NEW};

/// The key of the wall among the shelves, kept as the last shelf in front.
pub(super) const WALL_KEY: &str = "collections";
/// How a favorite is made, where there is none to show.
const NO_FAVORITE: &str = "Press Y on a game to add it";
/// How fast the wall slides to a line, and when it is there.
const SLIDE: f32 = 14.0;
const THERE: f32 = 0.5;

#[derive(Default)]
pub struct CollectionWall {
    /// On the place that makes a collection. Otherwise the tile is the last collection that was in
    /// front (`SlotState::collection`), or Favorites.
    on_new: bool,
    /// The column Up and Down keep.
    column: usize,
    first: usize,
    scroll: f32,
    faces: Vec<WallFaces>,
}

/// The pictures of a tile in sight.
#[derive(Clone, Copy, Default)]
pub struct WallFaces {
    pub at: usize,
    pub ground: Option<TexId>,
    pub front: Option<TexId>,
    pub cover: Option<TexId>,
}

/// A tile in sight, as the player reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallTileView {
    pub at: usize,
    pub kind: WallKind,
    pub name: String,
    /// The games of it that are on the card.
    pub count: usize,
    pub picked: bool,
    pub cover: Option<String>,
    pub tint: usize,
    pub size: (u32, u32),
    /// Where a cover goes.
    pub picture: (u32, u32),
}

impl WallTileView {
    pub fn front(&self) -> WallFront {
        let games = match (self.kind, self.count) {
            (WallKind::New, _) => String::new(),
            (_, 0) => slot_ui::i18n::tr("Empty").into_owned(),
            (_, 1) => slot_ui::i18n::tr("1 game").into_owned(),
            (_, n) => slot_ui::i18n::tr(&format!("{n} games")).into_owned(),
        };
        WallFront {
            kind: self.kind,
            name: match self.kind {
                WallKind::Collection => self.name.clone(),
                _ => slot_ui::i18n::tr(&self.name).into_owned(),
            },
            games,
            free: self.count == 0 && self.cover.is_none(),
            picked: self.picked,
            w: self.size.0,
            h: self.size.1,
        }
    }
}

pub struct WallView {
    pub tiles: Vec<WallTileView>,
}

impl App {
    pub(super) fn on_collection_wall(&self) -> bool {
        self.shelves[self.shelf_at].0 == Rack::Wall
    }

    /// The wall is in the row: there is something on it, and nobody it is closed to. While games are
    /// being checked the shelves are the row's own, as before: the wall has none to check.
    pub(super) fn wall_there(&self) -> bool {
        !self.kid_locked()
            && self.edit.is_none()
            && self.shelves.iter().any(|(rack, shelf)| match rack {
                Rack::Favorites => !shelf.carts.is_empty() && !self.shelf_is_hidden(*rack),
                Rack::Collection(_) => !self.shelf_is_hidden(*rack),
                _ => false,
            })
    }

    pub(super) fn wall_shown(&self) -> bool {
        self.on_collection_wall() && self.wall_there()
    }

    /// The wall, seen from a shelf that opens from it.
    pub(super) fn wall_above(&self) -> Option<usize> {
        let opened = matches!(self.shelves[self.shelf_at].0, Rack::Favorites | Rack::Collection(_));
        (opened && self.wall_there()).then(|| self.rack_at(Rack::Wall)).flatten()
    }

    /// Favorites first, then the collections by name. The new one comes after the last.
    fn wall_shelves(&self) -> Vec<usize> {
        (0..self.shelves.len())
            .filter(|&at| {
                let rack = self.shelves[at].0;
                matches!(rack, Rack::Favorites | Rack::Collection(_)) && !self.shelf_is_hidden(rack)
            })
            .collect()
    }

    fn wall_plan(&self, shelves: &[usize]) -> WallPlan {
        let banner = shelves.first().is_some_and(|&at| self.shelves[at].0 == Rack::Favorites);
        WallPlan::new(self.canvas(), banner, shelves.len() + 1)
    }

    fn wall_picked(&self, shelves: &[usize]) -> usize {
        if self.collection_wall.on_new {
            return shelves.len();
        }
        let want = self.state.collection.as_deref().unwrap_or("favorites");
        shelves.iter().position(|&at| self.rack_key(self.shelves[at].0) == want).unwrap_or(0)
    }

    fn pick_on_wall(&mut self, at: usize) {
        let shelves = self.wall_shelves();
        self.collection_wall.on_new = at >= shelves.len();
        if let Some(&shelf) = shelves.get(at) {
            let rack = self.shelves[shelf].0;
            self.state.collection = matches!(rack, Rack::Collection(_)).then(|| self.rack_key(rack));
            self.persist_soon();
        }
        let plan = self.wall_plan(&shelves);
        self.collection_wall.first = plan.first_line(self.collection_wall.first, at);
    }

    /// One tile on or back, round the wall.
    fn step_on_wall(&mut self, by: isize) {
        let shelves = self.wall_shelves();
        let to = (self.wall_picked(&shelves) as isize + by).rem_euclid(shelves.len() as isize + 1) as usize;
        self.collection_wall.column = self.wall_plan(&shelves).column_of(to);
        self.pick_on_wall(to);
    }

    fn step_wall_line(&mut self, down: bool) {
        let shelves = self.wall_shelves();
        let (plan, at) = (self.wall_plan(&shelves), self.wall_picked(&shelves));
        self.pick_on_wall(plan.step_line(at, self.collection_wall.column, down));
    }

    /// The wall in front, on the tile the player left it on.
    pub(super) fn open_wall(&mut self, wall: usize) {
        self.collection_wall.on_new = false;
        self.land_on(wall);
        self.note_shelf();
        self.seat_wall();
    }

    /// Straight to the tile picked, with no slide.
    pub(super) fn seat_wall(&mut self) {
        let shelves = self.wall_shelves();
        let (plan, at) = (self.wall_plan(&shelves), self.wall_picked(&shelves));
        let wall = &mut self.collection_wall;
        wall.column = plan.column_of(at);
        wall.first = plan.first_line(wall.first, at);
        wall.scroll = plan.scroll_to(wall.first);
    }

    pub(super) fn wall_input(&mut self, action: Action) {
        if !self.wall_there() {
            return self.leave_shut_wall();
        }
        match action {
            Action::PreviousShelf => self.switch_shelf(-1),
            Action::NextShelf => self.switch_shelf(1),
            Action::QuickMenu => self.open_quick_menu(),
            Action::PreviousCollection | Action::ShelfLeft | Action::GbaDown(Btn::Left) => self.step_on_wall(-1),
            Action::NextCollection | Action::ShelfRight | Action::GbaDown(Btn::Right) => self.step_on_wall(1),
            Action::GbaDown(Btn::Up) => self.step_wall_line(false),
            Action::GbaDown(Btn::Down) => self.step_wall_line(true),
            Action::GbaDown(Btn::A) | Action::Insert => self.open_wall_tile(),
            Action::GbaDown(Btn::Start) => self.open_wall_page(),
            _ => {}
        }
    }

    fn open_wall_tile(&mut self) {
        let shelves = self.wall_shelves();
        let Some(&at) = shelves.get(self.wall_picked(&shelves)) else {
            return self.name_from_the_wall();
        };
        if !self.shelves[at].1.carts.is_empty() {
            self.land_on(at);
            return self.note_shelf();
        }
        match self.shelves[at].0 {
            Rack::Collection(i) => {
                if let Some(name) = self.collection_shelves.shelf(i).map(|s| s.name.clone()) {
                    self.open_game_ticks(Some(name));
                    if self.kid_games.is_some() {
                        self.phase = Phase::QuickMenu { row: QuickRow::KidGames };
                    }
                }
            }
            _ => self.say_collection(slot_ui::i18n::tr(NO_FAVORITE).into_owned()),
        }
    }

    /// The page of the collection picked: its name, its cover, and taking it away.
    fn open_wall_page(&mut self) {
        let shelves = self.wall_shelves();
        let rack = shelves.get(self.wall_picked(&shelves)).map(|&at| self.shelves[at].0);
        let name = match rack {
            Some(Rack::Collection(i)) => self.collection_shelves.shelf(i).map(|s| s.name.clone()),
            _ => None,
        };
        let Some(name) = name else {
            return self.refuse();
        };
        let mut list = CollectionList::of_the_wall();
        list.open_about(name);
        self.collection_list = Some(list);
        self.phase = Phase::QuickMenu { row: QuickRow::Finished };
    }

    fn name_from_the_wall(&mut self) {
        if self.collections.len() >= slot_store::COLLECTIONS_MAX {
            return self.say_collection(slot_ui::i18n::tr(shelf_collections::FULL).into_owned());
        }
        self.collection_list = Some(CollectionList::of_the_wall());
        self.phase = Phase::QuickMenu { row: QuickRow::Finished };
        self.ask_collection_name(NEW);
    }

    /// The page and the keyboard opened from the wall go back to it: there is no list between them.
    pub(super) fn close_wall_page(&mut self) {
        let done = self.collection_list.as_ref().is_some_and(|l| l.game.is_none() && l.about().is_none());
        if done && self.keyboard.is_none() {
            self.collection_list = None;
            self.phase = Phase::Shelf;
            self.seat_wall();
        }
    }

    /// The collection just made from the wall is the one picked.
    pub(super) fn pick_made(&mut self, name: &str) {
        self.collection_wall.on_new = false;
        self.state.collection = Some(collection_key(name));
        self.persist();
    }

    pub(super) fn leave_shut_wall(&mut self) {
        if self.on_collection_wall() && self.edit.is_none() && !self.wall_there() {
            let to = match self.kid_one_shelf() {
                true => self.kid_shelf_at(),
                false => self.fallback_shelf(),
            };
            self.land_on(to);
            self.note_shelf();
        }
    }

    pub(super) fn wall_tick(&mut self, dt: f32) {
        self.leave_shut_wall();
        if !self.on_collection_wall() {
            return;
        }
        let shelves = self.wall_shelves();
        let (plan, at) = (self.wall_plan(&shelves), self.wall_picked(&shelves));
        let still = self.state.reduced_motion;
        let wall = &mut self.collection_wall;
        wall.first = plan.first_line(wall.first, at);
        let to = plan.scroll_to(wall.first);
        let left = to - wall.scroll;
        wall.scroll = match still || left.abs() < THERE {
            true => to,
            false => wall.scroll + left * (SLIDE * dt).min(1.0),
        };
    }

    /// The first games of a shelf to show on its tile. A gift is not given away there.
    fn wall_games(&self, shelf: usize) -> Vec<usize> {
        let (rack, row) = &self.shelves[shelf];
        let most = if *rack == Rack::Favorites { BANNER_GAMES } else { TILE_GAMES };
        let shown = |i: &usize| row.wrapped(*i).is_none() && !self.gifts.holds(row.carts[*i].platform, &row.carts[*i].stem);
        (0..row.carts.len()).filter(shown).take(most).collect()
    }

    fn wall_in_sight(&self, shelves: &[usize]) -> std::ops::Range<usize> {
        self.wall_plan(shelves).in_sight(self.collection_wall.scroll)
    }

    /// The games drawn on the wall when it is in front: their shelf, and their place on it.
    pub(super) fn wall_carts(&self) -> Vec<(usize, usize)> {
        if !self.wall_shown() {
            return Vec::new();
        }
        let shelves = self.wall_shelves();
        let plan = self.wall_plan(&shelves);
        self.wall_in_sight(&shelves)
            .filter(|&at| plan.games_in_sight(at, self.collection_wall.scroll))
            .filter_map(|at| shelves.get(at).copied())
            .filter(|&shelf| self.wall_cover(shelf).is_none())
            .flat_map(|shelf| self.wall_games(shelf).into_iter().map(move |i| (shelf, i)))
            .collect()
    }

    /// The cover the player gave the collection, or the picture that has its name.
    fn wall_cover(&self, shelf: usize) -> Option<String> {
        let Rack::Collection(i) = self.shelves[shelf].0 else { return None };
        let name = &self.collection_shelves.shelf(i)?.name;
        self.cover_of(name).or_else(|| self.wallpaper_of(name))
    }

    /// What is in sight on the wall, when it is in front.
    pub fn wall_view(&self) -> Option<WallView> {
        if !self.wall_shown() {
            return None;
        }
        let shelves = self.wall_shelves();
        let (plan, picked) = (self.wall_plan(&shelves), self.wall_picked(&shelves));
        let collections = shelves.iter().filter(|&&at| self.shelves[at].0 != Rack::Favorites).count();
        let before = shelves.len() - collections;
        let tiles = self.wall_in_sight(&shelves).map(|at| {
            let rect = plan.rect(at, 0.0);
            let shelf = shelves.get(at).copied();
            let kind = match shelf.map(|s| self.shelves[s].0) {
                None => WallKind::New,
                Some(Rack::Favorites) => WallKind::Favorites,
                Some(_) => WallKind::Collection,
            };
            let [.., pw, ph] = WallPlan::picture(rect);
            WallTileView {
                at,
                kind,
                name: shelf.map_or(NEW, |s| self.rack_name(self.shelves[s].0)).to_string(),
                count: shelf.map_or(0, |s| self.shelves[s].1.carts.len()),
                picked: at == picked,
                cover: shelf.and_then(|s| self.wall_cover(s)),
                tint: wall_tint(kind, at.saturating_sub(before)),
                size: (rect[2] as u32, rect[3] as u32),
                picture: (pw as u32, ph as u32),
            }
        });
        Some(WallView { tiles: tiles.collect() })
    }

    pub fn set_wall_faces(&mut self, faces: Vec<WallFaces>) {
        self.collection_wall.faces = faces;
    }

    pub(super) fn draw_collection_wall(&self, out: &mut Vec<Draw>) {
        let shelves = self.wall_shelves();
        let (plan, scroll) = (self.wall_plan(&shelves), self.collection_wall.scroll);
        let sight: Vec<(usize, Option<usize>, Vec<usize>)> = self
            .wall_in_sight(&shelves)
            .map(|at| (at, shelves.get(at).copied()))
            .map(|(at, shelf)| (at, shelf, shelf.map_or(Vec::new(), |s| self.wall_games(s))))
            .collect();
        let shake = self.shelf_shake().round();
        let tiles: Vec<WallTile> = sight
            .iter()
            .map(|(at, shelf, games)| {
                let faces = self.collection_wall.faces.iter().find(|f| f.at == *at).copied().unwrap_or_default();
                let [x, y, w, h] = plan.rect(*at, scroll);
                WallTile {
                    rect: [x + shake, y, w, h],
                    banner: shelf.is_some_and(|s| self.shelves[s].0 == Rack::Favorites),
                    games: shelf.map(|s| (&self.shelves[s].1, games.as_slice())),
                    cover: faces.cover,
                    ground: faces.ground,
                    front: faces.front,
                }
            })
            .collect();
        draw_wall(&plan, scroll, &tiles, out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
    }
}
