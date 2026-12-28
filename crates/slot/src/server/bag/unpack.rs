//! Unpacks a checked bag on the card. [`plan`] works out what it changes, for the page to show
//! and then for [`apply`] to do: saves, then lists, then settings, each game whole or not at all.
//! The old file is copied to `Backups/web` first, and unpacking the same bag again does the rest.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};
use slot_store::{
    atomic_copy, atomic_write, known_slot_state, list_line, plain_file, read_slot_state,
    import_collection, preview_collection_import, scan_platform, write_slot_state, CollectionImport, Core, FsWatch, GameStatuses, KidMode, Platform, PlayLog, Recent, SlotState,
    StateRing, RECENTS_MAX,
};

use super::check::{open, read, Archive, Checked, Item};
use super::contents::{
    collection_name, text, too_long, LISTS, MAX_CONFIG, MAX_LINES, PLAYED, SERIES, STATE, STATUS, VISIBILITY,
};
use super::{drop_file, go_on, Fault, DIR};
use crate::auto_collections::tick_firsts;
use crate::backup_purge::purge;
use crate::save_backup::{copies, exclusive, keep_once, same_file, whole, WEB};
use crate::server::overwrite::{as_stored, not_copied, MAX};
use crate::server::paths::resolve;
use crate::sync::files::{merge_lines, retire_resumes, sha};

/// Left for the application, which has the settings in memory and would write them back.
const APPLIED: &str = "applied";
/// Where the bag's own `Config` is laid out to be read as a card's.
pub const READ: &str = "read";
/// What the card may spend on a file beside its bytes: its last cluster, and its copy's folders.
const SPARE: u64 = 128 * 1024;
/// Written in one go of a game, whose files belong together. More would keep the power waiting.
/// One new to a card that keeps its own saves is written in one go however many it has.
const TOGETHER: usize = 256;

type GameKey = (String, String, bool);

/// A game as the page names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Game {
    pub name: String,
    pub platform: String,
    /// Whether the page of the game lists the copies of its save, and gives them back. It does
    /// not know which game a folder of saves, as those of the PSP and of the ports, belongs to.
    pub restorable: bool,
}

impl Game {
    fn of(path: &str) -> Option<Game> {
        let (platform, name) = match path.split('/').collect::<Vec<_>>()[..] {
            ["Saves", tag, file] => (tag, file.rsplit_once('.').map_or(file, |(stem, _)| stem)),
            ["Saves", tag, "SAVEDATA", folder, ..] => (tag, folder),
            ["Saves", tag, folder, ..] => (tag, folder),
            _ => return None,
        };
        let known = Platform::ALL.iter().any(|p| p.dir_name() == platform);
        Some(Game {
            name: name.into(),
            platform: platform.into(),
            restorable: known && path.split('/').count() == 3,
        })
    }

    /// The same for all the files of one game: to a card, two names that differ by case are one.
    fn key(&self) -> GameKey {
        let (name, platform) = (self.name.to_lowercase(), self.platform.to_lowercase());
        (name, platform, self.restorable)
    }

    /// Whether its save, at `path`, has the name of a game this card lacks. A folder of saves does
    /// not say which game it is of. A console this Floppy does not know shows no game.
    fn orphan(&self, path: &str, pages: &mut Pages) -> bool {
        let named = path.split('/').count() == 3 && self.platform != Platform::Port.dir_name();
        named && !pages.has(self)
    }

    /// As the page is told of it: `copied` when a save of its own was, or will be.
    fn told(mut self, copied: bool, pages: &mut Pages) -> Game {
        self.restorable = self.restorable && copied && pages.has(&self);
        self
    }

    pub fn json(&self) -> Value {
        json!({ "name": self.name, "platform": self.platform, "restorable": self.restorable })
    }
}

/// The games of the card, each console's read once: only those have a page.
struct Pages<'a> {
    root: &'a Path,
    seen: BTreeMap<String, HashSet<String>>,
}

impl Pages<'_> {
    fn of(root: &Path) -> Pages<'_> {
        let seen = BTreeMap::new();
        Pages { root, seen }
    }

    fn has(&mut self, game: &Game) -> bool {
        let root = self.root;
        let stems = self.seen.entry(game.platform.clone()).or_insert_with(|| {
            let platform = Platform::ALL.into_iter();
            let platform = platform.filter(|p| p.dir_name() == game.platform);
            let carts = platform.flat_map(|p| scan_platform(root, p).unwrap_or_default());
            carts.map(|cart| cart.stem.to_lowercase()).collect()
        });
        stems.contains(&game.name.to_lowercase())
    }
}

/// What a bag changes. A game whose save is several files counts once.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub saves_new: usize,
    pub saves_same: usize,
    pub saves_replaced: Vec<Game>,
    /// Those the card keeps its own save of, when asked to: the bag has another.
    pub saves_kept: Vec<Game>,
    /// Those of the new and the replaced whose game is not on the card.
    pub saves_without_game: usize,
    /// Lines added to each of [`LISTS`].
    pub lists_added: [usize; 3],
    /// Those of the bag that a full list has no room for.
    pub lists_left: [usize; 3],
    /// Whether the time or the date of a game changes: no number would say it well.
    pub played: bool,
    /// The games that have a status in the bag and none here.
    pub statuses_added: usize,
    pub collections_new: usize,
    pub collections_merged: usize,
    pub collection_games_added: usize,
    pub collections_left: usize,
    pub settings_replaced: usize,
    pub ignored: usize,
    /// The hidden games of the bag, left out: the kid mode of the card keeps its own.
    pub hidden_kept: usize,
}

impl Preview {
    pub fn json(&self) -> Value {
        let lists = |[favorites, finished, recents]: [usize; 3]| json!({ "favorites": favorites, "finished": finished, "recents": recents });
        let games = |games: &[Game]| games.iter().map(Game::json).collect::<Vec<_>>();
        json!({
            "saves_new": self.saves_new,
            "saves_same": self.saves_same,
            "saves_replaced": games(&self.saves_replaced),
            "saves_kept": games(&self.saves_kept),
            "saves_without_game": self.saves_without_game,
            "lists_added": lists(self.lists_added),
            "lists_left": lists(self.lists_left),
            "played": self.played,
            "statuses_added": self.statuses_added,
            "collections_new": self.collections_new,
            "collections_merged": self.collections_merged,
            "collection_games_added": self.collection_games_added,
            "collections_left": self.collections_left,
            "settings_replaced": self.settings_replaced,
            "ignored": self.ignored,
            "hidden_kept": self.hidden_kept,
        })
    }
}

#[derive(Debug)]
pub struct Done {
    pub changes: Preview,
    pub files: usize,
}

#[derive(Debug)]
pub struct Stopped {
    /// How many files were written before.
    pub files: usize,
    /// The game whose save it stopped at.
    pub at: Option<Game>,
    /// Whether that save is left with files of both cards.
    pub mixed: bool,
    /// Whether a state the game resumed from stays aside, though its save is the old one.
    pub resume_aside: bool,
    pub why: Box<Fault>,
}

impl Stopped {
    pub fn json(&self) -> Value {
        let mut out = self.why.json();
        out["reason"] = out["code"].take();
        out["code"] = json!("stopped");
        out["files"] = json!(self.files);
        out["mixed"] = json!(self.mixed);
        out["resume_aside"] = json!(self.resume_aside);
        out["at"] = self.at.as_ref().map_or(Value::Null, Game::json);
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Same,
    New,
    Replaced,
}

enum Step<'a> {
    Save {
        item: &'a Item,
        path: String,
        /// The file it takes the place of, copied first.
        old: Option<String>,
    },
    List {
        path: &'static str,
        theirs: Vec<Recent>,
    },
    Played(PlayLog),
    Statuses {
        theirs: GameStatuses,
        /// Whether the bag has the ticks of its shelves: they are the player's, and stay so.
        ticked: bool,
    },
    Collection { name: &'a str, item: &'a Item },
    Setting {
        item: &'a Item,
    },
    /// What [`keep_card_keys`] leaves to the card is taken from it again when this is written.
    State(Box<SlotState>),
}

impl Step<'_> {
    fn game(&self) -> Option<Game> {
        match self {
            Step::Save { path, .. } => Game::of(path),
            _ => None,
        }
    }
}

/// The saves of a bag, each with its path as [`known_as`] has it.
type Saves<'a> = Vec<(&'a Item, String)>;

struct Plan<'a> {
    steps: Vec<Step<'a>>,
    changes: Preview,
    /// Bytes the card needs for the new files and the copies of the old.
    need: u64,
    /// How many of them are for the games it has another save of.
    replacing: u64,
    saves: Saves<'a>,
    /// The games that are new to a card that keeps its own saves: each is looked at again when it
    /// is written. `None` when the bag's take their place.
    keep: Option<BTreeMap<GameKey, Newcomer<'a>>>,
}

#[derive(Default)]
struct Newcomer<'a> {
    /// All its files in the bag, those the card has already too.
    items: Vec<&'a Item>,
    orphan: bool,
}

/// What the bag would change, and the room that takes.
pub fn preview(
    root: &Path,
    zip: &Path,
    bag: &Checked,
    stop: &AtomicBool,
) -> Result<(Preview, u64), Fault> {
    plan(root, zip, bag, stop).map(|plan| (plan.changes, plan.need))
}

/// The same, and how much of that room is for the saves that take the place of the card's.
pub fn preview_both(
    root: &Path,
    zip: &Path,
    bag: &Checked,
    stop: &AtomicBool,
) -> Result<(Preview, u64, u64), Fault> {
    plan(root, zip, bag, stop).map(|plan| (plan.changes, plan.need, plan.replacing))
}

pub fn apply(root: &Path, zip: &Path, bag: &Checked, stop: &AtomicBool) -> Result<Done, Stopped> {
    let plan = plan(root, zip, bag, stop).map_err(|why| Stopped {
        files: 0,
        at: None,
        mixed: false,
        resume_aside: false,
        why: Box::new(why),
    })?;
    carry_out(root, zip, plan, || stop.load(Ordering::SeqCst))
}

fn carry_out(
    root: &Path,
    zip: &Path,
    mut plan: Plan,
    mut closing: impl FnMut() -> bool,
) -> Result<Done, Stopped> {
    let stopped = |files, at, why: Fault| Stopped {
        files,
        at,
        mixed: false,
        resume_aside: false,
        why: Box::new(why),
    };
    let mut archive = open(zip).map_err(|e| stopped(0, None, e.into()))?;
    if !plan.steps.is_empty() {
        // Before the first file: a cut in between only has the card read once for nothing.
        mark_applied(root, false).map_err(|e| stopped(0, None, e.into()))?;
    }
    // The card reports what it did not write only to one that watched from before.
    let card = FsWatch::open(root).map_err(|e| stopped(0, None, e.into()))?;
    let mut files = 0;
    plan.changes.collections_new = 0;
    plan.changes.collections_merged = 0;
    plan.changes.collection_games_added = 0;
    let mut last = None;
    let mut steps = &plan.steps[..];
    while let Some(first) = steps.first() {
        let at = first.game();
        // A game of several files is all of one card or all of the other.
        let most = match at.is_some() {
            true if plan.keep.is_some() => usize::MAX,
            true => TOGETHER,
            false => 1,
        };
        let key = at.as_ref().map(Game::key);
        let same = |s: &&Step| s.game().map(|g| g.key()) == key;
        let together = steps.iter().take(most).take_while(same);
        let (now, rest) = steps.split_at(together.count());
        // But one of so many files that it is written in several goes.
        let begun = key.is_some() && key == last;
        let told = |at: Option<Game>, copied| at.map(|g| g.told(copied, &mut Pages::of(root)));
        if closing() {
            return Err(Stopped {
                mixed: begun,
                ..stopped(files, told(at, false), Fault::closing())
            });
        }
        let newcomer = plan
            .keep
            .as_ref()
            .and_then(|games| games.get(key.as_ref()?));
        let written = match (first, newcomer) {
            (Step::Save { .. }, Some(game)) => {
                match put_new_game(root, &mut archive, &plan.saves, &game.items, &mut closing) {
                    Ok(Put::Written(n)) => Ok(n),
                    Ok(put) => {
                        let changes = &mut plan.changes;
                        changes.saves_new -= 1;
                        changes.saves_without_game -= usize::from(game.orphan);
                        match put {
                            Put::Kept => changes.saves_kept.extend(told(at, false)),
                            _ => changes.saves_same += 1,
                        }
                        steps = rest;
                        continue;
                    }
                    Err(e) => Err(e),
                }
            }
            (Step::Save { .. }, None) => put_game(root, &mut archive, now),
            (Step::List { path, theirs }, _) => put_list(root, path, theirs).map_err(Failed::from),
            (Step::Played(theirs), _) => put_played(root, theirs).map_err(Failed::from),
            (Step::Statuses { theirs, ticked }, _) => {
                put_statuses(root, theirs, *ticked).map_err(Failed::from)
            }
            (Step::Collection { name, item }, _) => read(&mut archive, item)
                .and_then(|bytes| put_collection(root, name, &bytes))
                .map(|change| usize::from(count_collection(&mut plan.changes, change).is_some()))
                .map_err(Failed::from),
            (Step::Setting { item }, _) => read(&mut archive, item)
                .and_then(|bytes| put_setting(root, &item.path, &bytes))
                .map_err(Failed::from),
            (Step::State(state), _) => put_state(root, state).map_err(Failed::from),
        };
        match written {
            Ok(n) => files += n,
            Err(e) => {
                return Err(Stopped {
                    mixed: begun || e.left.mixed,
                    resume_aside: e.left.resume_aside,
                    ..stopped(files, told(at, e.copied), e.why)
                })
            }
        }
        last = key;
        steps = rest;
    }
    if files > 0 {
        card.written().map_err(|e| stopped(files, None, e.into()))?;
    }
    plan.changes.saves_kept.sort();
    Ok(Done {
        changes: plan.changes,
        files,
    })
}

/// What an item does to the card as it is now.
struct Look {
    /// Where it goes.
    path: String,
    change: Change,
    /// The bytes to copy first.
    size: u64,
    /// The file it takes the place of.
    old: Option<String>,
    /// Whether a state the game resumes from goes aside.
    resumes: bool,
}

impl Look {
    /// What it does to the save of the game: setting its state aside is replacing something.
    fn of_game(&self) -> Change {
        if self.resumes {
            Change::Replaced
        } else {
            self.change
        }
    }
}

