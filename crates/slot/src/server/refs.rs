use std::path::Path;

use slot_store::cart_form::{line_key, CART_FORM_FILE};
use slot_store::cart_shell::{key, CART_SHELL_FILE, LABELS_SHELL_FILE};
use slot_store::{
    atomic_write, follow_collections, follow_game, ini, read_slot_state, write_slot_state, Arrivals, GameStatuses,
    Platform, PlayLog, CONFIG_DIR, GUIDE_SPOTS_FILE,
};

use super::game_settings::{self, Game};

pub struct GuideMove<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

pub fn carry(
    root: &Path,
    platform: Platform,
    stem: &str,
    new_stem: &str,
    guide: Option<GuideMove>,
) {
    lists(root, platform, stem, Some(new_stem));
    played(root, platform, stem, Some(new_stem));
    added(root, platform, stem, Some(new_stem));
    status(root, platform, stem, Some(new_stem));
    follow_collections(root, platform, stem, Some(new_stem));
    shells(root, stem, Some(new_stem));
    form(root, platform, stem, Some(new_stem));
    let game = |stem| Game { platform, stem };
    game_settings::carry(root, game(stem), game(new_stem));
    if let Some(g) = guide {
        guide_spot(root, platform, g.from, Some(g.to));
    }
}

pub fn drop_all(root: &Path, platform: Platform, stem: &str, guide: Option<&str>) {
    lists(root, platform, stem, None);
    played(root, platform, stem, None);
    added(root, platform, stem, None);
    status(root, platform, stem, None);
    follow_collections(root, platform, stem, None);
    shells(root, stem, None);
    form(root, platform, stem, None);
    game_settings::drop_all(root, Game { platform, stem });
    if let Some(g) = guide {
        guide_spot(root, platform, g, None);
    }
}

pub fn guide_spot(root: &Path, platform: Platform, from: &str, to: Option<&str>) {
    let tag = platform.dir_name();
    let old = format!("{tag}/{from}");
    let new = to.map(|t| format!("{tag}/{t}"));
    let file = format!("{CONFIG_DIR}/{GUIDE_SPOTS_FILE}");
    rekey(
        root,
        &file,
        &|k| k.eq_ignore_ascii_case(&old),
        new.as_deref(),
        &|_| 0,
    );
}

fn shells(root: &Path, stem: &str, to: Option<&str>) {
    let want = key(stem);
    let new = to.map(key);
    for file in [CART_SHELL_FILE, LABELS_SHELL_FILE] {
        rekey(root, file, &|k| key(k) == want, new.as_deref(), &|k| worn_by(root, &key(k)));
    }
}

fn form(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    let old = line_key(platform, stem);
    let new = to.map(|to| line_key(platform, to));
    rekey(root, CART_FORM_FILE, &|k| key(k) == old, new.as_deref(), &|_| 0);
}

/// How many games of the card wear the shell kept under `name`, which knows no console.
fn worn_by(root: &Path, name: &str) -> usize {
    let dirs = Platform::ALL.into_iter().map(|p| (p, root.join("Games").join(p.dir_name())));
    dirs.filter_map(|(p, dir)| Some((p, std::fs::read_dir(dir).ok()?)))
        .flat_map(|(p, entries)| entries.filter_map(move |e| Some((p, e.ok()?.path()))))
        .filter(|(_, rom)| rom.file_stem().and_then(|s| s.to_str()).is_some_and(|s| key(s) == name))
        .filter(|(p, rom)| p.accepts(rom))
        .count()
}

/// `users` says how many games go by a name, the one renamed under its new name: a line another
/// game reads too stays as it is.
fn rekey(
    root: &Path,
    file: &str,
    matches: &dyn Fn(&str) -> bool,
    to: Option<&str>,
    users: &dyn Fn(&str) -> usize,
) {
    let path = root.join(file);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let found: Vec<(String, String)> = ini::parse(&text)
        .into_iter()
        .filter(|(k, _)| matches(k))
        .collect();
    let Some((old, value)) = found.first() else {
        return;
    };
    let stays = !to.is_some_and(matches) && users(old) > 0;
    // In one pass, however many ways the name is written: other writers may be waiting.
    let mut out: String = text
        .lines()
        .filter(|line| stays || !ini::parse(line).keys().any(|k| matches(k)))
        .flat_map(|line| [line, "\n"])
        .collect();
    let taken = |new: &&str| ini::parse(&out).contains_key(*new) && users(new) > 1;
    if let Some(new) = to.filter(|new| !taken(new)) {
        let Ok(next) = ini::set(&out, new, Some(value)) else {
            return;
        };
        out = next;
    }
    let _ = atomic_write(&path, out.as_bytes());
}

fn played(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    if let Err(e) = PlayLog::follow(root, platform, stem, to) {
        eprintln!("slot: server: played.txt: {e}");
    }
}

fn added(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    if let Err(e) = Arrivals::follow(root, platform, stem, to) {
        eprintln!("slot: server: added.txt: {e}");
    }
}

fn status(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    if let Err(e) = GameStatuses::follow(root, platform, stem, to) {
        eprintln!("slot: server: status.txt: {e}");
    }
}

fn lists(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    let stays = super::followed::tell(root, platform, stem, to);
    let mut state = read_slot_state(root);
    let before = (
        state.recents.clone(),
        state.favorites.clone(),
        state.finished.clone(),
        state.cart.clone(),
        state.shelf_cart.clone(),
    );
    for list in [&mut state.recents, &mut state.favorites, &mut state.finished] {
        follow_game(list, platform, stem, to);
    }
    if state.cart_platform == Some(platform) && state.cart.as_deref() == Some(stem) {
        state.cart = to.map(str::to_string);
    }
    if state
        .shelf_cart
        .as_ref()
        .is_some_and(|r| r.platform == platform && r.stem == stem)
    {
        state.shelf_cart = to.map(|new| slot_store::Recent {
            platform,
            stem: new.to_string(),
        });
    }
    let after = (
        state.recents.clone(),
        state.favorites.clone(),
        state.finished.clone(),
        state.cart.clone(),
        state.shelf_cart.clone(),
    );
    if before != after && write_slot_state(root, &state).is_err() {
        // Each list is a file of its own: some may have been written.
        state = read_slot_state(root);
    }
    stays.set(state.lists_name(platform, stem));
}
