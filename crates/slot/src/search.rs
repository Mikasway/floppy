//! Finding a game by its title, across the shelves: what was typed, the games it found and the
//! one chosen. A game is kept by its console and name, never by its place: a sync, or games
//! come from RomM, can change the shelves while the list is open.

use std::collections::BTreeMap;
use std::time::Instant;

use slot_store::{clean_label, sort_key, Cart, Platform, TitleIndex};
use slot_ui::{Canvas, Draw, MenuGround, NetFace, NetLine, NetworkList, TexId};

pub const TITLE: &str = "Search";
pub const HINT: &str = "Game title";
pub const NOTHING: &str = "No games found";

/// A page of the list, as in the cheat list.
const PAGE: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub platform: Platform,
    pub stem: String,
}

/// A row as drawn: the title, and the console under it with what tells two versions apart.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Row {
    pub title: String,
    pub place: String,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
}

struct List {
    games: Vec<(Found, Row)>,
    selected: usize,
}

#[derive(Default)]
pub struct Faces {
    pub lines: Vec<NetLine>,
    /// Back and Show for the footer, dark then light.
    pub legends: Option<[[(TexId, u32); 2]; 2]>,
}

#[derive(Default)]
pub struct Search {
    text: String,
    list: Option<List>,
    faces: Faces,
}

/// The games of `wall` that `text` finds, best first, each once.
pub fn find<'a>(wall: impl Iterator<Item = &'a Cart>, text: &str) -> Vec<&'a Cart> {
    let start = Instant::now();
    let games: BTreeMap<_, &Cart> = wall
        .map(|c| ((sort_key(&c.stem), c.platform as u8, c.stem.as_str()), c))
        .collect();
    let games: Vec<&Cart> = games.into_values().collect();
    let index = TitleIndex::new(games.iter().map(|c| c.stem.as_str()));
    let ready = start.elapsed();
    let found: Vec<&Cart> = index.find(text).into_iter().map(|at| games[at]).collect();
    eprintln!(
        "slot: search: {} games read in {:.1} ms, {} found in {:.1} ms",
        games.len(),
        ready.as_secs_f32() * 1_000.0,
        found.len(),
        (start.elapsed() - ready).as_secs_f32() * 1_000.0,
    );
    found
}

fn row(cart: &Cart) -> Row {
    let mut place = cart.platform.name().to_string();
    if !cart.tags.is_empty() {
        place.push_str(" \u{b7} ");
        place.push_str(&cart.tags.join(", "));
    }
    Row {
        title: clean_label(&cart.stem),
        place,
    }
}

impl Search {
    pub fn open(&mut self, text: String, found: &[&Cart]) {
        let games = found
            .iter()
            .map(|c| {
                let game = Found {
                    platform: c.platform,
                    stem: c.stem.clone(),
                };
                (game, row(c))
            })
            .collect();
        self.text = text;
        self.list = Some(List { games, selected: 0 });
    }

    /// Closes the list and gives back what was typed.
    pub fn close(&mut self) -> String {
        self.list = None;
        std::mem::take(&mut self.text)
    }

    pub fn list_open(&self) -> bool {
        self.list.is_some()
    }

    pub fn chosen(&self) -> Option<Found> {
        let list = self.list.as_ref()?;
        list.games.get(list.selected).map(|(game, _)| game.clone())
    }

    pub fn step(&mut self, step: Step) {
        let Some(list) = &mut self.list else {
            return;
        };
        let count = list.games.len().max(1);
        list.selected = match step {
            Step::Up => (list.selected + count - 1) % count,
            Step::Down => (list.selected + 1) % count,
            Step::PageUp => list.selected.saturating_sub(PAGE),
            Step::PageDown => (list.selected + PAGE).min(count - 1),
        };
    }

    /// How many rows the open list has, and the one chosen.
    pub fn place(&self) -> Option<(usize, usize)> {
        self.list.as_ref().map(|l| (l.games.len(), l.selected))
    }

    pub fn rows(&self, start: usize, len: usize) -> Vec<Row> {
        let games = self.list.as_ref().map_or(&[][..], |l| &l.games);
        games
            .iter()
            .skip(start)
            .take(len)
            .map(|(_, row)| row.clone())
            .collect()
    }

    pub fn set_faces(&mut self, faces: Faces) {
        self.faces = faces;
    }

    pub fn legends(&self, light: bool) -> Option<[(TexId, u32); 2]> {
        self.faces.legends.map(|l| l[light as usize])
    }

    /// The list, `shake` px aside while it refuses a game no longer there.
    pub fn draw(
        &self,
        canvas: Canvas,
        pointer: Option<NetFace>,
        ground: Option<MenuGround>,
        shake: f32,
        out: &mut Vec<Draw>,
    ) {
        let from = out.len();
        slot_ui::draw_menu_ground(canvas, ground, out);
        let Some((count, selected)) = self.place().filter(|p| p.0 == self.faces.lines.len()) else {
            return;
        };
        let rows = out.len();
        out.truncate(from);
        debug_assert!(selected < count);
        NetworkList {
            lines: &self.faces.lines,
            icons: None,
            selected,
            message: None,
            pointer,
            ground,
            canvas,
        }
        .draw(out);
        for draw in &mut out[rows..] {
            if let Draw::Rect { x, .. } | Draw::Tex { x, .. } | Draw::Part { x, .. } = draw {
                *x += shake.round();
            }
        }
    }
}