fn look(root: &Path, item: &Item, path: &str, saves: &Saves) -> Result<Look, Fault> {
    let unread = |e: io::Error| Fault::unread(path, &e);
    let path = goes_to(root, path, saves);
    // As the card has it: its other files are looked for by name.
    let path = known_as(&stored(root, &path).map_err(unread)?);
    let to = on_card(root, &path).map_err(unread)?;
    let (mut change, mut size) = compare(&to, item).map_err(unread)?;
    let mut old = (change == Change::Replaced).then(|| path.clone());
    if let Some(srm) = hides(root, &path, change, item) {
        let srm = known_as(&stored(root, &srm).map_err(unread)?);
        let there = on_card(root, &srm).map_err(unread)?;
        (change, size) = compare(&there, item).map_err(unread)?;
        // Another `.srm` comes too: without its `.sav`, the game would read that one.
        if change == Change::Same && brings(saves, &srm) {
            change = Change::New;
        }
        old = Some(srm);
    }
    let resumes =
        change != Change::Same && item.size > 0 && resumes(root, &path).map_err(unread)?;
    Ok(Look {
        path,
        change,
        size,
        old,
        resumes,
    })
}

fn plan<'a>(
    root: &Path,
    zip: &Path,
    bag: &'a Checked,
    stop: &AtomicBool,
) -> Result<Plan<'a>, Fault> {
    let mut plan = Plan {
        steps: Vec::new(),
        changes: Preview {
            ignored: bag.ignored,
            ..Preview::default()
        },
        need: 0,
        replacing: 0,
        saves: Vec::new(),
        keep: None,
    };
    let (saves, config): (Vec<&Item>, Vec<&Item>) =
        bag.items.iter().partition(|i| i.path.starts_with("Saves/"));
    // What becomes of each, and whether a save of it is copied.
    let mut games: BTreeMap<GameKey, (Game, Change, bool)> = BTreeMap::new();
    let mut whole: BTreeMap<GameKey, Newcomer> = BTreeMap::new();
    let mut pages = Pages::of(root);
    let mut steps = Vec::new();
    let saves: Saves = saves.iter().map(|i| (*i, known_as(&i.path))).collect();
    for (item, path) in &saves {
        go_on(stop)?;
        let seen = look(root, item, path, &saves)?;
        let written = seen.change != Change::Same;
        let (
            seen,
            Look {
                path, size, old, ..
            },
        ) = (seen.of_game(), seen);
        if let Some(game) = Game::of(&path) {
            let copied = written && old.is_some();
            let newcomer = whole.entry(game.key()).or_default();
            newcomer.items.push(item);
            newcomer.orphan |= game.orphan(&path, &mut pages);
            let (_, change, any) = games.entry(game.key()).or_insert((game, seen, copied));
            (*change, *any) = (seen.max(*change), copied || *any);
        }
        if written {
            let need = item.size + size + SPARE;
            steps.push((Step::Save { item, path, old }, need));
        }
    }
    for (step, need) in steps {
        let replaces = step
            .game()
            .is_some_and(|game| games[&game.key()].1 == Change::Replaced);
        if replaces {
            plan.replacing += need;
        }
        if !(replaces && bag.keep) {
            plan.need += need;
            plan.steps.push(step);
        }
    }
    // Stable: the files of a game stay in their order, and follow one another.
    plan.steps
        .sort_by_cached_key(|step| step.game().map(|game| game.key()));
    for (key, (game, change, copied)) in games {
        if bag.keep && change == Change::Replaced {
            let game = game.told(false, &mut pages);
            plan.changes.saves_kept.push(game);
            continue;
        }
        if change != Change::Same && whole[&key].orphan {
            plan.changes.saves_without_game += 1;
        }
        match change {
            Change::Same => plan.changes.saves_same += 1,
            Change::New => plan.changes.saves_new += 1,
            Change::Replaced => {
                let game = game.told(copied, &mut pages);
                plan.changes.saves_replaced.push(game);
            }
        }
    }
    plan.changes.saves_replaced.sort();
    plan.saves = saves;
    plan.keep = bag.keep.then_some(whole);
    let theirs = lay_out(root, zip, &config)?;
    let mut archive = None;
    // Before the lists: a card without this file starts it from its own history.
    let played = PlayLog::read(&theirs, &[]);
    if let Some(room) = joins_played(root, &played)? {
        plan.need += room + SPARE;
        plan.steps.push(Step::Played(played));
        plan.changes.played = true;
    }
    let theirs_known = known_slot_state(&theirs);
    let statuses = GameStatuses::read(&theirs);
    let theirs = read_slot_state(&theirs);
    let here = GameStatuses::read(root);
    let here: HashSet<&Recent> = here.games().iter().map(|(game, _)| game).collect();
    for (i, path) in LISTS.into_iter().enumerate() {
        go_on(stop)?;
        let mut theirs = [&theirs.favorites, &theirs.finished, &theirs.recents][i].clone();
        if i == 1 {
            // Finished is a status too: the one the card has stays.
            theirs.retain(|game| !here.contains(game));
        }
        if theirs.is_empty() {
            continue;
        }
        let list = joined(root, path, &theirs)?;
        plan.changes.lists_left[i] = list.left;
        if list.added > 0 {
            plan.changes.lists_added[i] = list.added;
            plan.need += list.text.len() as u64 + list.ansi.unwrap_or(0) + SPARE;
            plan.steps.push(Step::List { path, theirs });
        }
    }
    // After the lists: a game the bag has finished comes finished alone.
    let mut finished = read_slot_state(root).finished;
    finished.extend(theirs.finished);
    if let Some((added, room)) = joins_statuses(root, &statuses, &finished)? {
        plan.need += room + 2 * SPARE;
        plan.changes.statuses_added = added;
        let ticked = config.iter().any(|i| i.path == SERIES);
        plan.steps.push(Step::Statuses { theirs: statuses, ticked });
    }
    for item in config
        .into_iter()
        .filter(|i| !LISTS.contains(&i.path.as_str()) && ![PLAYED, STATUS].contains(&i.path.as_str()))
    {
        go_on(stop)?;
        if let Some(name) = collection_name(&item.path) {
            if archive.is_none() {
                archive = Some(open(zip)?);
            }
            let bytes = read(archive.as_mut().expect("collection archive is open"), item)?;
            let change = preview_collection_import(root, name, &bytes, plan.changes.collections_new)
                .map_err(|e| Fault::unread(&item.path, &e))?;
            if let Some(room) = count_collection(&mut plan.changes, change) {
                plan.need += room + 2 * SPARE;
                plan.steps.push(Step::Collection { name, item });
            }
            continue;
        }
        if item.path == STATE {
            // One that does not read would give the card the settings of a first start.
            let Some(mut state) = theirs_known.clone() else {
                plan.changes.ignored += 1;
                continue;
            };
            let card = read_slot_state(root);
            keep_card_keys(&mut state, &card);
            keep_lists(&mut state, &card);
            if state != card {
                plan.steps.push(Step::State(Box::new(state)));
                plan.need += 2 * item.size + SPARE;
                plan.changes.settings_replaced += 1;
            }
            continue;
        }
        let (change, old) = on_card(root, &item.path)
            .and_then(|to| compare(&to, item))
            .map_err(|e| Fault::unread(&item.path, &e))?;
        if change != Change::Same && item.path == VISIBILITY && kid_mode_on(root) {
            plan.changes.hidden_kept += 1;
            continue;
        }
        if change != Change::Same {
            plan.steps.push(Step::Setting { item });
            plan.need += item.size + old + SPARE;
            plan.changes.settings_replaced += 1;
        }
    }
    Ok(plan)
}

/// Settings that do not read may have had it on.
fn kid_mode_on(root: &Path) -> bool {
    match known_slot_state(root) {
        Some(state) => state.kid_mode != KidMode::Off,
        None => root.join(STATE).exists(),
    }
}

/// The settings that speak of one card or one console, not of the player: a bag leaves them.
pub(crate) fn keep_card_keys(state: &mut SlotState, card: &SlotState) {
    state.cart = card.cart.clone();
    state.cart_platform = card.cart_platform;
    // The game last looked at, and its shelf.
    state.shelf_cart = card.shelf_cart.clone();
    state.shelf = card.shelf.clone();
    // Named by its shelves, which can be collections this card alone has.
    state.shelf_views = card.shelf_views.clone();
    state.large_text = card.large_text;
    state.high_contrast = card.high_contrast;
    state.reduced_motion = card.reduced_motion;
    // Pictures already given to this card.
    state.wallpapers_given = card.wallpapers_given;
    state.pixel_wallpapers_given = card.pixel_wallpapers_given;
    state.collection_wallpapers_given = card.collection_wallpapers_given;
    // The first start of this console.
    state.clock_set = card.clock_set;
    state.language_picked = card.language_picked;
    state.wifi_off = card.wifi_off;
    state.nickname = card.nickname.clone();
    // Set on the console, and only there.
    state.kid_mode = card.kid_mode;
    state.kid_shelf = card.kid_shelf.clone();
}

fn keep_lists(state: &mut SlotState, card: &SlotState) {
    state.recents = card.recents.clone();
    state.favorites = card.favorites.clone();
    state.finished = card.finished.clone();
    state.unread = card.unread;
    state.known = card.known.clone();
}

/// The path with its folders and its ending as this Floppy spells them: a card takes `saves` for
/// `Saves`, `gba` for `GBA` and `.SAV` for `.sav`, what tells the games and their states does not.
fn known_as(path: &str) -> String {
    let parts: Vec<&str> = path.splitn(3, '/').collect();
    let [saves, tag, rest] = parts[..] else {
        return path.to_owned();
    };
    if !saves.eq_ignore_ascii_case("Saves") {
        return path.to_owned();
    }
    let mut known = Platform::ALL.into_iter().map(Platform::dir_name);
    let tag = known.find(|k| k.eq_ignore_ascii_case(tag)).unwrap_or(tag);
    let rest = match rest.rsplit_once('.') {
        Some((stem, end))
            if !rest.contains('/')
                && ["sav", "srm"].iter().any(|e| end.eq_ignore_ascii_case(e)) =>
        {
            format!("{stem}.{}", end.to_ascii_lowercase())
        }
        _ => match rest.split_once('/') {
            Some((dir, rest)) if dir.eq_ignore_ascii_case("SAVEDATA") => format!("SAVEDATA/{rest}"),
            _ => rest.to_owned(),
        },
    };
    format!("Saves/{tag}/{rest}")
}

/// The path in the names the card lists, as far as it is there. A card answers to short names
/// too, that it does not list: the file one leads to is another than it says, and an error.
fn stored(root: &Path, path: &str) -> io::Result<String> {
    let names: Vec<String> = path.split('/').map(String::from).collect();
    let mut at = root.to_path_buf();
    let is_there = |name: &&String| {
        at.push(name);
        fs::symlink_metadata(&at).is_ok()
    };
    let there = names.iter().take_while(is_there).count();
    let mut out = as_stored(root, &names[..there])?;
    out.extend_from_slice(&names[there..]);
    Ok(out.join("/"))
}

/// Whether the bag has something to put at `path`.
fn brings(saves: &Saves, path: &str) -> bool {
    let path = path.to_lowercase();
    saves
        .iter()
        .any(|(i, at)| i.size > 0 && at.to_lowercase() == path)
}

/// Whether the game has a state to resume, that goes aside when this save is written. An error
/// when it is another game's, that the card only answers with to a short name.
fn resumes(root: &Path, path: &str) -> io::Result<bool> {
    let ["Saves", tag, file] = path.split('/').collect::<Vec<_>>()[..] else {
        return Ok(false);
    };
    let sav = |stem| format!("Saves/{tag}/{stem}.sav");
    let stem = match (file.strip_suffix(".sav"), file.strip_suffix(".srm")) {
        (Some(stem), _) => stem,
        (_, Some(stem)) if !has_some(root, &sav(stem)) => stem,
        _ => return Ok(false),
    };
    let Some(platform) = Platform::ALL.into_iter().find(|p| p.dir_name() == tag) else {
        return Ok(false);
    };
    // A card drops the last dots of a folder's name, and lists it without.
    let listed = stem.trim_end_matches('.');
    let mut any = false;
    for core in Core::ALL {
        if StateRing::new(root, platform, core, stem).has_resume() {
            stored(root, &format!("States/{tag}/{}/{listed}", core.as_str()))?;
            any = true;
        }
    }
    Ok(any)
}

