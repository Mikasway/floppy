//! Automatic collections: a shelf for each series the player ticked (Zelda, Final Fantasy...,
//! worked out from the games' file names, in release order) and, ticked too, one for each mark
//! of a game: Finished, To Try, Playing and On Hold, read straight from the marks. The ticks live in `Config/series.txt`; the series
//! are worked out again at start and after every rescan, nothing else is stored. The collections
//! the player fills by hand (`Collections/`) stand among them.
//!
//! The ticks are set on the Auto Collections screen (Shelf menu): a list with the marks first,
//! then every series with two games or more on the card, each with its count of games.

use std::collections::HashSet;
use std::path::Path;

use slot_gfx::TexId;
use slot_ui::i18n::tr;
use slot_store::{group_series, Cart, Collection, GameStatus, GameStatuses, Platform, Recent, SeriesChecks, FINISHED_CHECK, OLD_FINISHED};
use slot_ui::{Canvas, CheckLine, CheckList, Draw, MenuGround, NetFace};

use crate::held_saves::HeldSaves;

/// The parts of the wall, the shelves of one part side by side.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum WallPart {
    Recents,
    Favorites,
    /// Those the player fills, by name.
    Collections,
    /// The Finished shelf built from the Finished marks, then those of the statuses, once ticked.
    Finished,
    /// The ticked series, by name.
    Series,
    Consoles,
    /// The music player.
    Music,
}

/// The wall, first shelf to last: the one place its order is set. Recents and Favorites stay
/// the first two (the shelf code finds them by place).
pub const WALL_ORDER: [WallPart; 7] = [
    WallPart::Recents,
    WallPart::Favorites,
    WallPart::Collections,
    WallPart::Finished,
    WallPart::Series,
    WallPart::Consoles,
    WallPart::Music,
];

pub fn wall_rank(part: WallPart) -> usize {
    WALL_ORDER
        .iter()
        .position(|p| *p == part)
        .unwrap_or(WALL_ORDER.len())
}

const FINISHED_KEY: &str = "auto/finished";
const SERIES_KEY: &str = "series/";
const COLLECTION_KEY: &str = "collection/";

/// The key of the shelf of a collection of the player's.
pub fn collection_key(name: &str) -> String {
    format!("{COLLECTION_KEY}{name}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoKind {
    Finished,
    Status(GameStatus),
    Series(&'static str),
    /// One the player fills, by its name.
    Collection(String),
}

/// The shelves of the marks, in the order the list and the wall have them.
const MARKED: [AutoKind; 4] = [
    AutoKind::Finished,
    AutoKind::Status(GameStatus::ToTry),
    AutoKind::Status(GameStatus::Playing),
    AutoKind::Status(GameStatus::OnHold),
];

impl AutoKind {
    /// The line it ticks in `Config/series.txt`: none for a collection, always shown.
    fn check(&self) -> &'static str {
        match self {
            AutoKind::Finished => FINISHED_CHECK,
            AutoKind::Status(GameStatus::ToTry) => "To Try Games",
            AutoKind::Status(GameStatus::Playing) => "Playing Games",
            AutoKind::Status(GameStatus::OnHold) => "On Hold Games",
            AutoKind::Series(name) => name,
            AutoKind::Collection(_) => "",
        }
    }

    /// The shelf's name: a mark in the player's language, a series as its table names it, a
    /// collection as the player did.
    fn name(&self) -> &str {
        match self {
            AutoKind::Collection(name) => name,
            kind => kind.label(),
        }
    }

    /// What its row says in Auto Collections, where a collection has none.
    fn label(&self) -> &'static str {
        match self {
            AutoKind::Finished => finished_label(),
            AutoKind::Status(GameStatus::ToTry) => label("To Try"),
            AutoKind::Status(GameStatus::Playing) => label("Playing"),
            AutoKind::Status(GameStatus::OnHold) => label("On Hold"),
            AutoKind::Series(name) => name,
            AutoKind::Collection(_) => "",
        }
    }

    /// The games of a mark, the last marked at the end. GBA Video carts are films: on no automatic
    /// shelf, counted nowhere. A game finished on another console may still have its status.
    fn marked(&self, finished: &[Recent], statuses: &GameStatuses) -> Vec<Recent> {
        let games = match self {
            AutoKind::Finished => finished.to_vec(),
            AutoKind::Status(status) => {
                let done: HashSet<&Recent> = finished.iter().collect();
                let has = |(g, s): &&(Recent, GameStatus)| s == status && !done.contains(g);
                statuses.games().iter().filter(has).map(|(g, _)| g.clone()).collect()
            }
            AutoKind::Series(_) | AutoKind::Collection(_) => Vec::new(),
        };
        games.into_iter().filter(|g| g.platform != Platform::Gbav).collect()
    }
}

