use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{json, Value};
use slot_store::{
    listing, scan_platform, Cart, Core, Platform, StateRing, ABOUT_DIR, BOXES_DIR,
    BOX_ENDINGS, CARD_PHOTO_SUFFIX, CHEATS_DIR, NOTES_DIR, PREVIEWS_DIR, PREVIEW_ENDINGS,
    SCREENSHOTS_DIR,
};

use super::files::same_inode;
use super::follow::not_kept;
use super::game_settings::{self, Game};
use super::paths::{card_name, resolve, Refused};
use super::pictures::{keep_label, pictures};
use super::refs::{self, GuideMove};
use super::space::Measure;
use super::systems;
use super::transfer;
use super::{Body, Reply, Request};
use crate::art::make::logo_label;
use crate::art::source::{self, Source};
use crate::art::whole::whole_label;
use crate::save_backup::exclusive;

pub(super) const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const SAVE_EXTENSIONS: [&str; 2] = ["sav", "srm"];
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_ART: usize = 8 * 1024 * 1024;
const MAX_GUIDE: usize = 4 * 1024 * 1024;

pub(super) fn refused(r: Refused) -> Reply {
    Reply::error(r.status, &r.message)
}

pub(super) fn ok() -> Reply {
    Reply::json(json!({ "ok": true }))
}

fn parse_id(text: &str) -> Option<usize> {
    let plain = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if plain && (text == "0" || !text.starts_with('0')) {
        text.parse().ok()
    } else {
        None
    }
}

pub fn tags(req: Request) -> Reply {
    if req.method != "GET" && req.method != "HEAD" {
        return Reply::error(405, "method not allowed");
    }
    let tags: Vec<&str> = systems::managed().map(|p| p.dir_name()).collect();
    Reply::json(json!({ "tags": tags, "groups": {} }))
}

pub(super) fn at(root: &Path, segments: &[&str]) -> Result<PathBuf, Refused> {
    let owned: Vec<String> = segments.iter().map(|s| s.to_string()).collect();
    resolve(root, &owned)
}