fn has_some(root: &Path, path: &str) -> bool {
    fs::metadata(root.join(path)).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// The `.srm` the game read until now, when a `.sav` that comes takes over from it.
fn hides(root: &Path, path: &str, change: Change, item: &Item) -> Option<String> {
    let stem = path.strip_suffix(".sav")?;
    if change != Change::New || item.size == 0 || path.split('/').count() != 3 {
        return None;
    }
    let srm = format!("{stem}.srm");
    has_some(root, &srm).then_some(srm)
}

/// Where the item goes. A `.sav` and a `.srm` are one save to the game, which looks at the second
/// only without the first: a bag with the second alone would change nothing it reads.
fn goes_to(root: &Path, path: &str, saves: &Saves) -> String {
    let sav = match path.strip_suffix(".srm") {
        Some(stem) if path.split('/').count() == 3 => format!("{stem}.sav"),
        _ => return path.to_owned(),
    };
    match has_some(root, &sav) && !brings(saves, &sav) {
        true => sav,
        false => path.to_owned(),
    }
}

/// The size of the file there, none without one. A file in the place of one of its folders is
/// another way to have none.
fn size_there(at: &Path) -> io::Result<Option<u64>> {
    match fs::metadata(at) {
        Ok(m) if m.is_file() => Ok(Some(m.len())),
        Ok(_) => Err(io::Error::other("a folder is in the place of a file")),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

/// What the item does to the file at `to`, and the bytes to copy first.
fn compare(to: &Path, item: &Item) -> io::Result<(Change, u64)> {
    let Some(old) = size_there(to)? else {
        return Ok((Change::New, 0));
    };
    if old == 0 && item.size > 0 {
        return Ok((Change::New, 0));
    }
    // An empty save never takes the place of one that holds something.
    let same = (item.size == 0 && item.path.starts_with("Saves/"))
        || (old == item.size && sha(&fs::read(to)?) == item.sha);
    Ok(match same {
        true => (Change::Same, 0),
        false => (Change::Replaced, old),
    })
}

/// Its place on the card. A link on the way could lead to a file no bag may write.
fn on_card(root: &Path, path: &str) -> io::Result<PathBuf> {
    let names: Vec<String> = path.split('/').map(String::from).collect();
    resolve(root, &names).map_err(|refused| io::Error::other(refused.message))?;
    let mut at = root.to_path_buf();
    for name in names {
        at.push(name);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.is_symlink()) {
            return Err(io::Error::other("a link is in the way"));
        }
    }
    Ok(at)
}

/// The bag's lists, `played.txt`, `status.txt` and `slot.state` as a card has them, to be read by what reads a
/// card's.
fn lay_out(root: &Path, zip: &Path, config: &[&Item]) -> io::Result<PathBuf> {
    let at = root.join(DIR).join(READ);
    match fs::remove_dir_all(&at) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => fs::create_dir_all(at.join("Config"))?,
    }
    let mut archive = open(zip)?;
    for item in config {
        if [STATE, PLAYED, STATUS].contains(&item.path.as_str()) || LISTS.contains(&item.path.as_str()) {
            fs::write(at.join(&item.path), read(&mut archive, item)?)?;
        }
    }
    Ok(at)
}

/// The card's list and the bag's games it does not have, up to `most`, how many those are, and
/// how many are left out.
fn join(mine: &str, theirs: &[Recent], most: usize) -> (String, usize, usize) {
    let line = |g: &Recent| format!("{}/{}", g.platform.dir_name().to_ascii_lowercase(), g.stem);
    let mine = merge_lines(None, Some(mine), None);
    let had = mine.lines().count();
    let theirs: String = theirs.iter().map(|g| line(g) + "\n").collect();
    let both = merge_lines(None, Some(&mine), Some(&theirs));
    let text: String = both
        .lines()
        .take(most.max(had))
        .map(|l| format!("{l}\n"))
        .collect();
    let now = text.lines().count();
    (text, now - had, both.lines().count() - now)
}

struct Joined {
    text: String,
    added: usize,
    left: usize,
    /// The size of the card's own list when a PC saved it in ANSI: it is copied before it is
    /// written in UTF-8.
    ansi: Option<u64>,
}

/// The list as it is on the card now, joined with the bag's games. One longer than any a bag
/// holds is refused before that: the console would be at it for minutes.
fn joined(root: &Path, path: &str, theirs: &[Recent]) -> Result<Joined, Fault> {
    let unread = |e: io::Error| Fault::unread(path, &e);
    let long = || Fault::new(413, "list_too_long", "a list of the card is too long").of(path);
    let mine = match plain_file::read(&on_card(root, path).map_err(unread)?, MAX_CONFIG) {
        Ok(bytes) if !text(path, &bytes) => return Err(unread(ErrorKind::InvalidData.into())),
        Ok(bytes) if too_long(path, &bytes) => return Err(long()),
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        // What it says of a file past its bound.
        Err(e) if e.kind() == ErrorKind::InvalidData => return Err(long()),
        Err(e) => return Err(unread(e)),
    };
    let ansi = std::str::from_utf8(&mine)
        .is_err()
        .then_some(mine.len() as u64);
    // As what reads the lists does: the mark is no part of the first game's name.
    let games = mine.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&mine);
    let lines: Vec<_> = games.split(|b| *b == b'\n').map(list_line).collect();
    let most = if path == LISTS[2] {
        RECENTS_MAX
    } else {
        MAX_LINES
    };
    let (text, added, left) = join(&lines.join("\n"), theirs, most);
    Ok(Joined {
        text,
        added,
        left,
        ansi,
    })
}

/// Joined anew: a sync may have added to the list since the plan.
fn put_list(root: &Path, path: &str, theirs: &[Recent]) -> Result<usize, Fault> {
    let _one = exclusive();
    let list = joined(root, path, theirs)?;
    if list.ansi.is_some() {
        keep_once(root, WEB, path).map_err(not_copied)?;
    }
    atomic_write(&on_card(root, path)?, list.text.as_bytes())?;
    if list.ansi.is_some() {
        purge(root, WEB, path);
    }
    Ok(1)
}

/// The room to join what was played in the bag with what was here, none when that changes nothing.
fn joins_played(root: &Path, theirs: &PlayLog) -> Result<Option<u64>, Fault> {
    let unread = |e: io::Error| Fault::unread(PLAYED, &e);
    if theirs.unread() {
        return Err(unread(ErrorKind::InvalidData.into()));
    }
    if theirs.games().is_empty() {
        return Ok(None);
    }
    let old = size_there(&on_card(root, PLAYED).map_err(unread)?).map_err(unread)?;
    let mine = PlayLog::read(root, &read_slot_state(root).recents);
    if mine.unread() {
        return Err(unread(ErrorKind::InvalidData.into()));
    }
    // The copy, then the file: a line has two numbers of 20 digits at most before the name.
    let line = |p: &slot_store::Played| p.game.stem.len() as u64 + 64;
    let new = |log: PlayLog| log.games().iter().map(line).sum::<u64>();
    Ok(mine.joined(theirs).map(|log| new(log) + old.unwrap_or(0)))
}

/// Joined anew: the console may have added to it since the plan.
fn put_played(root: &Path, theirs: &PlayLog) -> io::Result<usize> {
    let _one = exclusive();
    on_card(root, PLAYED)?;
    keep_once(root, WEB, PLAYED).map_err(not_copied)?;
    let changed = PlayLog::join(root, &read_slot_state(root).recents, theirs)?;
    purge(root, WEB, PLAYED);
    Ok(usize::from(changed))
}

/// How many games get their status from the bag, and the room that takes; none without one.
fn joins_statuses(root: &Path, theirs: &GameStatuses, finished: &[Recent]) -> Result<Option<(usize, u64)>, Fault> {
    let unread = |e: io::Error| Fault::unread(STATUS, &e);
    if theirs.games().is_empty() {
        return Ok(None);
    }
    let old = size_there(&on_card(root, STATUS).map_err(unread)?).map_err(unread)?;
    let come = GameStatuses::coming(root, theirs, finished).map_err(unread)?;
    if come.games().is_empty() {
        return Ok(None);
    }
    // The copy, then the file: a line has two short words before the name.
    let new: u64 = come.games().iter().map(|(game, _)| game.stem.len() as u64 + 32).sum();
    Ok(Some((come.games().len(), 2 * old.unwrap_or(0) + new)))
}

/// Joined anew: a status may have been given since the plan. The boxes first: without its games a
/// ticked one shows nothing, and the same bag would not tick it once they are there.
fn put_statuses(root: &Path, theirs: &GameStatuses, ticked: bool) -> io::Result<usize> {
    let _one = exclusive();
    on_card(root, STATUS)?;
    let finished = read_slot_state(root).finished;
    let come = GameStatuses::coming(root, theirs, &finished)?;
    if come.games().is_empty() {
        return Ok(0);
    }
    keep_once(root, WEB, STATUS).map_err(not_copied)?;
    if !ticked {
        on_card(root, SERIES)?;
        if let Err(e) = tick_firsts(root, &finished, &GameStatuses::read(root), &come) {
            eprintln!("slot: bag: {SERIES}: {e}");
        }
    }
    GameStatuses::join(root, theirs, &finished)?;
    purge(root, WEB, STATUS);
    Ok(1)
}

fn put_setting(root: &Path, path: &str, bytes: &[u8]) -> io::Result<usize> {
    let _one = exclusive();
    let to = on_card(root, path)?;
    keep_once(root, WEB, path).map_err(not_copied)?;
    atomic_write(&to, bytes)?;
    purge(root, WEB, path);
    Ok(1)
}

fn count_collection(told: &mut Preview, change: CollectionImport) -> Option<u64> {
    match change {
        CollectionImport::New { bytes } => {
            told.collections_new += 1;
            Some(bytes)
        }
        CollectionImport::Merged { games, bytes } => {
            told.collections_merged += 1;
            told.collection_games_added += games;
            Some(bytes)
        }
        CollectionImport::Left => {
            told.collections_left += 1;
            None
        }
        CollectionImport::Same => None,
    }
}

fn put_collection(root: &Path, name: &str, bytes: &[u8]) -> io::Result<CollectionImport> {
    let _one = exclusive();
    let mut copied = None;
    let change = import_collection(root, name, bytes, |path| {
        let relative = crate::save_backup::from_root(root, path)
            .ok_or_else(|| io::Error::other("collection is outside the card"))?;
        keep_once(root, WEB, &relative).map_err(not_copied)?;
        copied = Some(relative);
        Ok(())
    })?;
    if let Some(path) = copied {
        purge(root, WEB, &path);
    }
    Ok(change)
}

fn put_state(root: &Path, theirs: &SlotState) -> io::Result<usize> {
    let _one = exclusive();
    on_card(root, STATE)?;
    keep_once(root, WEB, STATE).map_err(not_copied)?;
    let card = read_slot_state(root);
    let mut state = theirs.clone();
    keep_card_keys(&mut state, &card);
    // They are written together: the lists as this bag just left them.
    keep_lists(&mut state, &card);
    mark_applied(root, true)?;
    write_slot_state(root, &state)?;
    purge(root, WEB, STATE);
    Ok(1)
}

struct Failed {
    why: Fault,
    left: Left,
    /// Whether a copy of the old save was made.
    copied: bool,
}

impl<E: Into<Fault>> From<E> for Failed {
    fn from(why: E) -> Failed {
        Failed {
            why: why.into(),
            left: Left::default(),
            copied: false,
        }
    }
}

/// What could not be taken back of a game that was begun.
#[derive(Debug, Default, PartialEq, Eq)]
struct Left {
    mixed: bool,
    resume_aside: bool,
}

/// What a file was before it was written.
enum Was {
    Absent,
    Empty,
    /// It has a copy.
    Kept,
}

/// What was done of a game, to be undone when the rest of it does not follow.
#[derive(Default)]
struct Begun {
    written: Vec<(PathBuf, String, Was)>,
    retired: Vec<StateRing>,
    /// Those copied whole first, for their save is several files.
    folders: Vec<String>,
}

impl Begun {
    fn undo(self, root: &Path) -> Left {
        let mut left = Left::default();
        for (to, path, was) in self.written {
            let back = match was {
                Was::Absent => drop_file(&to),
                Was::Empty => atomic_write(&to, b""),
                Was::Kept => give_back(root, &path, &to),
            };
            if let Err(e) = back {
                eprintln!("slot: bag: {path}: not taken back: {e}");
                left.mixed = true;
            }
        }
        for ring in self.retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: bag: a resume state stays aside: {e}");
                left.resume_aside = true;
            }
        }
        left
    }
}

/// Puts the copy just made of `path` back.
fn give_back(root: &Path, path: &str, to: &Path) -> io::Result<()> {
    let (all, _) = copies(root, WEB, path);
    let copy = all.into_iter().max_by_key(|c| c.at);
    let copy = copy.ok_or(ErrorKind::NotFound)?.path;
    match same_file(&copy, to) {
        // The write that failed did not touch it.
        Ok(true) => Ok(()),
        _ => atomic_copy(&copy, to),
    }
}

/// Writes the files of one game, all of them or none. How many were.
fn put_game(root: &Path, archive: &mut Archive, saves: &[Step]) -> Result<usize, Failed> {
    let _one = exclusive();
    put_alone(root, archive, saves, &mut || false)
}

/// What became of a game new to the card, once there.
enum Put {
    Written(usize),
    /// The very same save came meanwhile.
    Same,
    /// Another one did, or a state to resume.
    Kept,
}

/// Writes a game to a card that keeps its own saves, from all it has in the bag: looked at and
/// written under one lock, so that a save that came since the plan leaves all of it out, and one
/// that comes meanwhile waits. Nothing is ever copied, as nothing is written over.
fn put_new_game(
    root: &Path,
    archive: &mut Archive,
    saves: &Saves,
    items: &[&Item],
    closing: &mut impl FnMut() -> bool,
) -> Result<Put, Failed> {
    let _one = exclusive();
    let mut steps = Vec::new();
    for item in items {
        if closing() {
            return Err(Fault::closing().into());
        }
        let seen = look(root, item, &known_as(&item.path), saves)?;
        match seen.of_game() {
            Change::Same => {}
            Change::New => steps.push(Step::Save {
                item,
                path: seen.path,
                old: None,
            }),
            Change::Replaced => return Ok(Put::Kept),
        }
    }
    if steps.is_empty() {
        return Ok(Put::Same);
    }
    put_alone(root, archive, &steps, closing).map(Put::Written)
}

/// The caller holds [`exclusive`].
fn put_alone(
    root: &Path,
    archive: &mut Archive,
    saves: &[Step],
    closing: &mut impl FnMut() -> bool,
) -> Result<usize, Failed> {
    let (mut kept, mut begun) = (Vec::new(), Begun::default());
    if let Err(why) = write_game(root, archive, saves, closing, &mut kept, &mut begun) {
        let folders = std::mem::take(&mut begun.folders);
        let left = begun.undo(root);
        if !left.mixed {
            folders.iter().for_each(|game| whole::unpacked(root, game));
        }
        let copied = !kept.is_empty();
        return Err(Failed { why, left, copied });
    }
    begun.folders.iter().for_each(|game| whole::unpacked(root, game));
    for old in kept {
        purge(root, WEB, &old);
    }
    for (_, path, _) in &begun.written {
        crate::save_choice::forget_path(root, path);
    }
    Ok(begun.written.len())
}

