//! Unpacks a checked bag on the card. [`plan`] works out what it changes, for the page to show
//! and then for [`apply`] to do: saves, then lists, then settings, each file whole or not at all.
//! The old file is copied to `Backups/web` first, and unpacking the same bag again does the rest.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};
use slot_store::{
    atomic_write, known_slot_state, read_slot_state, write_slot_state, FsWatch, Platform, Recent,
    SlotState, RECENTS_MAX,
};

use super::check::{open, read, Checked, Item};
use super::contents::{LISTS, MAX_LINES, STATE};
use super::{go_on, Fault, DIR};
use crate::backup_purge::purge;
use crate::save_backup::{exclusive, keep_once, WEB};
use crate::server::overwrite::{not_copied, MAX};
use crate::server::paths::resolve;
use crate::sync::files::{merge_lines, retire_resumes, sha};

/// Left for the application, which has the settings in memory and would write them back.
const APPLIED: &str = "applied";
/// Where the bag's own `Config` is laid out to be read as a card's.
pub const READ: &str = "read";
/// What the card may spend on a file beside its bytes: its last cluster, and its copy's folders.
const SPARE: u64 = 128 * 1024;
/// Written in one go of a game, whose files belong together. More would keep the power waiting.
const TOGETHER: usize = 256;

/// A game as the page names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Game {
    pub name: String,
    pub platform: String,
}

impl Game {
    fn of(path: &str) -> Option<Game> {
        let (platform, name) = match path.split('/').collect::<Vec<_>>()[..] {
            ["Saves", tag, file] => (tag, file.rsplit_once('.').map_or(file, |(stem, _)| stem)),
            ["Saves", tag, "SAVEDATA", folder, ..] => (tag, folder),
            ["Saves", tag, folder, ..] => (tag, folder),
            _ => return None,
        };
        Some(Game {
            name: name.into(),
            platform: platform.into(),
        })
    }

    pub fn json(&self) -> Value {
        json!({ "name": self.name, "platform": self.platform })
    }
}

/// What a bag changes. A game whose save is several files counts once.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub saves_new: usize,
    pub saves_same: usize,
    pub saves_replaced: Vec<Game>,
    /// Lines added to each of [`LISTS`].
    pub lists_added: [usize; 3],
    pub settings_replaced: usize,
    pub ignored: usize,
}

