//! Finding a game by its title, across the shelves: what was typed, the games it found and the
//! one chosen. A game is kept by its console and name, never by its place: a sync, or games
//! come from RomM, can change the shelves while the list is open.

use std::sync::mpsc::TryRecvError;
use std::thread::ThreadId;

use slot_store::{clean_label, Cart, Platform};
use slot_ui::{Canvas, Draw, MenuGround, NetFace, NetLine, NetworkList, TexId};

use crate::search_finder::{Answer, Finder};

pub const TITLE: &str = "Search";
pub const HINT: &str = "Game title";
pub const NOTHING: &str = "No games found";

/// A page of the list, as in the cheat list.
const PAGE: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub platform: Platform,
    pub stem: String,
    /// As the shelf names it.
    pub name: String,
    pub tags: Vec<String>,
}

impl Found {
    pub fn of(cart: &Cart) -> Found {
        Found {
            platform: cart.platform,
            stem: cart.stem.clone(),
            name: cart.name().to_string(),
            tags: cart.tags.clone(),
        }
    }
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

impl Step {
    /// The row it goes to from `selected`, of `count`.
    pub(crate) fn from(self, selected: usize, count: usize) -> usize {
        let count = count.max(1);
        match self {
            Step::Up => (selected + count - 1) % count,
            Step::Down => (selected + 1) % count,
            Step::PageUp => selected.saturating_sub(PAGE),
            Step::PageDown => (selected + PAGE).min(count - 1),
        }
    }
}

struct List {
    games: Vec<Found>,
    selected: usize,
}

#[derive(Default)]
pub struct Faces {
    /// The rows on screen, the first of them being the list's `first`, of `count` in all.
    pub lines: Vec<NetLine>,
    pub first: usize,
    pub count: usize,
    /// Back and Show for the footer, dark then light.
    pub legends: Option<[[(TexId, u32); 2]; 2]>,
}

#[derive(Default)]
pub struct Search {
    text: String,
    list: Option<List>,
    faces: Faces,
    finder: Option<Finder>,
    /// How many texts were sent whose games are still to come: only the last one counts.
    waiting: usize,
    /// The last of them is still wanted.
    wanted: bool,
    read: Option<(usize, ThreadId)>,
}

fn row(game: &Found) -> Row {
    Row {
        title: clean_label(&game.name),
        place: place(game.platform.name(), &game.tags),
    }
}

/// `what`, then the tags of the game's file: either can be missing.
pub(crate) fn place(what: &str, tags: &[String]) -> String {
    let tags = tags.join(", ");
    let said: Vec<&str> = [what, &tags].into_iter().filter(|s| !s.is_empty()).collect();
    said.join(" \u{b7} ")
}

impl Search {
    /// Has the wall read in the background, unless it was already.
    pub fn read<'a>(&mut self, wall: impl Iterator<Item = &'a Cart> + Clone) {
        if self.finder.is_none() {
            match Finder::spawn() {
                Ok(finder) => self.finder = Some(finder),
                Err(e) => eprintln!("slot: search: no thread: {e}"),
            }
        }
        if let Some(finder) = &mut self.finder {
            finder.read(wall);
        }
    }

    /// Looks for `text`; the games come by `answer`.
    pub fn ask<'a>(&mut self, wall: impl Iterator<Item = &'a Cart> + Clone, text: String) {
        self.read(wall);
        if let Some(finder) = &self.finder {
            finder.ask(text);
            self.waiting += 1;
            self.wanted = true;
        }
    }

    /// What was asked so far opens nothing any more.
    pub fn forget(&mut self) {
        self.wanted = false;
    }

    pub fn waiting(&self) -> bool {
        self.waiting > 0
    }

    /// The games found for the last text asked, once, when they are there.
    pub fn answer(&mut self) -> Option<Answer> {
        while self.waiting > 0 {
            match self.finder.as_ref()?.answer() {
                Ok(answer) => {
                    self.waiting -= 1;
                    self.read = Some(answer.read);
                    if self.waiting == 0 && self.wanted {
                        return Some(answer);
                    }
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    eprintln!("slot: search: the thread is gone");
                    self.waiting = 0;
                    self.finder = None;
                }
            }
        }
        None
    }

    /// How many times the wall was read, and by which thread the last time.
    pub fn walls_read(&self) -> Option<(usize, ThreadId)> {
        self.read
    }

    /// Lets everything go: the list, and the thread with its titles.
    pub fn rest(&mut self) {
        self.close();
        self.finder = None;
        self.waiting = 0;
    }

    pub fn resting(&self) -> bool {
        self.finder.is_none() && self.list.is_none()
    }

    pub fn open(&mut self, text: String, games: Vec<Found>) {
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
        list.games.get(list.selected).cloned()
    }

    pub fn step(&mut self, step: Step) {
        if let Some(list) = &mut self.list {
            list.selected = step.from(list.selected, list.games.len());
        }
    }

    /// How many rows the open list has, and the one chosen.
    pub fn place(&self) -> Option<(usize, usize)> {
        self.list.as_ref().map(|l| (l.games.len(), l.selected))
    }

    pub fn rows(&self, start: usize, len: usize) -> Vec<Row> {
        let games = self.list.as_ref().map_or(&[][..], |l| &l.games);
        games.iter().skip(start).take(len).map(row).collect()
    }

    pub fn set_faces(&mut self, faces: Faces) {
        self.faces = faces;
    }

    pub fn faces(&self) -> &Faces {
        &self.faces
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
        let Some((count, selected)) = self.place().filter(|p| p.0 == self.faces.count) else {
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
        .draw_part(self.faces.first, count, out);
        for draw in &mut out[rows..] {
            if let Draw::Rect { x, .. } | Draw::Tex { x, .. } | Draw::Part { x, .. } = draw {
                *x += shake.round();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The thread died with a search in hand: nothing is waited for, and the next START has
    /// another thread do it.
    #[test]
    fn a_search_whose_thread_died_is_made_by_another() {
        let mut search = Search {
            finder: Some(Finder::dead()),
            waiting: 1,
            wanted: true,
            ..Search::default()
        };
        assert!(search.answer().is_none());
        assert!(!search.waiting());
        search.ask([].iter(), "kart".into());
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let answer = loop {
            if let Some(answer) = search.answer() {
                break answer;
            }
            assert!(std::time::Instant::now() < end, "nobody answers");
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!((answer.text.as_str(), answer.games.len()), ("kart", 0));
    }
}