fn write_game(
    root: &Path,
    archive: &mut Archive,
    saves: &[Step],
    closing: &mut impl FnMut() -> bool,
    kept: &mut Vec<String>,
    begun: &mut Begun,
) -> Result<(), Fault> {
    let mut keep = |path: &str| -> io::Result<Was> {
        match size_there(&on_card(root, path)?).map_err(not_copied)? {
            None => Ok(Was::Absent),
            Some(0) => Ok(Was::Empty),
            Some(size) if size > MAX => Err(not_copied(ErrorKind::FileTooLarge.into())),
            Some(_) => {
                keep_once(root, WEB, path).map_err(not_copied)?;
                kept.push(path.to_owned());
                Ok(Was::Kept)
            }
        }
    };
    // Looked at again: another page, or a sync, may have put a save there since the plan.
    let mut all = Vec::new();
    for save in saves {
        let Step::Save { item, path, old } = save else {
            continue;
        };
        if closing() {
            return Err(Fault::closing());
        }
        let unread = |e: io::Error| Fault::unread(path, &e);
        let there = stored(root, path).map_err(unread)?;
        if item.size == 0 && size_there(&on_card(root, &there)?)?.is_some_and(|size| size > 0) {
            continue;
        }
        let was = keep(&there)?;
        if let Some(old) = old.as_ref().filter(|old| *old != path) {
            keep(&stored(root, old).map_err(unread)?)?;
        }
        all.push((item, path, there, was));
    }
    let games: BTreeSet<String> = all.iter().filter_map(|(_, _, there, _)| whole::game_in(there)).collect();
    for game in games {
        whole::begin(root, whole::WEB, whole::BAG, &game).map_err(not_copied)?;
        begun.folders.push(game);
    }
    for (item, path, there, was) in all {
        if closing() {
            return Err(Fault::closing());
        }
        // Some cores keep the save in their states: resuming one would bring the old save back.
        if item.size > 0 {
            resumes(root, path).map_err(|e| Fault::unread(path, &e))?;
            retire_resumes(root, path, &mut begun.retired)?;
        }
        let to = on_card(root, &there)?;
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        let bytes = read(archive, item)?;
        begun.written.push((to.clone(), there, was));
        atomic_write(&to, &bytes)?;
    }
    Ok(())
}

pub(crate) fn mark_applied(root: &Path, state: bool) -> io::Result<()> {
    // Another bag of the same session may have changed them already.
    let state = state || applied(root) == Some(true);
    fs::write(root.join(DIR).join(APPLIED), if state { STATE } else { "" })
}

/// Whether a bag was unpacked since the application last read the card, and if it changed
/// `slot.state`.
pub(crate) fn applied(root: &Path) -> Option<bool> {
    let what = fs::read(root.join(DIR).join(APPLIED)).ok()?;
    Some(what == STATE.as_bytes())
}