/// Ticks on the card the box of each status that has no game in `had` and gets its first in `come`,
/// for a card whose console has its ticks to read again.
pub(crate) fn tick_firsts(root: &Path, finished: &[Recent], had: &GameStatuses, come: &GameStatuses) -> std::io::Result<()> {
    let mut checks = SeriesChecks::read(root);
    // As in `tick_first`: the file about to be made keeps the Finished shelf.
    checks.migrate(!finished.is_empty());
    let games = |kind: &AutoKind, of| kind.marked(finished, of).len();
    let statuses = MARKED.into_iter().filter(|kind| *kind != AutoKind::Finished);
    let first = |kind: &AutoKind| games(kind, had) == 0 && games(kind, come) > 0;
    let boxes = statuses.filter(first).map(|kind| kind.check());
    let boxes: Vec<_> = boxes.filter(|check| !checks.is_checked(check)).collect();
    for check in &boxes {
        checks.toggle(check);
    }
    match boxes.is_empty() {
        true => Ok(()),
        false => checks.write(root),
    }
}

/// A shelf of these collections, its games in the order they show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoShelf {
    pub kind: AutoKind,
    pub games: Vec<Recent>,
}

impl AutoShelf {
    /// The shelf's key where the last shelf is remembered: by name, never by place.
    pub fn key(&self) -> String {
        match &self.kind {
            AutoKind::Finished => FINISHED_KEY.into(),
            AutoKind::Status(GameStatus::ToTry) => "auto/to-try".into(),
            AutoKind::Status(GameStatus::Playing) => "auto/playing".into(),
            AutoKind::Status(GameStatus::OnHold) => "auto/on-hold".into(),
            AutoKind::Series(name) => format!("{SERIES_KEY}{name}"),
            AutoKind::Collection(name) => collection_key(name),
        }
    }

    pub fn name(&self) -> &str {
        self.kind.name()
    }

    pub fn part(&self) -> WallPart {
        match self.kind {
            AutoKind::Finished | AutoKind::Status(_) => WallPart::Finished,
            AutoKind::Series(_) => WallPart::Series,
            AutoKind::Collection(_) => WallPart::Collections,
        }
    }

    /// The games it takes to have this shelf.
    pub fn least(&self) -> usize {
        match self.kind {
            AutoKind::Finished | AutoKind::Status(_) | AutoKind::Collection(_) => 1,
            AutoKind::Series(_) => 2,
        }
    }

    /// The emblem its header shows, if it has one.
    pub fn emblem(&self) -> Option<slot_ui::Emblem> {
        match self.kind {
            AutoKind::Finished => Some(slot_ui::Emblem::Finished),
            AutoKind::Status(_) | AutoKind::Collection(_) => None,
            AutoKind::Series(name) => slot_ui::series_emblem(name),
        }
    }
}

/// Finished as the list and its shelf say it, in the player's language ("Completed": the
/// English "Finished" is already the in-game row's "Terminé", one game).
pub fn finished_label() -> &'static str {
    label("Completed")
}

fn label(word: &'static str) -> &'static str {
    match tr(word) {
        std::borrow::Cow::Borrowed(s) => s,
        std::borrow::Cow::Owned(_) => word,
    }
}

/// A row of the Auto Collections screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRow {
    /// The line it ticks in `Config/series.txt`.
    pub name: &'static str,
    /// What the row shows, drawn as it is: a series name is never translated.
    pub label: &'static str,
    pub count: usize,
    pub on: bool,
}

/// What a button did on the open screen.
#[derive(Debug)]
pub enum ListDone {
    Stay,
    /// A row was ticked or unticked; the file written, or why not.
    Toggled(std::io::Result<()>),
    Closed,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ListKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Toggle,
    Back,
}

/// L1 / R1 jump this many rows.
const LIST_PAGE: usize = 6;

/// The faces of this screen, or of the list of the player's collections, drawn by the frontend:
/// the rows (those off screen stand in with the first's), the check boxes, and for the dark and the
/// light footer Back / Tick, and the Create of the row that makes a collection.
#[derive(Default)]
pub struct AutoListFaces {
    pub lines: Vec<CheckLine>,
    pub boxes: Option<[[NetFace; 2]; 2]>,
    pub legends: Option<[[(TexId, u32); 2]; 2]>,
    pub create: Option<[(TexId, u32); 2]>,
}