fn card_path(folder: &str, tag: &str, name: &str) -> Vec<String> {
    vec![folder.to_string(), tag.to_string(), name.to_string()]
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

struct Index {
    saves: HashMap<String, Vec<String>>,
    guides: HashMap<String, String>,
    /// The files of the descriptions, in lower case.
    abouts: HashMap<String, String>,
    states: Vec<(Core, HashSet<String>)>,
}

impl Index {
    fn new(root: &Path, platform: Platform) -> Index {
        let tag = platform.dir_name();
        let mut saves: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(entries) = at(root, &["Saves", tag])
            .ok()
            .and_then(|d| fs::read_dir(d).ok())
        {
            for entry in entries.filter_map(|e| e.ok()) {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                if name.starts_with('.') || name.ends_with(".part") || !entry.path().is_file() {
                    continue;
                }
                saves
                    .entry(stem_of(&name).to_lowercase())
                    .or_default()
                    .push(name);
            }
        }
        for names in saves.values_mut() {
            names.sort_by_key(|n| n.to_lowercase());
        }
        let guides = at(root, &["Guides", tag])
            .map(|d| listing(&d))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(lower, name)| lower.strip_suffix(".txt").map(|s| (s.to_string(), name)))
            .collect();
        let abouts = at(root, &[ABOUT_DIR, tag])
            .map(|d| listing(&d))
            .unwrap_or_default();
        let states = Core::ALL
            .iter()
            .filter(|c| c.runs(platform))
            .map(|c| {
                let dirs = at(root, &["States", tag, c.as_str()])
                    .ok()
                    .and_then(|d| fs::read_dir(d).ok())
                    .map(|rd| {
                        rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
                            .collect::<HashSet<_>>()
                    })
                    .unwrap_or_default();
                (*c, dirs)
            })
            .collect();
        Index {
            saves,
            guides,
            abouts,
            states,
        }
    }

    fn saves(&self, stem: &str) -> &[String] {
        self.saves
            .get(&stem.to_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn guide(&self, stem: &str) -> Option<&str> {
        self.guides.get(&stem.to_lowercase()).map(String::as_str)
    }

    fn has_about(&self, stem: &str) -> bool {
        self.abouts
            .contains_key(&format!("{stem}.txt").to_lowercase())
    }

    fn state_count(&self, root: &Path, cart: &Cart) -> usize {
        self.states
            .iter()
            .filter(|(_, dirs)| dirs.contains(&cart.stem))
            .map(|(c, _)| {
                StateRing::new(root, cart.platform, *c, &cart.stem)
                    .list()
                    .map(|l| l.len())
                    .unwrap_or(0)
            })
            .sum()
    }
}

fn resume_cores(root: &Path, cart: &Cart) -> Vec<&'static str> {
    Core::ALL
        .iter()
        .filter(|c| c.runs(cart.platform))
        .filter(|c| StateRing::new(root, cart.platform, **c, &cart.stem).has_resume())
        .map(|c| c.text())
        .collect()
}

pub(super) fn carts(root: &Path, platform: Platform) -> Vec<Cart> {
    scan_platform(root, platform).unwrap_or_default()
}

fn row(root: &Path, index: &Index, cart: &Cart, id: usize) -> Value {
    let tag = cart.platform.dir_name();
    let rom = file_name(&cart.rom);
    let mut row = json!({
        "id": id,
        "rom": rom,
        "displayName": cart.name(),
        "sortKey": cart.name().to_lowercase(),
        "path": format!("{tag}/{rom}"),
        "folder": "",
        "hasArt": cart.label.is_some(),
        "hasAbout": index.has_about(&cart.stem),
        "savesCount": index.saves(&cart.stem).len(),
        "statesCount": index.state_count(root, cart),
        "guidesCount": usize::from(index.guide(&cart.stem).is_some()),
        "cheatsCount": usize::from(
            slot_store::find_cheats(root, cart.platform, &cart.stem).is_some(),
        ),
        "multiDisc": false,
    });
    // The picture of the others is not served.
    if systems::is_managed(cart.platform) {
        let key = super::carts::key(root, cart);
        row["cartUrl"] = json!(format!("/api/games/{tag}/{id}/cart?v={key}"));
    }
    row
}

fn detail(root: &Path, index: &Index, cart: &Cart, id: usize) -> Value {
    let mut value = row(root, index, cart, id);
    let meta = fs::metadata(&cart.rom);
    value["platform"] = json!(cart.platform.dir_name());
    value["platformDisplayName"] = json!(cart.platform.name());
    value["size"] = json!(meta.as_ref().map(|m| m.len()).unwrap_or(0));
    value["modified"] = json!(modified_ms(&cart.rom));
    value
}

pub fn games(root: &Path, mut req: Request, measure: Measure) -> Reply {
    let Some(platform) = systems::asked(&req) else {
        return Reply::error(404, "platform not found");
    };
    // Before the name of the game is checked: `v` already says which picture, whatever the place.
    if req.path.len() == 5 && req.path[4] == "cart" {
        if let Some(reply) = super::carts::cached(root, platform, &req) {
            return reply;
        }
    }
    let list = carts(root, platform);
    let index = || Index::new(root, platform);
    if req.path.len() == 3 {
        if req.method != "GET" && req.method != "HEAD" {
            return Reply::error(405, "method not allowed");
        }
        let index = index();
        let rows: Vec<Value> = list
            .iter()
            .enumerate()
            .map(|(i, c)| row(root, &index, c, i))
            .collect();
        return Reply::json(json!({
            "platform": platform.dir_name(),
            "displayName": platform.name(),
            "folders": [],
            "games": rows,
        }));
    }
    let method = req.method.clone();
    let method = method.as_str();
    let read = method == "GET" || method == "HEAD";
    let id = parse_id(&req.path[3]);
    let found = id.and_then(|id| Some((id, list.get(id)?)));
    let (id, cart) = match asked_for(found, req.query.get("rom"), read) {
        Ok(found) => found,
        Err(reply) => {
            // All of it: the page reads this answer, and only this one.
            drain(&mut req);
            return reply;
        }
    };
    let sub = req.path.get(4).cloned();
    if req.path.len() > 5 && sub.as_deref() != Some("states") {
        return Reply::error(404, "not found");
    }
    match sub.as_deref() {
        None => match method {
            "GET" | "HEAD" => Reply::json(detail(root, &index(), cart, id)),
            "DELETE" => delete(root, &index(), cart, &req),
            _ => Reply::error(405, "method not allowed"),
        },
        Some("art") => art(root, cart, &mut req, measure),
        Some("cart") => super::carts::cart(root, cart, &req),
        Some("fetch-label") => {
            if method != "POST" {
                return Reply::error(405, "method not allowed");
            }
            match crate::art::jobs::fetch_label(root, cart) {
                Ok(true) => ok(),
                Ok(false) => Reply::error(404, "no label found"),
                Err(_) => Reply::error(502, "art server unavailable"),
            }
        }
        Some("rename") => {
            if method != "POST" {
                return Reply::error(405, "method not allowed");
            }
            match req.query.get("name") {
                Some(name) => match rename(root, cart, name) {
                    Ok(()) => ok(),
                    Err(r) => refused(r),
                },
                None => Reply::error(400, "name param required"),
            }
        }
        Some("saves") => saves(root, &index(), cart, &mut req, measure),
        Some("about") => super::about::about(root, cart, &mut req, measure),
        Some("pictures") => pictures(root, cart, &req, measure, &|cart, from| {
            crate::art::jobs::find_label(root, cart, from)
        }),
        Some("copies") => super::copies::copies(root, cart, &req, measure),
        Some("guides") => guides(root, &index(), cart, &mut req, measure),
        Some("states") => super::states::states(root, cart, &req),
        Some("roms") => {
            if !read {
                return Reply::error(405, "method not allowed");
            }
            let name = file_name(&cart.rom);
            let size = fs::metadata(&cart.rom).map(|m| m.len()).unwrap_or(0);
            Reply::json(json!({
                "files": [{ "name": name, "path": name, "size": size, "modified": modified_ms(&cart.rom) }]
            }))
        }
        Some("rom") => {
            if !read {
                return Reply::error(405, "method not allowed");
            }
            let name = file_name(&cart.rom);
            if req.query.get("file").is_some_and(|f| *f != name) {
                return Reply::error(404, "not found");
            }
            match at(root, &["Games", platform.dir_name(), &name]) {
                Ok(p) => Reply::file(p),
                Err(r) => refused(r),
            }
        }
        _ => Reply::error(404, "not found"),
    }
}

/// A game is asked for by its place in the list, which moves when a game is added, renamed or
/// deleted. The name of its file says which one the page shows: another game is never answered
/// for it, and nothing is changed without that name.
fn asked_for<'a>(
    found: Option<(usize, &'a Cart)>,
    rom: Option<&String>,
    read: bool,
) -> Result<(usize, &'a Cart), Reply> {
    match (found, rom) {
        (Some((id, cart)), Some(rom)) if *rom == file_name(&cart.rom) => Ok((id, cart)),
        (_, Some(_)) => Err(Reply::error(409, "the game at that id has changed")),
        (Some(found), None) if read => Ok(found),
        (Some(_), None) => Err(Reply::error(400, "rom param required")),
        (None, None) => Err(Reply::error(404, "game not found")),
    }
}

/// Refuses to put a file beside a game that has another name since it was found: for who holds
/// [`exclusive`], as a rename does.
pub(super) fn still_there(cart: &Cart) -> Result<(), Refused> {
    match cart.rom.is_file() {
        true => Ok(()),
        false => Err(Refused::new(409, "the game at that id has changed")),
    }
}

/// Refuses a label sent as new when the game has one, whatever its case.
fn no_label_yet(root: &Path, cart: &Cart) -> Result<(), Refused> {
    match label_name(root, cart)? {
        Some(_) => Err(Refused::new(409, "a file with that name exists")),
        None => Ok(()),
    }
}

/// The game's label as the card spells it now, whatever its case.
pub(super) fn label_name(root: &Path, cart: &Cart) -> Result<Option<String>, Refused> {
    let mut labels = listing(&at(root, &["Labels", cart.platform.dir_name()])?);
    Ok(labels.remove(&format!("{}.png", cart.stem).to_lowercase()))
}

/// A label was written at `dest`: the shelf draws it anew.
pub(super) fn placed(root: &Path, cart: &Cart, dest: PathBuf) {
    let mut labeled = cart.clone();
    labeled.label = Some(dest);
    labeled.read_header();
    let _ = fs::remove_file(crate::label_cache::cache_path(root, &labeled));
    let _ = crate::label_cache::label_art(root, &labeled);
}

fn take_body(req: &mut Request) -> Body {
    std::mem::replace(&mut req.body, Body::from_bytes(Vec::new()))
}

pub(super) fn drain(req: &mut Request) {
    transfer::drain_whole(&mut req.body);
}

fn art(root: &Path, cart: &Cart, req: &mut Request, measure: Measure) -> Reply {
    let tag = cart.platform.dir_name();
    match req.method.as_str() {
        "GET" | "HEAD" => {
            let Some(label) = &cart.label else {
                return Reply::error(404, "not found");
            };
            match at(root, &["Labels", tag, &file_name(label)]) {
                Ok(path) => Reply::file(path).with_header("Cache-Control", IMMUTABLE),
                Err(r) => refused(r),
            }
        }
        "POST" => {
            let name = cart
                .label
                .as_ref()
                .map(|l| file_name(l))
                .unwrap_or_else(|| format!("{}.png", cart.stem));
            if let Err(r) = card_name(&name) {
                drain(req);
                return refused(r);
            }
            let [new, logo, whole] =
                ["new", "logo", "whole"].map(|how| req.query.contains_key(how));
            if whole && (logo || !new) {
                drain(req);
                return Reply::error(400, "bad request");
            }
            if req.body.len() > MAX_ART as u64 {
                // All of it: the page reads this answer, and only this one.
                drain(req);
                return Reply::error(413, "image too large");
            }
            let bytes = match take_body(req).read_all(MAX_ART) {
                Ok(b) => b,
                Err(_) => return Reply::error(413, "image too large"),
            };
            if !bytes.starts_with(PNG_MAGIC) {
                return Reply::error(400, "label must be a png");
            }
            let laid = match (logo, whole) {
                (true, _) => logo_label(&bytes, None, &cart.stem, cart.platform),
                (_, true) => whole_label(&bytes, cart),
                _ => Some(bytes),
            };
            let Some(bytes) = laid else {
                return Reply::error(400, "label must be a png");
            };
            let mut body = Body::from_bytes(bytes);
            let segs = card_path("Labels", tag, &name);
            let sent = {
                // From this look to the end of the write.
                let _one = exclusive();
                still_there(cart)
                    .and_then(|()| match new {
                        true => no_label_yet(root, cart),
                        false => keep_label(root, cart).map(|_| ()),
                    })
                    .and_then(|()| transfer::receive_whole(root, &segs, &mut body, measure))
            };
            match sent {
                Ok(dest) => {
                    // Only once it is taken: a refused one leaves nothing on the card.
                    if let Ok(png) = fs::read(&dest) {
                        source::note(root, &png, Source::Player, None);
                    }
                    placed(root, cart, dest);
                    ok()
                }
                Err(r) => refused(r),
            }
        }
        "DELETE" => {
            let Some(label) = &cart.label else {
                return Reply::error(404, "not found");
            };
            let _one = exclusive();
            let kept = keep_label(root, cart);
            match kept.and_then(|_| at(root, &["Labels", tag, &file_name(label)])) {
                Ok(p) => match fs::remove_file(p) {
                    Ok(()) => ok(),
                    Err(_) => Reply::error(500, "delete failed"),
                },
                Err(r) => refused(r),
            }
        }
        _ => Reply::error(405, "method not allowed"),
    }
}

fn state_dirs(root: &Path, cart: &Cart) -> Vec<PathBuf> {
    Core::ALL
        .iter()
        .filter_map(|c| {
            at(
                root,
                &["States", cart.platform.dir_name(), c.as_str(), &cart.stem],
            )
            .ok()
        })
        .collect()
}

fn companions(root: &Path, index: &Index, cart: &Cart) -> Result<Vec<PathBuf>, Refused> {
    let tag = cart.platform.dir_name();
    let mut out = Vec::new();
    for name in index.saves(&cart.stem) {
        out.push(at(root, &["Saves", tag, name])?);
    }
    if let Some(label) = &cart.label {
        out.push(at(root, &["Labels", tag, &file_name(label)])?);
    }
    if let Some(guide) = index.guide(&cart.stem) {
        out.push(at(root, &["Guides", tag, guide])?);
    }
    for (folder, _, name) in named_files(root, cart) {
        out.push(at(root, &[folder, tag, &name])?);
    }
    Ok(out)
}

fn game_of(cart: &Cart) -> Game<'_> {
    Game { platform: cart.platform, stem: &cart.stem }
}