pub(crate) fn clear_applied(root: &Path) {
    if let Err(e) = super::drop_file(&root.join(DIR).join(APPLIED)) {
        eprintln!("slot: bag: {APPLIED}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::bag::check::check;
    use crate::server::bag::contents::CONFIG_FILES;
    use slot_store::{Appearance, WallpaperPick};
    use std::io::Write;

    static GO: AtomicBool = AtomicBool::new(false);
    const SAV: &str = "Saves/GBA/Alpha.sav";
    const ROM: &str = "Games/GBA/Alpha.gba";
    const RESUME: &str = "States/GBA/mgba/Alpha/resume.state";
    const STATUS_FILE: &str = "Config/status.txt";
    const FINISHED: &str = "Config/finished.txt";

    struct Card(tempfile::TempDir);

    impl Card {
        fn new(files: &[(&str, &[u8])]) -> Card {
            let card = Card(tempfile::tempdir().unwrap());
            fs::create_dir_all(card.root().join(DIR)).unwrap();
            for (path, body) in files {
                card.put(path, body);
            }
            card
        }

        fn root(&self) -> &Path {
            self.0.path()
        }

        fn put(&self, path: &str, body: &[u8]) {
            let path = self.root().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }

        fn has(&self, path: &str) -> String {
            fs::read_to_string(self.root().join(path)).unwrap_or_default()
        }

        /// What the copy of today of `path` holds.
        fn copy(&self, path: &str) -> Option<String> {
            let day = fs::read_dir(self.root().join(WEB)).ok()?.next()?.unwrap();
            fs::read_to_string(day.path().join(path)).ok()
        }

        fn preview(&self, bag: &Path) -> Preview {
            preview(self.root(), bag, &check(bag, &GO).unwrap(), &GO)
                .unwrap()
                .0
        }

        fn unpack(&self, bag: &Path) -> Result<Done, Stopped> {
            apply(self.root(), bag, &check(bag, &GO).unwrap(), &GO)
        }
    }

    fn bag(files: &[(&str, &[u8])]) -> tempfile::TempPath {
        let out = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(out.reopen().unwrap());
        let options = zip::write::SimpleFileOptions::default();
        let manifest: (&str, &[u8]) = ("floppy-bag.json", br#"{"format":1}"#);
        for (name, body) in std::iter::once(&manifest).chain(files) {
            zip.start_file(*name, options).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        out.into_temp_path()
    }

    /// The text `slot.state` has for these settings.
    fn state_text(state: &SlotState) -> Vec<u8> {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Config")).unwrap();
        write_slot_state(d.path(), state).unwrap();
        fs::read(d.path().join(STATE)).unwrap()
    }

    #[test]
    fn a_save_the_card_lacks_is_added_and_the_same_one_left() {
        let card = Card::new(&[("Saves/GBA/Beta.sav", b"same")]);
        let bag = bag(&[(SAV, b"new"), ("Saves/GBA/Beta.sav", b"same")]);
        let seen = card.preview(&bag);
        assert_eq!((seen.saves_new, seen.saves_same), (1, 1));
        assert_eq!(card.has(SAV), "", "a preview writes nothing");
        assert_eq!(applied(card.root()), None);
        let done = card.unpack(&bag).unwrap();
        assert_eq!((done.files, &done.changes), (1, &seen));
        assert_eq!(card.has(SAV), "new");
        assert!(!card.root().join("Backups").exists());
    }

    #[test]
    fn another_save_gives_way_once_copied_with_its_resume_state() {
        let card = Card::new(&[(SAV, b"old"), (RESUME, b"state"), (ROM, b"rom")]);
        let bag = bag(&[(SAV, b"new")]);
        let game = Game {
            name: "Alpha".into(),
            platform: "GBA".into(),
            restorable: true,
        };
        assert_eq!(card.preview(&bag).saves_replaced, [game]);
        card.unpack(&bag).unwrap();
        assert_eq!(card.has(SAV), "new");
        assert_eq!(card.copy(SAV).as_deref(), Some("old"));
        assert!(!card.root().join(RESUME).exists());
        assert_eq!(applied(card.root()), Some(false));
    }

    #[test]
    fn without_its_copy_no_save_gives_way() {
        let card = Card::new(&[(SAV, b"old"), (RESUME, b"state"), ("Backups", b"")]);
        let bag = bag(&[
            ("Saves/GBA/Aaa.sav", b"first"),
            (SAV, b"new"),
            ("Saves/GBA/Z.sav", b"z"),
        ]);
        let stopped = card.unpack(&bag).unwrap_err();
        assert_eq!(
            (stopped.files, stopped.at.unwrap().name.as_str()),
            (1, "Alpha")
        );
        assert_eq!(
            (card.has(SAV), card.has(RESUME)),
            ("old".into(), "state".into())
        );
        assert_eq!(
            (card.has("Saves/GBA/Aaa.sav"), card.has("Saves/GBA/Z.sav")),
            ("first".into(), "".into())
        );
    }

    #[test]
    fn a_write_that_fails_leaves_the_old_and_the_same_bag_goes_on() {
        let card = Card::new(&[(SAV, b"old")]);
        // The folder of the next save cannot be made: a file has its name.
        card.put("Saves/SNES", b"");
        let bag = bag(&[(SAV, b"new"), ("Saves/SNES/Beta.sav", b"beta")]);
        let stopped = card.unpack(&bag).unwrap_err();
        assert_eq!(
            (stopped.files, stopped.at.unwrap().name.as_str()),
            (1, "Beta")
        );
        assert_eq!(card.has(SAV), "new");
        fs::remove_file(card.root().join("Saves/SNES")).unwrap();
        assert_eq!(card.unpack(&bag).unwrap().files, 1);
        assert_eq!(card.has("Saves/SNES/Beta.sav"), "beta");
    }

    #[test]
    fn a_full_card_is_told_as_one() {
        let why: Fault = not_copied(io::ErrorKind::StorageFull.into()).into();
        assert_eq!((why.status, why.code), (507, "no_room"));
        let why: Fault = io::Error::from(io::ErrorKind::StorageFull).into();
        assert_eq!((why.status, why.code), (507, "no_room"));
    }

    #[test]
    fn a_page_being_closed_stops_before_the_first_file() {
        let card = Card::new(&[]);
        let bag = bag(&[(SAV, b"new")]);
        let stop = AtomicBool::new(true);
        let stopped = apply(card.root(), &bag, &check(&bag, &GO).unwrap(), &stop).unwrap_err();
        assert_eq!((stopped.files, stopped.why.code), (0, "closing"));
        assert_eq!(card.has(SAV), "");
    }

    #[test]
    fn an_empty_save_takes_the_place_of_nothing() {
        let card = Card::new(&[(SAV, b"old")]);
        let bag = bag(&[(SAV, b"")]);
        assert_eq!(card.unpack(&bag).unwrap().files, 0);
        assert_eq!(card.has(SAV), "old");
    }

    #[test]
    fn a_srm_goes_where_the_game_reads() {
        let card = Card::new(&[(SAV, b"old")]);
        let srm = bag(&[("Saves/GBA/Alpha.srm", b"new")]);
        card.unpack(&srm).unwrap();
        assert_eq!(
            (card.has(SAV), card.copy(SAV)),
            ("new".into(), Some("old".into()))
        );
        assert_eq!(card.has("Saves/GBA/Alpha.srm"), "");
        // Both in the bag: each its own.
        let both = bag(&[(SAV, b"sav"), ("Saves/GBA/Alpha.srm", b"srm")]);
        card.unpack(&both).unwrap();
        assert_eq!(
            (card.has(SAV), card.has("Saves/GBA/Alpha.srm")),
            ("sav".into(), "srm".into())
        );
    }

    #[test]
    fn a_game_of_several_files_counts_once() {
        let card = Card::new(&[("Saves/PSP/SAVEDATA/ULUS1/A.BIN", b"old")]);
        let bag = bag(&[
            ("Saves/PSP/SAVEDATA/ULUS1/A.BIN", b"new"),
            ("Saves/PSP/SAVEDATA/ULUS1/B.BIN", b"new"),
            ("Saves/PORTS/doom/a.cfg", b"new"),
            ("Saves/PORTS/doom/b.cfg", b"new"),
        ]);
        let seen = card.preview(&bag);
        let game = Game {
            name: "ULUS1".into(),
            platform: "PSP".into(),
            restorable: false,
        };
        assert_eq!((seen.saves_new, seen.saves_replaced), (1, vec![game]));
        assert_eq!(card.unpack(&bag).unwrap().files, 4);
    }

    #[test]
    fn lists_are_joined_the_cards_own_games_first() {
        let card = Card::new(&[("Config/favorites.txt", b"gba/Beta\ngba/Alpha\n")]);
        let bag = bag(&[
            (
                "Config/favorites.txt",
                b"gba/Alpha\nsnes/Gamma\nnot a game\n",
            ),
            ("Config/finished.txt", b"gba/Alpha\n"),
        ]);
        assert_eq!(card.preview(&bag).lists_added, [1, 1, 0]);
        card.unpack(&bag).unwrap();
        assert_eq!(
            card.has("Config/favorites.txt"),
            "gba/Beta\ngba/Alpha\nsnes/Gamma\n"
        );
        assert_eq!(card.has("Config/finished.txt"), "gba/Alpha\n");
    }

    #[test]
    fn the_history_keeps_the_cards_games_and_its_length() {
        let list =
            |tag: &str, n: usize| -> String { (0..n).map(|i| format!("gba/{tag}{i}\n")).collect() };
        let mine = list("mine", RECENTS_MAX - 1);
        let card = Card::new(&[("Config/recents.txt", mine.as_bytes())]);
        let theirs = list("theirs", 5);
        let bag = bag(&[("Config/recents.txt", theirs.as_bytes())]);
        card.unpack(&bag).unwrap();
        assert_eq!(
            card.has("Config/recents.txt"),
            format!("{mine}gba/theirs0\n")
        );
        assert_eq!(card.preview(&bag).lists_added, [0, 0, 0]);
    }

    #[test]
    fn a_list_of_the_bag_saved_in_ansi_keeps_its_accents() {
        let card = Card::new(&[("Config/favorites.txt", b"gba/Alpha\n")]);
        let bag = bag(&[("Config/favorites.txt", b"gba/Pok\xe9mon\r\ngba/Alpha\r\n")]);
        assert_eq!(card.preview(&bag).lists_added, [1, 0, 0]);
        card.unpack(&bag).unwrap();
        assert_eq!(
            card.has("Config/favorites.txt"),
            "gba/Alpha\ngba/Pok\u{e9}mon\n"
        );
    }

    #[test]
    fn a_list_that_does_not_read_is_not_written_over() {
        let bag = bag(&[("Config/favorites.txt", b"gba/Alpha\n")]);
        // A folder in its place.
        let card = Card::new(&[("Config/favorites.txt/x", b"")]);
        assert_eq!(card.unpack(&bag).unwrap_err().files, 0);
        assert!(card.root().join("Config/favorites.txt/x").exists());
        // In ANSI too, but longer than any that is joined.
        let long = b"gba/Pok\xe9mon\n".repeat(MAX_LINES + 1);
        let card = Card::new(&[("Config/favorites.txt", &long)]);
        let stopped = card.unpack(&bag).unwrap_err();
        assert_eq!((stopped.files, stopped.why.code), (0, "list_too_long"));
        let there = fs::read(card.root().join("Config/favorites.txt")).unwrap();
        assert!(there == long);
    }

    #[test]
    fn a_list_of_the_card_saved_in_ansi_is_joined_once_copied() {
        const LIST: &str = "Config/favorites.txt";
        // The last is of a console this Floppy does not know.
        let mine: &[u8] = b"gba/Pok\xe9mon\r\ngba/L\x92\x8cuf\r\nnext/Caf\xe9\r\n";
        let bag = bag(&[(LIST, "gba/Alpha\ngba/Pok\u{e9}mon\n".as_bytes())]);
        let card = Card::new(&[(LIST, mine)]);
        assert_eq!(card.preview(&bag).lists_added, [1, 0, 0]);
        assert_eq!(fs::read(card.root().join(LIST)).unwrap(), mine);
        card.unpack(&bag).unwrap();
        assert_eq!(
            card.has(LIST),
            "gba/Pok\u{e9}mon\ngba/L\u{2019}\u{152}uf\nnext/Caf\u{e9}\ngba/Alpha\n"
        );
        let day = fs::read_dir(card.root().join(WEB)).unwrap().next();
        let copy = day.unwrap().unwrap().path().join(LIST);
        assert_eq!(fs::read(copy).unwrap(), mine);
        assert_eq!(card.unpack(&bag).unwrap().files, 0);

        // Without its copy, it stays as it is.
        let card = Card::new(&[(LIST, mine), ("Backups", b"")]);
        let stopped = card.unpack(&bag).unwrap_err();
        assert_eq!((stopped.files, stopped.why.code), (0, "card"));
        assert_eq!(fs::read(card.root().join(LIST)).unwrap(), mine);
    }

    #[test]
    fn a_list_of_the_card_saved_in_utf_16_stays_as_it_is() {
        const LIST: &str = "Config/favorites.txt";
        let mine: &[u8] = b"\xff\xfeg\0b\0a\0/\0A\0\n\0";
        let bag = bag(&[(LIST, b"gba/Beta\n")]);
        let card = Card::new(&[(LIST, mine)]);
        let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap_err();
        assert_eq!((why.code, why.path.as_deref()), ("unread", Some(LIST)));
        // Nor one that came since the plan.
        let card = Card::new(&[]);
        let stopped = late(&card, &bag, || card.put(LIST, mine)).unwrap_err();
        assert_eq!(stopped.why.code, "unread");
        assert_eq!(fs::read(card.root().join(LIST)).unwrap(), mine);
    }

    #[test]
    fn the_mark_before_a_list_is_no_part_of_its_first_game() {
        const LIST: &str = "Config/favorites.txt";
        let bag = bag(&[(LIST, "gba/Alpha\ngba/Pok\u{e9}mon\n".as_bytes())]);
        for mine in [
            &b"\xef\xbb\xbfgba/Pok\xe9mon\r\n"[..],
            b"\xef\xbb\xbfgba/Pok\xc3\xa9mon\r\n",
        ] {
            let card = Card::new(&[(LIST, mine)]);
            card.unpack(&bag).unwrap();
            assert_eq!(card.has(LIST), "gba/Pok\u{e9}mon\ngba/Alpha\n");
        }
    }

    const PLAYED_FILE: &str = "Config/played.txt";

    #[test]
    fn what_was_played_is_joined_and_the_same_bag_adds_nothing_more() {
        let mine: &[u8] = b"100 9 gba/Beta\n50 5 gba/Alpha\n";
        let card = Card::new(&[(PLAYED_FILE, mine)]);
        let bag = bag(&[(PLAYED_FILE, b"70 7 gba/Alpha\n30 6 snes/Gamma\n20 2 gba/Beta\n")]);
        // Not one of the settings a bag puts in place of the card's, and nothing left out.
        let told = Preview { played: true, ..Preview::default() };
        assert_eq!(card.preview(&bag), told);
        assert_eq!(card.has(PLAYED_FILE).as_bytes(), mine, "only looked at");
        let want = "100 9 gba/Beta\n70 7 gba/Alpha\n30 6 snes/Gamma\n";
        assert_eq!(card.unpack(&bag).unwrap().files, 1);
        assert_eq!(card.has(PLAYED_FILE), want);
        assert_eq!(card.copy(PLAYED_FILE).unwrap().as_bytes(), mine);
        let (_, need) = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap();
        assert_eq!(need, 0, "nothing to write, nothing to copy");
        assert_eq!(card.preview(&bag), Preview::default(), "nothing more to tell");
        assert_eq!(card.unpack(&bag).unwrap().files, 0);
        assert_eq!(card.has(PLAYED_FILE), want);
    }

    #[test]
    fn a_game_played_since_the_plan_stays() {
        let card = Card::new(&[(PLAYED_FILE, b"50 5 gba/Alpha\n")]);
        let bag = bag(&[(PLAYED_FILE, b"30 6 snes/Gamma\n")]);
        let late = late(&card, &bag, || card.put(PLAYED_FILE, b"80 8 gba/Late\n50 5 gba/Alpha\n"));
        assert_eq!(late.unwrap().files, 1);
        assert_eq!(card.has(PLAYED_FILE), "80 8 gba/Late\n30 6 snes/Gamma\n50 5 gba/Alpha\n");
    }

    /// The bag's history joins the card's: its games are not ones the card played itself.
    #[test]
    fn a_card_without_a_play_list_starts_it_from_its_own_history() {
        let card = Card::new(&[("Config/recents.txt", b"gba/Mine\n")]);
        let bag = bag(&[(PLAYED_FILE, b"30 6 gba/Alpha\n"), ("Config/recents.txt", b"gba/Other\n")]);
        assert_eq!(card.unpack(&bag).unwrap().files, 2);
        assert_eq!(card.has(PLAYED_FILE), "30 6 gba/Alpha\n0 0 gba/Mine\n");
        assert_eq!(card.has("Config/recents.txt"), "gba/Mine\ngba/Other\n");
    }

    #[test]
    fn a_play_list_of_the_card_that_does_not_read_is_left_as_it_is() {
        let bag = bag(&[(SAV, b"new"), (PLAYED_FILE, b"30 6 gba/Alpha\n")]);
        let saves = self::bag(&[(SAV, b"new")]);
        let long = b"7 8 gba/Zelda\n".repeat(slot_store::LIST_MAX as usize / 14 + 1);
        let card = Card::new(&[(PLAYED_FILE, &long)]);
        let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap_err();
        assert_eq!((why.code, why.path.as_deref()), ("unread", Some(PLAYED_FILE)));
        assert_eq!(card.unpack(&bag).unwrap_err().files, 0);
        assert!(card.has(PLAYED_FILE).as_bytes() == long, "written over");
        // A bag without that list has nothing to do with it.
        assert_eq!(card.unpack(&saves).unwrap().files, 1);
    }

    /// Without its copy, it stays as it is.
    #[test]
    fn what_was_played_is_copied_before_it_is_joined() {
        let mine: &[u8] = b"50 5 gba/Alpha\n";
        let card = Card::new(&[(PLAYED_FILE, mine), ("Backups", b"")]);
        let stopped = card.unpack(&bag(&[(PLAYED_FILE, b"70 7 gba/Alpha\n")])).unwrap_err();
        assert_eq!((stopped.files, stopped.why.code), (0, "card"));
        assert_eq!(card.has(PLAYED_FILE).as_bytes(), mine);
    }

    #[test]
    fn the_room_asked_counts_what_was_played() {
        let card = Card::new(&[(PLAYED_FILE, &b"5 5 gba/Alpha\n".repeat(20))]);
        let bag = bag(&[(PLAYED_FILE, b"70 7 gba/Beta\n")]);
        let (_, need) = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap();
        // The copy of the 280 bytes there, and the new file.
        assert!(need >= 280 + 14 + SPARE, "{need}");
    }

    #[test]
    fn a_status_comes_for_a_game_that_has_none_here() {
        let mine: &[u8] = b"hold gba/Alpha\n";
        let card = Card::new(&[(STATUS_FILE, mine), (FINISHED, b"gba/Done\n"), (SERIES, b"Zelda\n")]);
        let bag = bag(&[(STATUS_FILE, b"try gba/Alpha\nplaying gba/Beta\nplaying gba/Done\nlater gba/Newer\n")]);
        let told = Preview { statuses_added: 1, ..Preview::default() };
        assert_eq!(card.preview(&bag), told);
        assert_eq!((card.has(STATUS_FILE).as_bytes(), card.has(SERIES)), (mine, "Zelda\n".into()), "only looked at");
        let done = card.unpack(&bag).unwrap();
        assert_eq!((done.files, done.changes), (1, told));
        let want = "hold gba/Alpha\nplaying gba/Beta\n";
        assert_eq!(card.has(STATUS_FILE), want);
        assert_eq!(card.copy(STATUS_FILE).unwrap().as_bytes(), mine);
        let (again, need) = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap();
        assert_eq!((again, need), (Preview::default(), 0), "nothing more to tell");
        assert_eq!(card.unpack(&bag).unwrap().files, 0);
        assert_eq!(card.has(STATUS_FILE), want);
    }

    /// Finished is a status too: that of the bag does not take the place of the one here.
    #[test]
    fn a_game_with_a_status_here_is_not_finished_by_a_bag() {
        let card = Card::new(&[(STATUS_FILE, b"playing gba/Alpha\n")]);
        let bag = bag(&[(FINISHED, b"gba/Alpha\ngba/Beta\n")]);
        assert_eq!(card.preview(&bag).lists_added, [0, 1, 0]);
        card.unpack(&bag).unwrap();
        assert_eq!(card.has(FINISHED), "gba/Beta\n");
        assert_eq!(card.has(STATUS_FILE), "playing gba/Alpha\n");
        assert_eq!(card.preview(&bag), Preview::default());
    }

    /// As its own card shows it, a game in both files of the bag is finished.
    #[test]
    fn a_game_finished_in_the_bag_comes_finished_alone() {
        let card = Card::new(&[(SERIES, b"")]);
        let bag = bag(&[(FINISHED, b"gba/Alpha\n"), (STATUS_FILE, b"playing gba/Alpha\n")]);
        assert_eq!(card.preview(&bag), Preview { lists_added: [0, 1, 0], ..Preview::default() });
        card.unpack(&bag).unwrap();
        assert_eq!((card.has(FINISHED), card.has(STATUS_FILE)), ("gba/Alpha\n".into(), String::new()));
    }

    #[test]
    fn a_status_given_since_the_plan_stays() {
        let card = Card::new(&[]);
        let bag = bag(&[(STATUS_FILE, b"try gba/Alpha\ntry gba/Beta\n")]);
        let late = late(&card, &bag, || card.put(STATUS_FILE, b"hold gba/Alpha\n"));
        assert_eq!(late.unwrap().files, 1);
        assert_eq!(card.has(STATUS_FILE), "hold gba/Alpha\ntry gba/Beta\n");
    }

    #[test]
    fn statuses_of_the_card_that_do_not_read_are_left_as_they_are() {
        let long = b"try gba/Zelda\n".repeat(slot_store::LIST_MAX as usize / 14 + 1);
        let card = Card::new(&[(STATUS_FILE, &long)]);
        let with = bag(&[(SAV, b"new"), (STATUS_FILE, b"hold gba/Alpha\n")]);
        let why = preview(card.root(), &with, &check(&with, &GO).unwrap(), &GO).unwrap_err();
        assert_eq!((why.code, why.path.as_deref()), ("unread", Some(STATUS_FILE)));
        assert_eq!(card.unpack(&with).unwrap_err().files, 0);
        assert!(card.has(STATUS_FILE).as_bytes() == long, "written over");
        // A bag without them has nothing to do with them.
        assert_eq!(card.unpack(&bag(&[(SAV, b"new")])).unwrap().files, 1);
    }

    /// Without its copy, it stays as it is.
    #[test]
    fn the_statuses_are_copied_before_they_are_joined() {
        let mine: &[u8] = b"hold gba/Alpha\n";
        let card = Card::new(&[(STATUS_FILE, mine), ("Backups", b"")]);
        let stopped = card.unpack(&bag(&[(STATUS_FILE, b"try gba/Beta\n")])).unwrap_err();
        assert_eq!((stopped.files, stopped.why.code), (0, "card"));
        assert_eq!(card.has(STATUS_FILE).as_bytes(), mine);
    }

    #[test]
    fn the_room_asked_counts_the_statuses() {
        let card = Card::new(&[(STATUS_FILE, &b"try gba/Alpha\n".repeat(20))]);
        let bag = bag(&[(STATUS_FILE, b"hold gba/Beta\n")]);
        let (_, need) = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap();
        // The copy of the 280 bytes there, the new file, which has them too, and the boxes.
        assert!(need >= 2 * 280 + 14 + 2 * SPARE, "{need}");
    }

    #[test]
    fn statuses_no_card_would_read_leave_the_rest_of_the_bag() {
        let long = b"try gba/Zelda\n".repeat(MAX_CONFIG as usize / 14 + 1);
        for bad in [&b"\xff\xfet\0r\0y\0"[..], b"try gba/\xe9\x81\n", &long] {
            let card = Card::new(&[(STATUS_FILE, b"hold gba/Alpha\n")]);
            let bag = bag(&[(STATUS_FILE, bad), (SAV, b"new"), (FINISHED, b"gba/Beta\n")]);
            let told = card.preview(&bag);
            assert_eq!((told.ignored, told.saves_new, told.statuses_added), (1, 1, 0));
            assert_eq!(card.unpack(&bag).unwrap().files, 2);
            assert_eq!(card.has(STATUS_FILE), "hold gba/Alpha\n");
            assert_eq!((card.has(SAV), card.has(FINISHED)), ("new".into(), "gba/Beta\n".into()));
        }
    }

    #[test]
    fn statuses_saved_in_ansi_keep_their_accents() {
        let card = Card::new(&[(STATUS_FILE, b"hold gba/Pok\xe9mon\n")]);
        let bag = bag(&[(STATUS_FILE, b"try gba/Pok\xe9mon\r\nplaying gba/\xc9meraude\r\n")]);
        assert_eq!(card.preview(&bag).statuses_added, 1);
        card.unpack(&bag).unwrap();
        assert_eq!(card.has(STATUS_FILE), "hold gba/Pok\u{e9}mon\nplaying gba/\u{c9}meraude\n");
    }

    /// As on the console: the first game of a status ticks its box, one the player unticked stays so
    /// while its status has games. The boxes the bag brings are the player's own, taken as they are.
    #[test]
    fn the_first_game_of_a_status_ticks_its_box() {
        let come: (&str, &[u8]) = (STATUS_FILE, b"try gba/A\nplaying gba/B\nhold gbav/Film\n");
        let boxes = |card: &[(&str, &[u8])], with: &[(&str, &[u8])]| {
            let card = Card::new(card);
            fs::create_dir_all(card.root().join("Config")).unwrap();
            card.unpack(&bag(&[&[come], with].concat())).unwrap();
            card.has(SERIES)
        };
        assert_eq!(boxes(&[(SERIES, b"Zelda\n")], &[]), "Zelda\nTo Try Games\nPlaying Games\n");
        assert_eq!(boxes(&[(SERIES, b""), (STATUS_FILE, b"playing gba/C\n")], &[]), "To Try Games\n");
        assert_eq!(boxes(&[(SERIES, b"To Try Games\n")], &[]), "To Try Games\nPlaying Games\n");
        // The file it makes keeps the Finished shelf a card without one shows.
        let all = "Finished Games\nTo Try Games\nPlaying Games\n";
        assert_eq!(boxes(&[(FINISHED, b"gba/C\n")], &[]), all);
        assert_eq!(boxes(&[], &[(FINISHED, b"gba/C\n")]), all);
        // The bag's own, the same as the card's or not.
        assert_eq!(boxes(&[], &[(SERIES, b"To Try Games\n")]), "To Try Games\n");
        assert_eq!(boxes(&[(SERIES, b"Zelda\n")], &[(SERIES, b"Zelda\n")]), "Zelda\n");
    }

    /// Boxes that do not read are left, and stop nothing.
    #[test]
    fn a_status_comes_even_when_its_box_cannot_be_ticked() {
        let card = Card::new(&[(SERIES, b"\xff\n")]);
        assert_eq!(card.unpack(&bag(&[(STATUS_FILE, b"try gba/A\n")])).unwrap().files, 1);
        assert_eq!(card.has(STATUS_FILE), "try gba/A\n");
        assert_eq!(fs::read(card.root().join(SERIES)).unwrap(), b"\xff\n");
    }

    #[test]
    fn settings_give_way_once_copied() {
        let plain = CONFIG_FILES
            .into_iter()
            .filter(|n| ![STATE, PLAYED_FILE, STATUS_FILE].contains(n) && !LISTS.contains(n));
        let plain: Vec<&str> = plain.collect();
        let of = |body: &'static [u8]| plain.iter().map(|n| (*n, body)).collect::<Vec<_>>();
        let card = Card::new(&of(b"old"));
        let bag = bag(&of(b"new"));
        assert_eq!(card.preview(&bag).settings_replaced, plain.len());
        card.unpack(&bag).unwrap();
        for name in plain {
            assert_eq!(card.has(name), "new", "{name}");
            assert_eq!(card.copy(name).as_deref(), Some("old"), "{name}");
        }
        assert_eq!(applied(card.root()), Some(false));
    }

    /// Two states apart in every key that belongs to the card, and in a few that do not.
    fn mine_and_theirs() -> (SlotState, SlotState) {
        let game = |stem: &str| Recent {
            platform: Platform::Gba,
            stem: stem.into(),
        };
        let listed = |shelf: &str| {
            let mut views = slot_store::ShelfViews::default();
            views.set(shelf, slot_store::ShelfView::List);
            views
        };
        let mine = SlotState {
            shelf_views: listed("gba"),
            shelf: Some("gba".into()),
            shelf_cart: Some(game("Mine")),
            wallpapers_given: true,
            pixel_wallpapers_given: true,
            collection_wallpapers_given: true,
            clock_set: true,
            language_picked: true,
            nickname: "Mine".into(),
            ..SlotState::default()
        };
        let theirs = SlotState {
            shelf_views: listed("collection/Theirs"),
            cart: Some("Theirs".into()),
            cart_platform: Some(Platform::Snes),
            shelf: Some("snes".into()),
            shelf_cart: Some(game("Theirs")),
            wifi_off: true,
            nickname: "Theirs".into(),
            appearance: Appearance::Light,
            volume: 12,
            pixel_ui: true,
            wallpaper: WallpaperPick::File("Gone.png".into()),
            ..SlotState::default()
        };
        (mine, theirs)
    }

    #[test]
    fn a_list_changed_while_the_settings_are_put_stays_as_changed() {
        const LIST: &str = "Config/finished.txt";
        for (before, after) in [("gba/Alpha\n", ""), ("", "gba/Alpha\n")] {
            let card = Card::new(&[(LIST, before.as_bytes())]);
            // The bag's own lists are the other way round.
            let theirs = Card::new(&[(LIST, after.as_bytes())]);
            let mut state = read_slot_state(theirs.root());
            keep_lists(&mut state, &read_slot_state(card.root()));
            card.put(LIST, after.as_bytes());
            write_slot_state(card.root(), &state).unwrap();
            assert_eq!(card.has(LIST), after);
        }
    }

    #[test]
    fn slot_state_brings_the_players_settings_and_leaves_the_cards() {
        let (mine, theirs) = mine_and_theirs();
        let card = Card::new(&[]);
        fs::create_dir_all(card.root().join("Config")).unwrap();
        write_slot_state(card.root(), &mine).unwrap();
        let before = card.has(STATE);
        let bag = bag(&[
            (STATE, &state_text(&theirs)),
            ("Config/finished.txt", b"gba/Alpha\n"),
        ]);
        assert_eq!(card.preview(&bag).settings_replaced, 1);
        card.unpack(&bag).unwrap();
        let now = read_slot_state(card.root());
        assert!(
            now.cart.is_none_or(|c| c.is_empty()),
            "a game was put in the slot"
        );
        assert_eq!(now.cart_platform, None);
        assert_eq!((now.shelf, now.shelf_cart), (mine.shelf, mine.shelf_cart));
        assert_eq!(now.shelf_views, mine.shelf_views);
        assert!(now.wallpapers_given && now.pixel_wallpapers_given);
        assert!(now.collection_wallpapers_given && now.clock_set && now.language_picked);
        assert!(!now.wifi_off);
        assert_eq!(now.nickname, "Mine");
        assert_eq!(
            (now.appearance, now.volume, now.pixel_ui),
            (Appearance::Light, 12, true)
        );
        assert_eq!(now.wallpaper, theirs.wallpaper);
        assert_eq!(now.finished.len(), 1, "the list just joined was lost");
        assert_eq!(card.copy(STATE), Some(before));
        assert_eq!(applied(card.root()), Some(true));
    }

    #[test]
    fn a_slot_state_that_differs_only_by_the_cards_keys_changes_nothing() {
        let (mine, theirs) = mine_and_theirs();
        let card = Card::new(&[(STATE, &state_text(&theirs))]);
        let mut same = theirs;
        keep_card_keys(&mut same, &mine);
        let bag = bag(&[(STATE, &state_text(&same))]);
        assert_eq!(card.unpack(&bag).unwrap().files, 0);
        assert_eq!(applied(card.root()), None);
    }

    #[test]
    fn a_slot_state_that_does_not_read_is_left_out() {
        let (mine, _) = mine_and_theirs();
        let text = state_text(&mine);
        let card = Card::new(&[(STATE, &text)]);
        let bag = bag(&[(STATE, b"brightness=900\n")]);
        assert_eq!(card.preview(&bag).ignored, 1);
        card.unpack(&bag).unwrap();
        assert_eq!(card.has(STATE).as_bytes(), text);
    }

    #[test]
    fn the_same_bag_twice_changes_nothing_the_second_time() {
        let (mine, theirs) = mine_and_theirs();
        let card = Card::new(&[(SAV, b"old"), (STATE, &state_text(&mine))]);
        let bag = bag(&[
            (SAV, b"new"),
            ("Saves/SNES/Beta.srm", b"beta"),
            (STATE, &state_text(&theirs)),
            ("Config/favorites.txt", b"gba/Alpha\n"),
            ("Config/visibility.txt", b"game=gba/Alpha\n"),
        ]);
        assert_eq!(card.unpack(&bag).unwrap().files, 5);
        let again = card.unpack(&bag).unwrap();
        assert_eq!(again.files, 0);
        assert_eq!(
            again.changes,
            Preview {
                saves_same: 2,
                ..Preview::default()
            }
        );
    }

    #[test]
    fn the_room_asked_is_for_the_new_and_the_copy_of_the_old() {
        let card = Card::new(&[(SAV, &[1; 300])]);
        let bag = bag(&[(SAV, &[2; 500])]);
        let (_, need) = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap();
        assert_eq!(need, 800 + SPARE);
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_written_through_a_link() {
        let card = Card::new(&[("Config/wifi.conf", b"psk"), ("Saves/GBA/x", b"")]);
        let link = |to: &str, at: &str| {
            std::os::unix::fs::symlink(card.root().join(to), card.root().join(at)).unwrap();
        };
        link("Config/wifi.conf", SAV);
        link("Config", "Saves/SNES");
        for path in [SAV, "Saves/SNES/wifi.sav"] {
            assert_eq!(card.unpack(&bag(&[(path, b"new")])).unwrap_err().files, 0);
        }
        assert_eq!(card.has("Config/wifi.conf"), "psk");
        assert!(!card.root().join("Config/wifi.sav").exists());
    }

    #[test]
    fn a_page_being_closed_leaves_no_game_half_done() {
        let card = Card::new(&[]);
        let bag = bag(&[
            ("Saves/PSP/SAVEDATA/ULUS1/A.BIN", b"a"),
            ("Saves/PSP/SAVEDATA/ULUS1/B.BIN", b"b"),
            ("Saves/PSP/SAVEDATA/ULUS2/A.BIN", b"a"),
        ]);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let mut asked = 0;
        let stopped = carry_out(card.root(), &bag, steps, || {
            asked += 1;
            asked > 1
        });
        let stopped = stopped.unwrap_err();
        assert!(!stopped.mixed);
        assert_eq!(
            (stopped.files, stopped.at.unwrap().name.as_str()),
            (2, "ULUS2")
        );
        assert_eq!(card.has("Saves/PSP/SAVEDATA/ULUS1/B.BIN"), "b");
        // The same bag does the rest.
        assert_eq!(card.unpack(&bag).unwrap().files, 1);
    }

    #[test]
    fn a_page_being_closed_stops_the_plan() {
        let card = Card::new(&[]);
        let bag = bag(&[(SAV, b"new")]);
        let stop = AtomicBool::new(true);
        let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &stop).unwrap_err();
        assert_eq!((why.status, why.code), (503, "closing"));
    }

    #[test]
    fn a_srm_the_new_save_would_hide_is_copied_first() {
        let srm = "Saves/GBA/Alpha.srm";
        for empty_sav in [false, true] {
            let card = Card::new(&[(srm, b"old")]);
            if empty_sav {
                card.put(SAV, b"");
            }
            let same = bag(&[(SAV, b"old")]);
            assert_eq!(card.preview(&same).saves_same, 1);
            let bag = bag(&[(SAV, b"new")]);
            assert_eq!(card.preview(&bag).saves_replaced.len(), 1);
            card.unpack(&bag).unwrap();
            assert_eq!(card.has(SAV), "new");
            assert_eq!(card.copy(srm).as_deref(), Some("old"));
        }
    }

    #[test]
    fn what_joins_a_list_or_the_settings_meanwhile_stays() {
        let (mine, theirs) = mine_and_theirs();
        let card = Card::new(&[("Config/favorites.txt", b"gba/Beta\n")]);
        write_slot_state(card.root(), &mine).unwrap();
        card.put("Config/favorites.txt", b"gba/Beta\n");
        let bag = bag(&[
            ("Config/favorites.txt", b"gba/Alpha\n"),
            (STATE, &state_text(&theirs)),
        ]);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        card.put("Config/favorites.txt", b"gba/Beta\nsnes/Late\n");
        let mut late = read_slot_state(card.root());
        late.nickname = "Late".into();
        write_slot_state(card.root(), &late).unwrap();
        carry_out(card.root(), &bag, steps, || false).unwrap();
        assert_eq!(
            card.has("Config/favorites.txt"),
            "gba/Beta\nsnes/Late\ngba/Alpha\n"
        );
        assert_eq!(read_slot_state(card.root()).nickname, "Late");
    }

    #[test]
    fn the_settings_are_told_changed_only_once_they_are() {
        let (_, theirs) = mine_and_theirs();
        let card = Card::new(&[("Saves/SNES", b"")]);
        let bag = bag(&[
            (SAV, b"new"),
            ("Saves/SNES/Beta.sav", b"beta"),
            (STATE, &state_text(&theirs)),
        ]);
        assert_eq!(card.unpack(&bag).unwrap_err().files, 1);
        assert_eq!(applied(card.root()), Some(false));
    }

    #[test]
    fn a_new_start_has_read_the_card_already() {
        let card = Card::new(&[]);
        mark_applied(card.root(), true).unwrap();
        crate::root::ensure(card.root());
        assert_eq!(applied(card.root()), None);
    }

    #[test]
    fn a_console_folder_in_other_letters_is_the_consoles() {
        let card = Card::new(&[(SAV, b"old"), (RESUME, b"state")]);
        let bag = bag(&[("Saves/gba/Alpha.sav", b"new")]);
        let seen = card.preview(&bag);
        assert_eq!(seen.saves_replaced[0].platform, "GBA");
        card.unpack(&bag).unwrap();
        assert_eq!(card.has(SAV), "new");
        assert!(!card.root().join(RESUME).exists());
    }

    #[test]
    fn a_save_that_came_since_the_plan_is_copied_first() {
        let card = Card::new(&[]);
        let bag = bag(&[(SAV, b"new")]);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        card.put(SAV, b"late");
        carry_out(card.root(), &bag, steps, || false).unwrap();
        assert_eq!(card.has(SAV), "new");
        assert_eq!(card.copy(SAV).as_deref(), Some("late"));
    }

    #[test]
    fn a_save_gone_since_the_plan_stops_nothing() {
        let card = Card::new(&[(SAV, b"old")]);
        let bag = bag(&[(SAV, b"new")]);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        fs::remove_file(card.root().join(SAV)).unwrap();
        carry_out(card.root(), &bag, steps, || false).unwrap();
        assert_eq!(card.has(SAV), "new");
    }

    #[test]
    fn an_older_srm_of_the_bag_does_not_become_the_save() {
        let srm = "Saves/GBA/Alpha.srm";
        let card = Card::new(&[(srm, b"good")]);
        let bag = bag(&[(SAV, b"good"), (srm, b"older")]);
        card.unpack(&bag).unwrap();
        assert_eq!(
            (card.has(SAV), card.has(srm)),
            ("good".into(), "older".into())
        );
        assert_eq!(card.copy(srm).as_deref(), Some("good"));
        assert_eq!(card.unpack(&bag).unwrap().files, 0);
    }

    /// `ulus1` comes after `ULUS2` in the bag, and is the folder `ULUS1` to a card.
    #[test]
    fn a_game_written_in_two_cases_is_unpacked_in_one_go() {
        for there in [None, Some("Saves/PSP/SAVEDATA/ULUS1/OLD.BIN")] {
            let card = Card::new(&[]);
            if let Some(there) = there {
                card.put(there, b"old");
            }
            let bag = bag(&[
                ("Saves/PSP/SAVEDATA/ULUS1/A.BIN", b"a"),
                ("Saves/PSP/SAVEDATA/ULUS2/A.BIN", b"a"),
                ("Saves/PSP/SAVEDATA/ulus1/B.BIN", b"b"),
            ]);
            assert_eq!(card.preview(&bag).saves_new, 2, "{there:?}");
            let checked = check(&bag, &GO).unwrap();
            let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
            let mut asked = 0;
            let stopped = carry_out(card.root(), &bag, steps, || {
                asked += 1;
                asked > 1
            });
            let stopped = stopped.unwrap_err();
            assert_eq!((stopped.files, stopped.mixed), (2, false), "{there:?}");
            assert_eq!(stopped.at.unwrap().name, "ULUS2");
        }
    }

    #[test]
    fn a_game_of_very_many_files_does_not_hold_back_the_power() {
        let card = Card::new(&[]);
        let names: Vec<String> = (0..300).map(|i| format!("Saves/PORTS/x/{i:03}")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        let bag = bag(&files);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let mut asked = 0;
        let stopped = carry_out(card.root(), &bag, steps, || {
            asked += 1;
            asked > 1
        });
        let stopped = stopped.unwrap_err();
        assert_eq!((stopped.files, stopped.mixed), (256, true));
    }

    /// The plan of `bag`, then `meanwhile` on the card, then the plan carried out.
    fn late(card: &Card, bag: &Path, meanwhile: impl FnOnce()) -> Result<Done, Stopped> {
        let checked = check(bag, &GO).unwrap();
        let steps = plan(card.root(), bag, &checked, &GO).unwrap();
        meanwhile();
        carry_out(card.root(), bag, steps, || false)
    }

    /// The same when the card keeps its own saves.
    fn late_kept(card: &Card, bag: &Path, meanwhile: impl FnOnce()) -> Result<Done, Stopped> {
        let mut checked = check(bag, &GO).unwrap();
        checked.keep = true;
        let steps = plan(card.root(), bag, &checked, &GO).unwrap();
        assert_eq!(steps.changes.saves_new, 1);
        meanwhile();
        carry_out(card.root(), bag, steps, || false)
    }

    /// Nothing of the game was brought, and the answer says so.
    fn left_as_it_was(card: &Card, done: Done, name: &str) {
        let told = done.changes.json();
        assert_eq!(done.files, 0, "{told}");
        assert!(!card.root().join("Backups").exists(), "nothing to copy");
        assert_eq!(
            (&told["saves_new"], &told["saves_same"]),
            (&json!(0), &json!(0))
        );
        assert_eq!(told["saves_without_game"], 0);
        assert_eq!(told["saves_replaced"], json!([]));
        assert_eq!(told["saves_kept"][0]["name"], name, "{told}");
        assert_eq!(told["saves_kept"][0]["restorable"], false);
    }

    #[test]
    fn a_save_that_came_since_the_plan_is_kept_when_asked() {
        const SRM: &str = "Saves/GBA/Alpha.srm";
        // Written over, hidden by a `.sav`, or hiding the `.srm` that comes.
        for (theirs, came) in [(SAV, SAV), (SAV, SRM), (SRM, SAV), (SRM, SRM)] {
            let card = Card::new(&[]);
            let bag = bag(&[(theirs, b"old")]);
            let done = late_kept(&card, &bag, || card.put(came, b"late")).unwrap();
            assert_eq!(card.has(came), "late", "{theirs} {came}");
            assert!(came == theirs || !card.root().join(theirs).exists());
            left_as_it_was(&card, done, "Alpha");
        }
    }

    #[test]
    fn a_resume_state_that_came_since_the_plan_is_kept_when_asked() {
        let card = Card::new(&[]);
        let bag = bag(&[(SAV, b"old")]);
        let done = late_kept(&card, &bag, || card.put(RESUME, b"late")).unwrap();
        assert_eq!(card.has(RESUME), "late");
        assert!(!card.root().join(SAV).exists());
        left_as_it_was(&card, done, "Alpha");
    }

    #[test]
    fn a_folder_of_saves_that_came_since_the_plan_is_kept_whole_when_asked() {
        const PSP: &str = "Saves/PSP/SAVEDATA/ULUS1";
        let (data, icon) = (format!("{PSP}/DATA.BIN"), format!("{PSP}/ICON0.PNG"));
        let bag = bag(&[(&data, b"old"), (&icon, b"icon")]);
        let card = Card::new(&[]);
        let done = late_kept(&card, &bag, || card.put(&icon, b"late")).unwrap();
        assert_eq!(
            (card.has(&data), card.has(&icon)),
            ("".into(), "late".into())
        );
        left_as_it_was(&card, done, "ULUS1");
        // The file that was the same is no more: the folder is another save now.
        let card = Card::new(&[(&data, b"old")]);
        let done = late_kept(&card, &bag, || card.put(&data, b"late")).unwrap();
        assert_eq!(
            (card.has(&data), card.has(&icon)),
            ("late".into(), "".into())
        );
        left_as_it_was(&card, done, "ULUS1");
    }

    #[test]
    fn a_game_left_as_it_was_does_not_stop_the_next() {
        let card = Card::new(&[("Config/favorites.txt", b"gba/Alpha\n")]);
        let bag = bag(&[
            (SAV, b"old"),
            ("Saves/GBA/Beta.sav", b"beta"),
            ("Config/favorites.txt", b"gba/Beta\n"),
        ]);
        let mut checked = check(&bag, &GO).unwrap();
        checked.keep = true;
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        card.put(SAV, b"late");
        let done = carry_out(card.root(), &bag, steps, || false).unwrap();
        assert_eq!((card.has(SAV), done.files), ("late".into(), 2));
        assert_eq!(card.has("Saves/GBA/Beta.sav"), "beta");
        let told = done.changes.json();
        assert_eq!(
            (&told["saves_new"], &told["saves_without_game"]),
            (&json!(1), &json!(1))
        );
    }

    #[test]
    fn the_same_save_that_came_since_the_plan_is_neither_copied_nor_kept_apart() {
        let card = Card::new(&[]);
        let bag = bag(&[(SAV, b"same")]);
        let done = late_kept(&card, &bag, || card.put(SAV, b"same")).unwrap();
        assert_eq!((card.has(SAV), done.files), ("same".into(), 0));
        assert!(!card.root().join("Backups").exists());
        assert_eq!((done.changes.saves_new, done.changes.saves_same), (0, 1));
        assert_eq!(done.changes.saves_without_game, 0);
    }

    #[test]
    fn a_game_of_very_many_files_is_brought_or_left_whole_when_asked() {
        let names: Vec<String> = (0..300).map(|i| format!("Saves/PORTS/x/{i:03}")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        let bag = bag(&files);
        let card = Card::new(&[]);
        let done = late_kept(&card, &bag, || ()).unwrap();
        assert_eq!((done.files, done.changes.saves_new), (300, 1));
        // The last of its files alone keeps out all the others.
        let card = Card::new(&[]);
        let done = late_kept(&card, &bag, || card.put(&names[299], b"late")).unwrap();
        assert_eq!(card.has(&names[299]), "late");
        assert!(!card.root().join(&names[0]).exists());
        left_as_it_was(&card, done, "x");
    }

    /// The names of a game of so many files that a card without `keep` takes it in several goes.
    fn very_many() -> Vec<String> {
        (0..300).map(|i| format!("Saves/PORTS/x/{i:03}")).collect()
    }

    /// Brings [`very_many`] while another page puts `at`, once the first file is written. How many
    /// files of the bag that page found there when its turn came.
    fn one_comes_during(card: &Card, at: &str) -> (Result<Done, Stopped>, usize) {
        let names = very_many();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        let bag = bag(&files);
        let mut checked = check(&bag, &GO).unwrap();
        checked.keep = true;
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let mut other = None;
        let done = carry_out(card.root(), &bag, steps, || {
            if other.is_none() && card.has(&names[0]) == "x" {
                let (root, names, at) = (card.root().to_owned(), names.clone(), at.to_owned());
                let (tell, told) = std::sync::mpsc::channel();
                other = Some(std::thread::spawn(move || {
                    let _one = exclusive();
                    let there = names.iter().filter(|n| root.join(n).exists()).count();
                    fs::write(root.join(at), b"late").unwrap();
                    let _ = tell.send(());
                    there
                }));
                // Time enough to come in, if it is let in.
                let _ = told.recv_timeout(std::time::Duration::from_millis(500));
            }
            false
        });
        (done, other.unwrap().join().unwrap())
    }

    /// A file still to be written: the game was stopped at, and never finished.
    #[test]
    fn a_save_that_comes_during_its_game_waits_for_all_of_it_when_kept() {
        let (card, late) = (Card::new(&[]), &very_many()[299]);
        let (done, there) = one_comes_during(&card, late);
        let done = done.unwrap();
        assert_eq!((done.files, done.changes.saves_new, there), (300, 1, 300));
        assert_eq!(card.has(late), "late");
    }

    /// A file already written: the rest went beside it, and nothing said so.
    #[test]
    fn a_save_put_over_one_just_brought_waits_for_the_whole_game_when_kept() {
        let (card, late) = (Card::new(&[]), &very_many()[0]);
        let (done, there) = one_comes_during(&card, late);
        let done = done.unwrap();
        assert_eq!((done.files, done.changes.saves_new, there), (300, 1, 300));
        assert_eq!(card.has(late), "late");
    }

    /// The `.srm` the bag brings is no save of the card to the `.sav` that follows it.
    #[test]
    fn a_game_of_very_many_files_does_not_take_its_own_srm_for_the_cards() {
        let more: Vec<String> = (0..298)
            .map(|i| format!("Saves/GBA/Alpha.a{i:03}"))
            .collect();
        let mut files: Vec<(&str, &[u8])> = vec![("Saves/GBA/Alpha.SRM", b"srm")];
        files.extend(more.iter().map(|n| (n.as_str(), &b"x"[..])));
        files.push((SAV, b"sav"));
        let card = Card::new(&[]);
        let done = late_kept(&card, &bag(&files), || ()).unwrap();
        assert_eq!((done.files, done.changes.saves_new), (300, 1));
        assert_eq!(card.has(SAV), "sav");
        assert!(!card.root().join("Backups").exists());
    }

    /// The power waits for one file, not for the game: what was written of it goes away.
    #[test]
    fn a_page_being_closed_takes_back_a_game_begun_when_kept() {
        let names = very_many();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        let bag = bag(&files);
        let card = Card::new(&[]);
        let mut checked = check(&bag, &GO).unwrap();
        checked.keep = true;
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let stopped = carry_out(card.root(), &bag, steps, || card.has(&names[9]) == "x");
        let stopped = stopped.unwrap_err();
        assert_eq!((stopped.files, stopped.mixed), (0, false));
        assert_eq!(stopped.why.code, "closing");
        assert!(names.iter().all(|n| !card.root().join(n).exists()));
        // The same bag brings it whole.
        assert_eq!(late_kept(&card, &bag, || ()).unwrap().files, 300);
    }

    /// The whole of it is looked at first: the power does not wait for that either.
    #[test]
    fn a_page_being_closed_stops_a_game_being_looked_at() {
        let card = Card::new(&[]);
        let bag = bag(&[("Saves/PORTS/x/a", b"a"), ("Saves/PORTS/x/b", b"b")]);
        let mut checked = check(&bag, &GO).unwrap();
        checked.keep = true;
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let mut asked = 0;
        let stopped = carry_out(card.root(), &bag, steps, || {
            asked += 1;
            asked > 2
        });
        let stopped = stopped.unwrap_err();
        assert_eq!((stopped.files, stopped.mixed), (0, false));
        assert_eq!(stopped.why.code, "closing");
        assert!(!card.root().join("Saves/PORTS").exists());
    }

    /// A card gives long names a short one too, that it answers to and does not list.
    #[cfg(windows)]
    #[test]
    fn a_save_called_by_a_short_name_is_not_replaced() {
        let long = "Saves/GBA/Pokemon Emeraude.sav";
        let short = "Saves/GBA/POKEMO~1.SAV";
        let bag = bag(&[(short, b"new")]);
        let card = Card::new(&[(long, b"old")]);
        assert!(card.root().join(short).exists(), "no short name to try");
        let seen = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO);
        assert!(seen.is_err(), "{seen:?}");
        assert_eq!(card.unpack(&bag).unwrap_err().files, 0);
        assert_eq!(card.has(long), "old");
        // Nor one that came since the plan.
        let card = Card::new(&[]);
        assert!(late(&card, &bag, || card.put(long, b"old")).is_err());
        assert_eq!(card.has(long), "old");
        assert!(!card.root().join("Backups").exists());
    }

    #[test]
    fn a_save_ending_in_capitals_is_the_one_the_game_reads() {
        let bag = bag(&[("Saves/GBA/Alpha.SAV", b"new")]);
        let card = Card::new(&[(SAV, b"old"), (RESUME, b"state")]);
        assert_eq!(card.preview(&bag).saves_replaced.len(), 1);
        card.unpack(&bag).unwrap();
        assert_eq!(
            (card.has(SAV), card.copy(SAV)),
            ("new".into(), Some("old".into()))
        );
        assert!(!card.root().join(RESUME).exists());
        let srm = "Saves/GBA/Alpha.srm";
        let card = Card::new(&[(srm, b"old")]);
        card.unpack(&bag).unwrap();
        assert_eq!(
            (card.has(SAV), card.copy(srm)),
            ("new".into(), Some("old".into()))
        );
    }

    /// The capitals on the card this time, which has one name for both.
    #[cfg(windows)]
    #[test]
    fn a_save_the_card_has_in_capitals_goes_with_its_resume_state() {
        let card = Card::new(&[("Saves/gba/Alpha.SAV", b"old"), (RESUME, b"state")]);
        card.unpack(&bag(&[(SAV, b"new")])).unwrap();
        assert_eq!(card.has(SAV), "new");
        assert!(!card.root().join(RESUME).exists());
        assert_eq!(card.copy(SAV).as_deref(), Some("old"));
    }

    #[test]
    fn an_empty_save_does_not_take_the_place_of_one_that_came_since_the_plan() {
        let card = Card::new(&[]);
        let done = late(&card, &bag(&[(SAV, b"")]), || card.put(SAV, b"late"));
        assert_eq!((card.has(SAV), done.unwrap().files), ("late".into(), 0));
    }

    #[test]
    fn a_game_of_several_files_that_fails_is_as_it_was() {
        let of = |name: &str| format!("Saves/PSP/SAVEDATA/ULUS1/{name}");
        let (a, b, c) = (of("A.BIN"), of("B.BIN"), of("sub/C.BIN"));
        // No folder can be made for the last one: a file has its name.
        let card = Card::new(&[(&a, b"old"), (&of("sub"), b"")]);
        let bag = bag(&[(SAV, b"x"), (&a, b"new"), (&b, b"new"), (&c, b"new")]);
        let stopped = card.unpack(&bag).unwrap_err();
        assert!(!stopped.mixed);
        assert_eq!(
            (stopped.files, stopped.at.unwrap().name.as_str()),
            (1, "ULUS1")
        );
        assert_eq!(card.has(&a), "old");
        assert!(!card.root().join(&b).exists());
        fs::remove_file(card.root().join(of("sub"))).unwrap();
        assert_eq!(card.unpack(&bag).unwrap().files, 3);
        assert_eq!((card.has(&a), card.has(&c)), ("new".into(), "new".into()));
    }

    #[test]
    fn a_write_that_fails_gives_the_resume_state_back() {
        let resume = "States/SNES/snes9x/Beta/resume.state";
        let card = Card::new(&[("Saves/SNES", b"")]);
        let mut core = slot_store::Core::ALL.into_iter();
        let core = core.find(|c| c.runs(Platform::Snes)).unwrap();
        let resume = resume.replace("snes9x", core.as_str());
        card.put(&resume, b"state");
        assert!(card
            .unpack(&bag(&[("Saves/SNES/Beta.sav", b"beta")]))
            .is_err());
        assert_eq!(card.has(&resume), "state");
    }

    #[test]
    fn a_save_that_sets_a_resume_state_aside_replaces_something() {
        let card = Card::new(&[(RESUME, b"state")]);
        let bag = bag(&[(SAV, b"new")]);
        let seen = card.preview(&bag);
        assert_eq!((seen.saves_new, seen.saves_replaced.len()), (0, 1));
        card.unpack(&bag).unwrap();
        assert!(!card.root().join(RESUME).exists());
        let seen = card.preview(&bag);
        assert_eq!((seen.saves_same, seen.saves_replaced.len()), (1, 0));
    }

    #[test]
    fn what_the_page_cannot_give_back_is_told() {
        let psp = "Saves/PSP/SAVEDATA/ULUS1/A.BIN";
        let port = "Saves/PORTS/doom/a.cfg";
        let card = Card::new(&[(ROM, b"rom"), (SAV, b"old"), (psp, b"old"), (port, b"old")]);
        let seen = card.preview(&bag(&[(SAV, b"new"), (psp, b"new"), (port, b"new")]));
        let told = seen.json()["saves_replaced"].clone();
        let of = |i: usize| (told[i]["name"].clone(), told[i]["restorable"].clone());
        assert_eq!(of(0), (json!("Alpha"), json!(true)));
        assert_eq!(of(1), (json!("ULUS1"), json!(false)));
        assert_eq!(of(2), (json!("doom"), json!(false)));
    }

    #[test]
    fn the_games_a_full_list_leaves_out_are_told() {
        let list =
            |tag: &str, n: usize| -> String { (0..n).map(|i| format!("gba/{tag}{i}\n")).collect() };
        let card = Card::new(&[("Config/favorites.txt", list("mine", 4000).as_bytes())]);
        let bag = bag(&[("Config/favorites.txt", list("theirs", 3000).as_bytes())]);
        let seen = card.preview(&bag).json();
        assert_eq!(seen["lists_added"]["favorites"], 1000);
        assert_eq!(seen["lists_left"]["favorites"], 2000);
    }

    #[test]
    fn the_copies_of_a_setting_do_not_pile_up() {
        let (mine, _) = mine_and_theirs();
        let card = Card::new(&[("Config/controls.txt", b"a=b\n")]);
        for n in 0..15u8 {
            let mut state = mine.clone();
            state.volume = n;
            let text = format!("a={n}\n");
            let bag = bag(&[
                ("Config/controls.txt", text.as_bytes()),
                (STATE, &state_text(&state)),
            ]);
            card.unpack(&bag).unwrap();
        }
        let day = fs::read_dir(card.root().join(WEB)).unwrap().next().unwrap();
        let config = fs::read_dir(day.unwrap().path().join("Config")).unwrap();
        let names: Vec<_> = config
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        for of in ["controls.txt", "slot.state"] {
            let n = names.iter().filter(|n| n.starts_with(of)).count();
            assert!((10..=11).contains(&n), "{of}: {n}");
        }
    }

    /// A card whose folders were made on a computer, in small letters.
    #[cfg(windows)]
    #[test]
    fn a_card_with_its_saves_folder_in_small_letters_is_like_any_other() {
        let card = Card::new(&[("saves/GBA/Alpha.sav", b"old"), (RESUME, b"state")]);
        let new = bag(&[(SAV, b"new")]);
        let seen = card.preview(&new);
        assert_eq!((seen.saves_new, seen.saves_replaced.len()), (0, 1));
        card.unpack(&new).unwrap();
        assert_eq!(
            (card.has(SAV), card.copy(SAV)),
            ("new".into(), Some("old".into()))
        );
        assert!(!card.root().join(RESUME).exists());
        let names = fs::read_dir(card.root()).unwrap();
        let mut names = names.map(|e| e.unwrap().file_name());
        assert!(names.any(|n| n == "saves"), "the card keeps its own name");
        // A game of several files is still one.
        let of = |name: &str| format!("Saves/PSP/SAVEDATA/ULUS1/{name}");
        let (a, c) = (of("A.BIN"), of("sub/C.BIN"));
        let small = |path: &str| path.replacen('S', "s", 1);
        let card = Card::new(&[(&small(&a), b"old"), (&small(&of("sub")), b"")]);
        let stopped = card.unpack(&bag(&[(&a, b"new"), (&c, b"new")]));
        let stopped = stopped.unwrap_err();
        assert_eq!((stopped.files, stopped.mixed), (0, false));
        assert_eq!(stopped.at.unwrap().name, "ULUS1");
        assert_eq!(card.has(&a), "old");
    }

    #[test]
    fn the_games_of_a_savedata_folder_in_small_letters_are_told_apart() {
        let of = |game: &str| format!("Saves/PSP/savedata/{game}/A.BIN");
        let card = Card::new(&[]);
        let bag = bag(&[(&of("ULUS1"), b"new"), (&of("ULUS2"), b"new")]);
        assert_eq!(card.preview(&bag).saves_new, 2);
        assert_eq!(card.unpack(&bag).unwrap().files, 2);
    }

    /// What a short name leads to is another game's: its `.srm`, or its states.
    #[cfg(windows)]
    #[test]
    fn what_goes_with_a_save_called_by_a_short_name_is_left_alone() {
        let srm = "Saves/GBA/Pokemon Emeraude.srm";
        let resume = "States/GBA/mgba/Pokemon Emeraude/resume.state";
        let bag = bag(&[("Saves/GBA/POKEMO~1.sav", b"new")]);
        for (path, short) in [
            (srm, "Saves/GBA/POKEMO~1.srm"),
            (resume, "States/GBA/mgba/POKEMO~1/resume.state"),
        ] {
            let card = Card::new(&[(path, b"old")]);
            assert!(card.root().join(short).exists(), "no short name to try");
            let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO);
            assert_eq!(why.unwrap_err().code, "unread", "{path}");
            assert_eq!(card.unpack(&bag).unwrap_err().files, 0);
            // Nor what came since the plan.
            if path == resume {
                let card = Card::new(&[]);
                assert!(late(&card, &bag, || card.put(path, b"old")).is_err());
                assert_eq!(card.has(path), "old");
            }
            assert_eq!(card.has(path), "old");
        }
    }

    #[test]
    fn only_a_copy_the_page_of_a_game_shows_is_told_restorable() {
        let new = bag(&[(SAV, b"new")]);
        let told = |files: &[(&str, &[u8])]| {
            let seen = Card::new(files).preview(&new).json();
            seen["saves_replaced"][0]["restorable"].clone()
        };
        let rom: (&str, &[u8]) = (ROM, b"rom");
        assert_eq!(told(&[rom, (SAV, b"old")]), true);
        assert_eq!(told(&[rom, ("Saves/GBA/Alpha.srm", b"old")]), true);
        assert_eq!(told(&[(SAV, b"old")]), false, "the game is gone");
        assert_eq!(told(&[rom, (RESUME, b"state")]), false, "nothing copied");
    }

    #[test]
    fn a_list_of_the_card_too_long_to_be_joined_is_told() {
        let lines = "gba/Alpha\n".repeat(MAX_LINES + 1);
        let wide = vec![b'x'; (1 << 20) + 1];
        let bag = bag(&[(SAV, b"new"), ("Config/favorites.txt", b"gba/Beta\n")]);
        let saves = self::bag(&[(SAV, b"new")]);
        for list in [lines.as_bytes(), &wide] {
            let card = Card::new(&[("Config/favorites.txt", list)]);
            let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap_err();
            assert_eq!((why.status, why.code), (413, "list_too_long"));
            assert_eq!(why.path.as_deref(), Some("Config/favorites.txt"));
            // A bag without that list has nothing to do with it.
            assert_eq!(card.unpack(&saves).unwrap().files, 1);
            // Nor one that grew since the plan.
            let card = Card::new(&[]);
            let grown = late(&card, &bag, || card.put("Config/favorites.txt", list));
            assert_eq!(grown.unwrap_err().why.code, "list_too_long");
        }
    }

    #[test]
    fn a_file_of_the_card_that_does_not_read_is_told_as_one() {
        for path in [SAV, "Config/controls.txt", "Config/favorites.txt"] {
            // A folder has its name.
            let card = Card::new(&[(&format!("{path}/x"), b"")]);
            let bag = bag(&[(path, b"gba/Alpha\n")]);
            let why = preview(card.root(), &bag, &check(&bag, &GO).unwrap(), &GO).unwrap_err();
            assert_eq!((why.code, why.path.as_deref()), ("unread", Some(path)));
        }
    }

    #[test]
    fn a_game_that_cannot_be_taken_back_is_told_mixed() {
        let of = |name: &str| format!("Saves/PORTS/doom/{name}");
        let card = Card::new(&[]);
        let bag = bag(&[(&of("sub"), b"a file"), (&of("sub/C.BIN"), b"c")]);
        let checked = check(&bag, &GO).unwrap();
        let mut steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        // The folder of the first is then in the place of the second, and stays.
        steps.steps.reverse();
        let stopped = carry_out(card.root(), &bag, steps, || false).unwrap_err();
        assert_eq!((stopped.files, stopped.mixed), (0, true));
        assert_eq!(stopped.json()["mixed"], true);
        assert_eq!(card.has(&of("sub/C.BIN")), "");
    }

    #[test]
    fn a_save_that_was_empty_is_empty_again() {
        let of = |name: &str| format!("Saves/PORTS/doom/{name}");
        let (a, c) = (of("a"), of("sub/c"));
        let card = Card::new(&[(&a, b""), (&of("sub"), b"")]);
        let stopped = card.unpack(&bag(&[(&a, b"new"), (&c, b"new")]));
        assert!(!stopped.unwrap_err().mixed);
        assert_eq!(fs::read(card.root().join(&a)).unwrap(), b"");
    }

    #[test]
    fn a_resume_state_that_stays_aside_is_told() {
        let card = Card::new(&[(RESUME, b"state")]);
        let ring = StateRing::new(card.root(), Platform::Gba, Core::Mgba, "Alpha");
        assert!(ring.set_resume_aside().unwrap());
        // It cannot have its name back: a folder took it.
        card.put(&format!("{RESUME}/x"), b"");
        let begun = Begun {
            retired: vec![ring],
            ..Begun::default()
        };
        let left = begun.undo(card.root());
        assert_eq!((left.mixed, left.resume_aside), (false, true));
        let stopped = Stopped {
            files: 0,
            at: None,
            mixed: left.mixed,
            resume_aside: left.resume_aside,
            why: Box::new(Fault::closing()),
        };
        assert_eq!(stopped.json()["resume_aside"], true);
    }

    /// The card drops the last dot of a folder, and lists it without.
    #[cfg(windows)]
    #[test]
    fn a_game_whose_name_ends_in_a_dot_goes_with_its_resume_state() {
        let sav = "Saves/NES/Super Mario Bros..sav";
        let core = Core::ALL.into_iter().find(|c| c.runs(Platform::Nes));
        let core = core.unwrap().as_str();
        let resume = format!("States/NES/{core}/Super Mario Bros./resume.state");
        let card = Card::new(&[(sav, b"old"), (&resume, b"state")]);
        card.unpack(&bag(&[(sav, b"new")])).unwrap();
        assert_eq!(card.has(sav), "new");
        assert!(!card.root().join(&resume).exists());
    }

    #[test]
    fn a_game_stopped_at_is_restorable_only_once_copied() {
        let bag = bag(&[(SAV, b"new")]);
        let restorable = |stopped: Stopped| stopped.json()["at"]["restorable"].clone();
        let card = Card::new(&[(ROM, b"rom"), (SAV, b"old"), ("Backups", b"")]);
        assert_eq!(restorable(card.unpack(&bag).unwrap_err()), false);
        let card = Card::new(&[(ROM, b"rom"), (SAV, b"old")]);
        let checked = check(&bag, &GO).unwrap();
        let steps = plan(card.root(), &bag, &checked, &GO).unwrap();
        let closed = carry_out(card.root(), &bag, steps, || true).unwrap_err();
        assert_eq!(restorable(closed), false);
        // Copied, then stopped: neither state can go aside, folders have both names.
        card.put(&format!("{RESUME}/x"), b"");
        card.put("States/GBA/mgba/Alpha/resume-before.state/x", b"");
        assert_eq!(restorable(card.unpack(&bag).unwrap_err()), true);
    }

    /// One that does not answer as a file is not one that is absent.
    #[test]
    fn a_resume_state_that_cannot_go_aside_stops_the_game() {
        let card = Card::new(&[(SAV, b"old")]);
        card.put(&format!("{RESUME}/x"), b"");
        card.put("States/GBA/mgba/Alpha/resume-before.state/x", b"");
        assert_eq!(card.unpack(&bag(&[(SAV, b"new")])).unwrap_err().files, 0);
        assert_eq!(card.has(SAV), "old");
    }
}