#[derive(Default)]
pub struct AutoCollections {
    checks: SeriesChecks,
    /// Every series with two games or more on the card, by name, games in release order.
    series: Vec<(&'static str, Vec<Recent>)>,
    present: HashSet<(Platform, String)>,
    /// For each of `MARKED`, its games found on the card, and all those marked, on the card or
    /// not; counted when the shelves are built.
    on_card: [usize; 4],
    marked: [usize; 4],
    shelves: Vec<AutoShelf>,
    list: Option<usize>,
    faces: AutoListFaces,
}

impl AutoCollections {
    /// The ticks on the card; with no ticks file yet, Finished comes ticked when the card has
    /// Finished marks (see `SeriesChecks::migrate`).
    pub fn load(root: Option<&Path>, finished: &[Recent]) -> AutoCollections {
        let mut checks = root.map(SeriesChecks::read).unwrap_or_default();
        checks.migrate(!finished.is_empty());
        AutoCollections {
            checks,
            ..AutoCollections::default()
        }
    }

    /// The ticks as the card has them now. The shelves follow with the next rescan.
    pub fn read_ticks(&mut self, root: &Path, finished: &[Recent]) {
        self.checks = AutoCollections::load(Some(root), finished).checks;
    }

    /// The series worked out again from the games on the card.
    pub fn rescan<'a>(&mut self, carts: impl IntoIterator<Item = &'a Cart>) {
        let carts: Vec<&Cart> = carts.into_iter().collect();
        self.present = carts.iter().map(|c| (c.platform, c.stem.clone())).collect();
        let games: Vec<(&'static str, &str, Platform)> = carts
            .into_iter()
            // GBA Video carts are films, not games of a series.
            .filter(|c| c.platform != Platform::Gbav)
            .map(|c| (c.platform.dir_name(), c.stem.as_str(), c.platform))
            .collect();
        let mut series: Vec<(&'static str, Vec<Recent>)> =
            group_series(games.iter().map(|(dir, stem, _)| (*dir, *stem)))
                .into_iter()
                .map(|s| {
                    let list = s
                        .games
                        .iter()
                        .filter_map(|g| games.get(g.index))
                        .map(|(_, stem, platform)| Recent {
                            platform: *platform,
                            stem: stem.to_string(),
                        })
                        .collect();
                    (s.name, list)
                })
                .collect();
        // Alphabetical whatever the case: "CT Special Forces" after "Castlevania".
        series.sort_by_cached_key(|(name, _)| (name.to_lowercase(), *name));
        self.series = series;
    }

    /// The shelves to show: the player's collections, those of the marks that are ticked (in their
    /// file's order), then the ticked series that have games on the card. A ticked series with
    /// none has no shelf but keeps its tick.
    pub fn build(&mut self, finished: &[Recent], statuses: &GameStatuses, collections: &[Collection]) -> &[AutoShelf] {
        let made = |c: &Collection| AutoShelf {
            kind: AutoKind::Collection(c.name.clone()),
            games: c.games.clone(),
        };
        let mut shelves: Vec<AutoShelf> = collections.iter().map(made).collect();
        for (i, kind) in MARKED.into_iter().enumerate() {
            let games = kind.marked(finished, statuses);
            self.on_card[i] = self.on_card(&games);
            self.marked[i] = games.len();
            if self.checks.is_checked(kind.check()) {
                shelves.push(AutoShelf { kind, games });
            }
        }
        shelves.extend(
            self.series
                .iter()
                .filter(|(name, _)| self.checks.is_checked(name))
                .map(|(name, games)| AutoShelf {
                    kind: AutoKind::Series(name),
                    games: games.clone(),
                }),
        );
        self.shelves = shelves;
        &self.shelves
    }

    /// How many of these games the card has.
    pub fn on_card(&self, games: &[Recent]) -> usize {
        games.iter().filter(|g| self.present.contains(&(g.platform, g.stem.clone()))).count()
    }

    /// Whether the picture of this name in `Wallpapers/Collections/` is for a mark or a series of
    /// the card, ticked or not: a collection of the same name leaves it to them.
    pub fn has_the_picture(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let marks = MARKED.iter().map(|kind| kind.label()).chain(OLD_FINISHED);
        marks.chain(self.series.iter().map(|(series, _)| *series)).any(|n| n.to_lowercase() == name)
    }

    /// A collection goes by another name: its shelf stays the same one.
    pub fn rename(&mut self, name: &str, to: &str) {
        for shelf in &mut self.shelves {
            if matches!(&shelf.kind, AutoKind::Collection(n) if n == name) {
                shelf.kind = AutoKind::Collection(to.into());
            }
        }
    }

    pub fn shelves(&self) -> &[AutoShelf] {
        &self.shelves
    }

    pub fn shelf(&self, i: usize) -> Option<&AutoShelf> {
        self.shelves.get(i)
    }

    /// How many games each mark has, for `tick_first`.
    pub fn marked(&self) -> [usize; 4] {
        self.marked
    }

    /// Ticks the shelf of a mark that had no game `before` and has its first; the file written, or
    /// why not. One the player unticked stays so while its mark has games, on the card or not.
    pub fn tick_first(
        &mut self,
        before: [usize; 4],
        root: Option<&Path>,
        saves: &HeldSaves,
    ) -> Option<std::io::Result<()>> {
        let first = (0..MARKED.len()).find(|&i| before[i] == 0 && self.marked[i] > 0)?;
        let check = MARKED[first].check();
        if self.checks.is_checked(check) {
            return None;
        }
        // The file about to be made keeps the Finished shelf a card without one shows at start.
        self.checks.migrate(before[0] > 0);
        self.checks.toggle(check);
        root.map(|root| self.write(root, saves))
    }

    /// Finished ticked: its shelf comes from the marks.
    pub fn finished_checked(&self) -> bool {
        self.checks.is_checked(FINISHED_CHECK)
    }

    pub fn rows(&self) -> Vec<ListRow> {
        MARKED.into_iter().zip(self.on_card).map(|(kind, count)| ListRow {
            name: kind.check(),
            label: kind.label(),
            count,
            on: self.checks.is_checked(kind.check()),
        })
        .chain(self.series.iter().map(|(name, games)| ListRow {
            name,
            label: name,
            count: games.len(),
            on: self.checks.is_checked(name),
        }))
        .collect()
    }

    pub fn open(&mut self) {
        self.list = Some(0);
    }

    pub fn close(&mut self) {
        self.list = None;
    }

    pub fn list_open(&self) -> bool {
        self.list.is_some()
    }

    pub fn selected(&self) -> Option<usize> {
        self.list
    }

    /// The open screen's rows and the selected one, for the frontend to draw.
    pub fn view(&self) -> Option<(Vec<ListRow>, usize)> {
        Some((self.rows(), self.list?))
    }

    /// The ticks, never to another card than the one they were read from.
    fn write(&self, root: &Path, saves: &HeldSaves) -> std::io::Result<()> {
        saves.card_in().and_then(|()| self.checks.write(root))
    }

    pub fn input(&mut self, key: ListKey, root: Option<&Path>, saves: &HeldSaves) -> ListDone {
        let Some(at) = self.list else {
            return ListDone::Stay;
        };
        let rows = self.rows();
        let count = rows.len().max(1);
        let to = match key {
            ListKey::Up => (at + count - 1) % count,
            ListKey::Down => (at + 1) % count,
            ListKey::PageUp => at.saturating_sub(LIST_PAGE),
            ListKey::PageDown => (at + LIST_PAGE).min(count - 1),
            ListKey::Back => {
                self.list = None;
                return ListDone::Closed;
            }
            ListKey::Toggle => {
                let Some(row) = rows.get(at) else {
                    return ListDone::Stay;
                };
                self.checks.toggle(row.name);
                let written = match root {
                    Some(root) => self.write(root, saves),
                    None => Ok(()),
                };
                return ListDone::Toggled(written);
            }
        };
        self.list = Some(to);
        ListDone::Stay
    }

    pub fn set_faces(&mut self, faces: AutoListFaces) {
        self.faces = faces;
    }

    /// Back and Tick for the footer, dark or light.
    pub fn legends(&self, light: bool) -> Option<[(TexId, u32); 2]> {
        self.faces.legends.map(|l| l[light as usize])
    }

    pub fn draw(
        &self,
        canvas: Canvas,
        pointer: Option<NetFace>,
        ground: Option<MenuGround>,
        out: &mut Vec<Draw>,
    ) {
        let (Some(at), Some(boxes)) = (self.list, self.faces.boxes) else {
            return slot_ui::draw_menu_ground(canvas, ground, out);
        };
        if at >= self.faces.lines.len() {
            return slot_ui::draw_menu_ground(canvas, ground, out);
        }
        CheckList {
            lines: &self.faces.lines,
            boxes,
            selected: at,
            pointer,
            ground,
            canvas,
        }
        .draw(out);
    }
}