/// The game's cheats, its notes, its description, its card photo, its box and its previews, as the
/// card spells them: folder, ending and name. None when another file is a game of that name too: it
/// still uses them.
fn named_files(root: &Path, cart: &Cart) -> Vec<(&'static str, &'static str, String)> {
    if game_of(cart).has_twin(root) {
        return Vec::new();
    }
    let (tag, stem) = (cart.platform.dir_name(), &cart.stem);
    let mut found = Vec::new();
    for (folder, endings) in [
        (CHEATS_DIR, &[".cht"][..]),
        (NOTES_DIR, &[".txt"]),
        (ABOUT_DIR, &[".txt"]),
        ("Labels", &[CARD_PHOTO_SUFFIX]),
        (BOXES_DIR, &BOX_ENDINGS),
        (PREVIEWS_DIR, &PREVIEW_ENDINGS),
    ] {
        let mut names = at(root, &[folder, tag]).map(|d| listing(&d)).unwrap_or_default();
        for ending in endings {
            if let Some(name) = names.remove(&format!("{stem}{ending}").to_lowercase()) {
                found.push((folder, *ending, name));
            }
        }
    }
    found
}

fn delete(root: &Path, index: &Index, cart: &Cart, req: &Request) -> Reply {
    let tag = cart.platform.dir_name();
    let purge = req.query.get("purge").map(String::as_str) == Some("true");
    let rom_name = file_name(&cart.rom);
    let rom = match at(root, &["Games", tag, &rom_name]) {
        Ok(p) => p,
        Err(r) => return refused(r),
    };
    let extras = if purge {
        match companions(root, index, cart) {
            Ok(v) => v,
            Err(r) => return refused(r),
        }
    } else {
        Vec::new()
    };
    if fs::remove_file(&rom).is_err() {
        return Reply::error(500, "delete failed");
    }
    forget_gift(root, cart.platform, &cart.stem, None);
    if purge {
        for path in extras {
            let _ = fs::remove_file(path);
        }
        for dir in state_dirs(root, cart) {
            let _ = fs::remove_dir_all(dir);
        }
        // The lists are read, then written: a rename may be writing them too.
        let _one = exclusive();
        refs::drop_all(root, cart.platform, &cart.stem, index.guide(&cart.stem));
        super::carts::forget(root, cart.platform, &cart.stem);
    }
    ok()
}