impl Preview {
    pub fn json(&self) -> Value {
        let [favorites, finished, recents] = self.lists_added;
        json!({
            "saves_new": self.saves_new,
            "saves_same": self.saves_same,
            "saves_replaced": self.saves_replaced.iter().map(Game::json).collect::<Vec<_>>(),
            "lists_added": { "favorites": favorites, "finished": finished, "recents": recents },
            "settings_replaced": self.settings_replaced,
            "ignored": self.ignored,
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
    pub why: Fault,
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
    Setting {
        item: &'a Item,
    },
    /// What [`keep_card_keys`] leaves to the card is taken from it again when this is written.
    State(Box<SlotState>),
}

struct Plan<'a> {
    steps: Vec<Step<'a>>,
    changes: Preview,
    /// Bytes the card needs for the new files and the copies of the old.
    need: u64,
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

pub fn apply(root: &Path, zip: &Path, bag: &Checked, stop: &AtomicBool) -> Result<Done, Stopped> {
    let plan = plan(root, zip, bag, stop).map_err(|why| Stopped {
        files: 0,
        at: None,
        why,
    })?;
    carry_out(root, zip, plan, || stop.load(Ordering::SeqCst))
}

fn carry_out(
    root: &Path,
    zip: &Path,
    plan: Plan,
    mut closing: impl FnMut() -> bool,
) -> Result<Done, Stopped> {
    let stopped = |files, at, why: Fault| Stopped { files, at, why };
    let mut archive = open(zip).map_err(|e| stopped(0, None, e.into()))?;
    if !plan.steps.is_empty() {
        // Before the first file: a cut in between only has the card read once for nothing.
        mark_applied(root, false).map_err(|e| stopped(0, None, e.into()))?;
    }
    // The card reports what it did not write only to one that watched from before.
    let card = FsWatch::open(root).map_err(|e| stopped(0, None, e.into()))?;
    let mut files = 0;
    let mut last = None;
    let mut together = 0;
    for step in &plan.steps {
        let at = match step {
            Step::Save { path, .. } => Game::of(path),
            _ => None,
        };
        // A game of several files is all of one card or all of the other.
        if at.is_none() || at != last || together == TOGETHER {
            if closing() {
                return Err(stopped(files, at, Fault::closing()));
            }
            together = 0;
        }
        together += 1;
        let written = match step {
            Step::Save { item, path, old } => read(&mut archive, item)
                .and_then(|bytes| put_save(root, path, &bytes, old.as_deref())),
            Step::List { path, theirs } => put_list(root, path, theirs),
            Step::Setting { item } => read(&mut archive, item).and_then(|bytes| {
                let to = on_card(root, &item.path)?;
                keep_once(root, WEB, &item.path).map_err(not_copied)?;
                atomic_write(&to, &bytes)
            }),
            Step::State(state) => put_state(root, state),
        };
        if let Err(e) = written {
            return Err(stopped(files, at, e.into()));
        }
        files += 1;
        last = at;
    }
    if files > 0 {
        card.written().map_err(|e| stopped(files, None, e.into()))?;
    }
    Ok(Done {
        changes: plan.changes,
        files,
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
    };
    let (saves, config): (Vec<&Item>, Vec<&Item>) =
        bag.items.iter().partition(|i| i.path.starts_with("Saves/"));
    let mut games: BTreeMap<Game, Change> = BTreeMap::new();
    let saves: Vec<(&Item, String)> = saves.iter().map(|i| (*i, folder_of(&i.path))).collect();
    for (item, path) in &saves {
        go_on(stop)?;
        let path = goes_to(root, path, &saves);
        let to = on_card(root, &path)?;
        let (mut change, mut size) = compare(&to, item)?;
        let mut old = (change == Change::Replaced).then(|| path.clone());
        if let Some(srm) = hides(root, &path, change, item) {
            (change, size) = compare(&on_card(root, &srm)?, item)?;
            // Another `.srm` comes too: without its `.sav`, the game would read that one.
            if change == Change::Same && saves.iter().any(|(i, at)| *at == srm && i.size > 0) {
                change = Change::New;
            }
            old = Some(srm);
        }
        if let Some(game) = Game::of(&path) {
            let so_far = games.entry(game).or_insert(change);
            *so_far = change.max(*so_far);
        }
        if change != Change::Same {
            plan.need += item.size + size + SPARE;
            plan.steps.push(Step::Save { item, path, old });
        }
    }
    for (game, change) in games {
        match change {
            Change::Same => plan.changes.saves_same += 1,
            Change::New => plan.changes.saves_new += 1,
            Change::Replaced => plan.changes.saves_replaced.push(game),
        }
    }
    let theirs = lay_out(root, zip, &config)?;
    let theirs_known = known_slot_state(&theirs);
    let theirs = read_slot_state(&theirs);
    for (i, path) in LISTS.into_iter().enumerate() {
        go_on(stop)?;
        let theirs = [&theirs.favorites, &theirs.finished, &theirs.recents][i].clone();
        let (text, added) = joined(root, path, &theirs)?;
        if added > 0 {
            plan.changes.lists_added[i] = added;
            plan.need += text.len() as u64 + SPARE;
            plan.steps.push(Step::List { path, theirs });
        }
    }
    for item in config
        .into_iter()
        .filter(|i| !LISTS.contains(&i.path.as_str()))
    {
        go_on(stop)?;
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
        let (change, old) = compare(&on_card(root, &item.path)?, item)?;
        if change != Change::Same {
            plan.steps.push(Step::Setting { item });
            plan.need += item.size + old + SPARE;
            plan.changes.settings_replaced += 1;
        }
    }
    Ok(plan)
}

/// The settings that speak of one card or one console, not of the player: a bag leaves them.
pub(crate) fn keep_card_keys(state: &mut SlotState, card: &SlotState) {
    state.cart = card.cart.clone();
    state.cart_platform = card.cart_platform;
    // The game last looked at, and its shelf.
    state.shelf_cart = card.shelf_cart.clone();
    state.shelf = card.shelf.clone();
    // Pictures already given to this card.
    state.wallpapers_given = card.wallpapers_given;
    state.pixel_wallpapers_given = card.pixel_wallpapers_given;
    state.collection_wallpapers_given = card.collection_wallpapers_given;
    // The first start of this console.
    state.clock_set = card.clock_set;
    state.language_picked = card.language_picked;
    state.wifi_off = card.wifi_off;
    state.nickname = card.nickname.clone();
}

fn keep_lists(state: &mut SlotState, card: &SlotState) {
    state.recents = card.recents.clone();
    state.favorites = card.favorites.clone();
    state.finished = card.finished.clone();
    state.unread = card.unread;
}

/// The path with its console's folder as this Floppy spells it: a card takes `gba` for `GBA`,
/// what looks after the states does not.
fn folder_of(path: &str) -> String {
    let parts: Vec<&str> = path.splitn(3, '/').collect();
    let known = Platform::ALL.into_iter().map(Platform::dir_name);
    match parts[..] {
        ["Saves", tag, rest] => {
            let tag = known
                .into_iter()
                .find(|k| k.eq_ignore_ascii_case(tag))
                .unwrap_or(tag);
            format!("Saves/{tag}/{rest}")
        }
        _ => path.to_owned(),
    }
}

/// The `.srm` the game read until now, when a `.sav` that comes takes over from it.
fn hides(root: &Path, path: &str, change: Change, item: &Item) -> Option<String> {
    let stem = path.strip_suffix(".sav")?;
    if change != Change::New || item.size == 0 || path.split('/').count() != 3 {
        return None;
    }
    let srm = format!("{stem}.srm");
    let read_here = fs::metadata(root.join(&srm)).is_ok_and(|m| m.is_file() && m.len() > 0);
    read_here.then_some(srm)
}

/// Where the item goes. A `.sav` and a `.srm` are one save to the game, which looks at the second
/// only without the first: a bag with the second alone would change nothing it reads.
fn goes_to(root: &Path, path: &str, saves: &[(&Item, String)]) -> String {
    let sav = match path.strip_suffix(".srm") {
        Some(stem) if path.split('/').count() == 3 => format!("{stem}.sav"),
        _ => return path.to_owned(),
    };
    let read_here = fs::metadata(root.join(&sav)).is_ok_and(|m| m.len() > 0);
    match read_here && !saves.iter().any(|(i, at)| *at == sav && i.size > 0) {
        true => sav,
        false => path.to_owned(),
    }
}

/// What the item does to the file at `to`, and the bytes to copy first.
fn compare(to: &Path, item: &Item) -> io::Result<(Change, u64)> {
    let old = match fs::metadata(to) {
        Ok(m) if m.is_file() => m.len(),
        Ok(_) => return Err(io::Error::other("a folder is in the place of a file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Change::New, 0)),
        Err(e) => return Err(e),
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

/// The bag's lists and `slot.state` as a card has them, to be read by what reads a card's.
fn lay_out(root: &Path, zip: &Path, config: &[&Item]) -> io::Result<PathBuf> {
    let at = root.join(DIR).join(READ);
    match fs::remove_dir_all(&at) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => fs::create_dir_all(at.join("Config"))?,
    }
    let mut archive = open(zip)?;
    for item in config {
        if item.path == STATE || LISTS.contains(&item.path.as_str()) {
            fs::write(at.join(&item.path), read(&mut archive, item)?)?;
        }
    }
    Ok(at)
}

/// The card's list and the bag's games it does not have, up to `most`, and how many those are.
fn join(mine: &str, theirs: &[Recent], most: usize) -> (String, usize) {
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
    let added = text.lines().count() - had;
    (text, added)
}

/// The list as it is on the card now, joined with the bag's games.
fn joined(root: &Path, path: &str, theirs: &[Recent]) -> io::Result<(String, usize)> {
    let mine = match fs::read_to_string(on_card(root, path)?) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let most = if path == LISTS[2] {
        RECENTS_MAX
    } else {
        MAX_LINES
    };
    Ok(join(&mine, theirs, most))
}

/// Joined anew: a sync may have added to the list since the plan.
fn put_list(root: &Path, path: &str, theirs: &[Recent]) -> io::Result<()> {
    let _one = exclusive();
    let (text, _) = joined(root, path, theirs)?;
    atomic_write(&on_card(root, path)?, text.as_bytes())
}

fn put_state(root: &Path, theirs: &SlotState) -> io::Result<()> {
    let _one = exclusive();
    on_card(root, STATE)?;
    keep_once(root, WEB, STATE).map_err(not_copied)?;
    let card = read_slot_state(root);
    let mut state = theirs.clone();
    keep_card_keys(&mut state, &card);
    // They are written together: the lists as this bag just left them.
    keep_lists(&mut state, &card);
    mark_applied(root, true)?;
    write_slot_state(root, &state)
}

fn put_save(root: &Path, path: &str, bytes: &[u8], old: Option<&str>) -> io::Result<()> {
    let _one = exclusive();
    let to = on_card(root, path)?;
    // Looked at again: another page, or a sync, may have put a save there since the plan.
    let mut kept = Vec::new();
    for old in std::iter::once(path).chain(old.filter(|old| *old != path)) {
        match fs::metadata(on_card(root, old)?) {
            Ok(m) if m.len() == 0 => continue,
            Ok(m) if m.len() > MAX => {
                return Err(not_copied(io::ErrorKind::FileTooLarge.into()));
            }
            Ok(_) => keep_once(root, WEB, old).map_err(not_copied)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(not_copied(e)),
        }
        kept.push(old);
    }
    let mut retired = Vec::new();
    // Some cores keep the save in their states: resuming one would bring the old save back.
    let written = retire_resumes(root, path, &mut retired).and_then(|()| {
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        atomic_write(&to, bytes)
    });
    if written.is_err() {
        for ring in retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: bag: {path}: its resume state stays aside: {e}");
            }
        }
    } else {
        for old in kept {
            purge(root, WEB, old);
        }
    }
    written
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
    const RESUME: &str = "States/GBA/mgba/Alpha/resume.state";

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
        let card = Card::new(&[(SAV, b"old"), (RESUME, b"state")]);
        let bag = bag(&[(SAV, b"new")]);
        let game = Game {
            name: "Alpha".into(),
            platform: "GBA".into(),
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
    fn a_list_that_does_not_read_is_not_written_over() {
        let card = Card::new(&[("Config/favorites.txt", b"gba/Pok\xe9mon\n")]);
        let bag = bag(&[("Config/favorites.txt", b"gba/Alpha\n")]);
        assert_eq!(card.unpack(&bag).unwrap_err().files, 0);
        assert_eq!(
            fs::read(card.root().join("Config/favorites.txt")).unwrap(),
            b"gba/Pok\xe9mon\n"
        );
    }

    #[test]
    fn settings_give_way_once_copied() {
        let plain = CONFIG_FILES
            .into_iter()
            .filter(|n| *n != STATE && !LISTS.contains(n));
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
        let mine = SlotState {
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
        assert_eq!(stopped.unwrap_err().files, 256);
    }
}