/// What is known of a game that came from RomM goes with it.
pub(super) fn forget_gift(root: &Path, platform: Platform, stem: &str, to: Option<&str>) {
    crate::romm::links::follow(root, platform, stem, to);
    if !root.join(crate::romm::GIFTS).is_file() {
        return;
    }
    let mut gifts = crate::romm::Gifts::load(root);
    match to {
        Some(new) => gifts.rename(root, platform, stem, new),
        None => gifts.remove(root, platform, stem),
    }
}

fn new_rom_name(cart: &Cart, name: &str) -> Result<String, Refused> {
    card_name(name)?;
    if name.starts_with('.') {
        return Err(Refused::new(400, format!("{name:?} starts with a dot")));
    }
    if cart.platform.accepts(Path::new(name)) {
        return Ok(name.to_string());
    }
    let ext = cart
        .rom
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let full = format!("{name}.{ext}");
    card_name(&full)?;
    Ok(full)
}

fn renamed(old: &str, new_stem: &str) -> Result<String, Refused> {
    let rest = old
        .strip_prefix(stem_of(old).as_str())
        .ok_or_else(|| Refused::new(500, "rename failed"))?;
    let out = format!("{new_stem}{rest}");
    card_name(&out)?;
    Ok(out)
}

fn plan_step(
    plan: &mut Vec<(PathBuf, PathBuf)>,
    root: &Path,
    tag: &str,
    new_stem: &str,
    folder: &str,
    old: &str,
) -> Result<(), Refused> {
    let to = renamed(old, new_stem)?;
    plan.push((
        at(root, &[folder, tag, old])?,
        at(root, &[folder, tag, &to])?,
    ));
    Ok(())
}

fn clean_stem(stem: &str) -> &str {
    stem.trim_start()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
}

fn needs_sweep(root: &Path, platform: Platform) -> bool {
    let Ok(dir) = at(root, &["Games", platform.dir_name()]) else {
        return false;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .any(|name| {
            let stem = stem_of(&name);
            platform.accepts(Path::new(&name))
                && !clean_stem(&stem).is_empty()
                && clean_stem(&stem) != stem
        })
}

pub fn sweep_names(root: &Path) {
    // A disc's .cue and .m3u name their other files: renaming one would lose the rest.
    for platform in Platform::ALL.into_iter().filter(|p| !p.is_console()) {
        if !needs_sweep(root, platform) {
            continue;
        }
        for cart in carts(root, platform) {
            let clean = clean_stem(&cart.stem);
            if clean.is_empty() || clean == cart.stem {
                continue;
            }
            let ext = cart
                .rom
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = format!("{clean}.{ext}");
            let old = file_name(&cart.rom);
            match rename(root, &cart, &name) {
                Ok(()) => eprintln!("slot: renamed {old:?} to {name:?}"),
                Err(r) => eprintln!("slot: left {old:?}: {}", r.message),
            }
        }
    }
}

fn holds_something(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

fn rename(root: &Path, cart: &Cart, name: &str) -> Result<(), Refused> {
    let tag = cart.platform.dir_name();
    let new_rom = new_rom_name(cart, name)?;
    let new_stem = stem_of(&new_rom);
    if new_stem.is_empty() {
        return Err(Refused::new(400, "empty file name"));
    }
    let rom_name = file_name(&cart.rom);
    if new_rom == rom_name {
        return Ok(());
    }
    // From the look at what follows the game to the last list: a save being written may be the
    // game's first, or take one of the names, and a bag writes the same lists.
    let _one = exclusive();
    // They are found by the game's name: the cartridges they make would go, and leave their saves.
    if crate::patch::shelf::has_patches(root, cart) {
        return Err(Refused::new(409, "this game has patches, it was not renamed"));
    }
    let index = Index::new(root, cart.platform);
    let mut plan: Vec<(PathBuf, PathBuf)> = Vec::new();
    plan.push((
        at(root, &["Games", tag, &rom_name])?,
        at(root, &["Games", tag, &new_rom])?,
    ));
    for save in index.saves(&cart.stem) {
        plan_step(&mut plan, root, tag, &new_stem, "Saves", save)?;
    }
    // Looked at anew, and told apart as the scan does: the one in `cart` dates from before the wait.
    let labels = at(root, &["Labels", tag])
        .map(|d| listing(&d))
        .unwrap_or_default();
    let label = labels.get(&format!("{}.png", cart.stem).to_lowercase());
    if let Some(label) = label.filter(|name| !slot_store::is_card_photo(Path::new(name))) {
        plan_step(&mut plan, root, tag, &new_stem, "Labels", label)?;
    }
    for (folder, ending, old) in named_files(root, cart) {
        let new = format!("{new_stem}{ending}");
        card_name(&new)?;
        plan.push((at(root, &[folder, tag, &old])?, at(root, &[folder, tag, &new])?));
    }
    let shots = root.join(SCREENSHOTS_DIR).join(tag).join(&cart.stem);
    let shots_to = at(root, &[SCREENSHOTS_DIR, tag, &new_stem]);
    if holds_something(&shots) && !game_of(cart).has_twin(root) {
        plan.push((shots, shots_to.clone()?));
    }
    // A folder of its name is its booklet, beside the text of its guide.
    let booklet = at(root, &["Guides", tag]).ok().and_then(|dir| {
        Some(dir.join(listing(&dir).remove(&cart.stem.to_lowercase())?))
    });
    let booklet_to = at(root, &["Guides", tag, &new_stem]);
    if let Some(from) = booklet.filter(|b| holds_something(b) && !game_of(cart).has_twin(root)) {
        plan.push((from, booklet_to.clone()?));
    }
    let guide = index.guide(&cart.stem);
    let guide_to = match guide {
        Some(g) => {
            plan_step(&mut plan, root, tag, &new_stem, "Guides", g)?;
            Some(renamed(g, &new_stem)?)
        }
        None => None,
    };
    for core in Core::ALL {
        let from = root
            .join("States")
            .join(tag)
            .join(core.as_str())
            .join(&cart.stem);
        if from.is_dir() {
            plan.push((from, at(root, &["States", tag, core.as_str(), &new_stem])?));
        }
    }
    for (from, to) in &plan {
        // The folder of the pictures stays when the last one goes.
        let pictures = [&shots_to, &booklet_to].iter().any(|folder| folder.as_ref() == Ok(to));
        let empty = pictures && to.is_dir() && !holds_something(to);
        if fs::symlink_metadata(to).is_ok() && !same_inode(from, to) && !empty {
            return Err(Refused::new(
                409,
                format!("{} already exists", file_name(to)),
            ));
        }
    }
    let new_game = Game { stem: &new_stem, ..game_of(cart) };
    let hidden_first =
        game_settings::hide_first(root, game_of(cart), new_game).map_err(not_kept)?;
    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for step in &plan {
        if let Err(e) = super::move_path(&step.0, &step.1) {
            for (from, to) in done.into_iter().rev() {
                let _ = fs::rename(to, from);
            }
            if hidden_first {
                game_settings::unhide(root, new_game);
            }
            return Err(Refused::new(500, format!("rename failed: {e}")));
        }
        done.push(step);
    }
    let guide_move = match (guide, guide_to.as_deref()) {
        (Some(from), Some(to)) => Some(GuideMove { from, to }),
        _ => None,
    };
    refs::carry(root, cart.platform, &cart.stem, &new_stem, guide_move);
    forget_gift(root, cart.platform, &cart.stem, Some(&new_stem));
    crate::art::kept::follow(root, cart.platform, &cart.stem, &new_stem);
    crate::art::front_choices::follow(root, cart.platform, &cart.stem, &new_stem);
    super::carts::forget(root, cart.platform, &cart.stem);
    Ok(())
}

fn file_entry(path: &Path, name: &str) -> Value {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    json!({ "name": name, "size": size, "modified": modified_ms(path) })
}

fn list_files(root: &Path, folder: &str, tag: &str, names: &[&str]) -> Reply {
    let mut files = Vec::new();
    for name in names {
        match at(root, &[folder, tag, name]) {
            Ok(p) => files.push(file_entry(&p, name)),
            Err(r) => return refused(r),
        }
    }
    Reply::json(json!({ "files": files }))
}

fn extension(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| !e.is_empty())
}

fn upload(
    root: &Path,
    req: &mut Request,
    segs: Result<Vec<String>, Refused>,
    max: Option<usize>,
    measure: Measure,
) -> Result<(), Reply> {
    let sent = segs.and_then(|segs| {
        transfer::sized(&req.headers)?;
        if max.is_some_and(|m| req.body.len() > m as u64) {
            return Err(Refused::new(413, "file too large"));
        }
        transfer::receive_whole(root, &segs, &mut req.body, measure)
    });
    match sent {
        Ok(_) => Ok(()),
        Err(r) => {
            // All of it: the page reads this answer, and only this one.
            drain(req);
            Err(refused(r))
        }
    }
}

fn saves(root: &Path, index: &Index, cart: &Cart, req: &mut Request, measure: Measure) -> Reply {
    let tag = cart.platform.dir_name();
    let owned = index.saves(&cart.stem);
    match req.method.as_str() {
        "GET" | "HEAD" => match req.query.get("file") {
            None => {
                let names: Vec<&str> = owned.iter().map(String::as_str).collect();
                list_files(root, "Saves", tag, &names)
            }
            Some(file) => match owned.iter().find(|n| *n == file) {
                Some(name) => match at(root, &["Saves", tag, name]) {
                    Ok(p) => Reply::file(p),
                    Err(r) => refused(r),
                },
                None => Reply::error(404, "not found"),
            },
        },
        "DELETE" => {
            let Some(file) = req.query.get("file") else {
                return Reply::error(400, "file param required");
            };
            let Some(name) = owned.iter().find(|n| *n == file) else {
                return Reply::error(404, "not found");
            };
            match at(root, &["Saves", tag, name]) {
                Ok(p) => match fs::remove_file(p) {
                    Ok(()) => ok(),
                    Err(_) => Reply::error(500, "delete failed"),
                },
                Err(r) => refused(r),
            }
        }
        "POST" => {
            let Some(name) = req.query.get("name").cloned().filter(|n| !n.is_empty()) else {
                drain(req);
                return Reply::error(400, "name param required");
            };
            let segs = card_name(&name).and_then(|_| {
                let ext =
                    extension(&name).ok_or_else(|| Refused::new(400, "name needs an extension"))?;
                if !SAVE_EXTENSIONS.contains(&ext.as_str()) {
                    return Err(Refused::new(400, "saves are .sav or .srm"));
                }
                let target = format!("{}.{ext}", cart.stem);
                card_name(&target)?;
                Ok(card_path("Saves", tag, &target))
            });
            match upload(root, req, segs, None, measure) {
                Ok(()) => {
                    Reply::json(json!({ "ok": true, "resumeCores": resume_cores(root, cart) }))
                }
                Err(reply) => reply,
            }
        }
        _ => Reply::error(405, "method not allowed"),
    }
}

fn guides(root: &Path, index: &Index, cart: &Cart, req: &mut Request, measure: Measure) -> Reply {
    let tag = cart.platform.dir_name();
    let owned = index.guide(&cart.stem);
    match req.method.as_str() {
        "GET" | "HEAD" => match req.query.get("file") {
            None => list_files(root, "Guides", tag, &owned.into_iter().collect::<Vec<_>>()),
            Some(file) => match owned.filter(|n| n == file) {
                Some(name) => match at(root, &["Guides", tag, name]) {
                    Ok(p) => Reply::file(p),
                    Err(r) => refused(r),
                },
                None => Reply::error(404, "not found"),
            },
        },
        "DELETE" => {
            let Some(file) = req.query.get("file") else {
                return Reply::error(400, "file param required");
            };
            let Some(name) = owned.filter(|n| n == file) else {
                return Reply::error(404, "not found");
            };
            match at(root, &["Guides", tag, name]) {
                Ok(p) => match fs::remove_file(p) {
                    Ok(()) => {
                        refs::guide_spot(root, cart.platform, name, None);
                        ok()
                    }
                    Err(_) => Reply::error(500, "delete failed"),
                },
                Err(r) => refused(r),
            }
        }
        "POST" => {
            let Some(name) = req.query.get("name").cloned().filter(|n| !n.is_empty()) else {
                drain(req);
                return Reply::error(400, "name param required");
            };
            let segs = card_name(&name).and_then(|_| {
                if extension(&name).as_deref() != Some("txt") {
                    return Err(Refused::new(400, "guides are .txt"));
                }
                let target = owned
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{}.txt", cart.stem));
                card_name(&target)?;
                Ok(card_path("Guides", tag, &target))
            });
            match upload(root, req, segs, Some(MAX_GUIDE), measure) {
                Ok(()) => ok(),
                Err(reply) => reply,
            }
        }
        _ => Reply::error(405, "method not allowed"),
    }
}
