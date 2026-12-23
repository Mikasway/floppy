//! The copies of a game's saves and states in `Backups`: the page lists them, and has one given
//! back. What it takes the place of is copied first, so that this too can be undone. No copy is
//! ever deleted from here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{json, Value};
use slot_store::{atomic_copy, is_stamp, read_slot_state, Cart, Core, StateRing};

use super::games::{at, refused};
use super::overwrite::{keep_first, not_copied, MAX};
use super::paths::Refused;
use super::space::Measure;
use super::transfer::{write_failed, Claim};
use super::{Reply, Request};
use crate::backup_purge::purge;
use crate::link_save::BACKUPS as LINK;
use crate::save_backup::{copies_in, exclusive, keep_once, same_file, BACKUPS, LOAD, RESTORE, WEB};
use crate::sync::files::{day, retire_resumes, BACKUPS as SYNC};

/// The folders copies are in, and the name the page knows each by.
const ORIGINS: [(&str, &str); 6] = [
    (WEB, "web"),
    (LOAD, "load"),
    (LINK, "link"),
    (RESTORE, "restore"),
    (BACKUPS, "console"),
    (SYNC, "sync"),
];
const RESUME: &str = "resume";

struct Found {
    /// Its path in `Backups`. Only ever compared with what the page sends.
    id: String,
    file: PathBuf,
    origin: &'static str,
    /// Where it goes back, from the root of the card.
    path: String,
    /// For a state, its core and its date or `resume`.
    state: Option<(Core, String)>,
    time: u64,
    size: u64,
}

impl Found {
    fn json(&self) -> Value {
        let name = self.path.rsplit('/').next().unwrap_or_default();
        let mut out = json!({
            "id": self.id,
            "kind": if self.state.is_some() { "state" } else { "save" },
            "origin": self.origin,
            "file": name,
            "time": self.time,
            "size": self.size,
        });
        if let Some((core, stamp)) = &self.state {
            out["coreId"] = json!(core.as_str());
            out["core"] = json!(core.text());
            out["stamp"] = json!(stamp);
        }
        out
    }
}

pub fn copies(root: &Path, cart: &Cart, req: &Request, measure: Measure) -> Reply {
    match req.method.as_str() {
        "GET" | "HEAD" => {
            let (mut all, whole) = found(root, cart);
            all.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
            let all: Vec<Value> = all.iter().map(Found::json).collect();
            Reply::json(json!({ "copies": all, "complete": whole }))
        }
        "POST" => match req.query.get("id") {
            Some(id) => restore(root, cart, id, measure).unwrap_or_else(refused),
            None => Reply::error(400, "id param required"),
        },
        _ => Reply::error(405, "method not allowed"),
    }
}

/// Every copy of the game's saves and states, and whether all of `Backups` was read.
fn found(root: &Path, cart: &Cart) -> (Vec<Found>, bool) {
    let tag = cart.platform.dir_name();
    let mut out = Vec::new();
    let mut whole = true;
    for (under, origin) in ORIGINS {
        let mut add = |dir: String, state: Option<Core>| {
            let (all, read) = copies_in(root, under, Path::new(&dir));
            whole &= read;
            for (name, copy) in all {
                let state = match state {
                    None if is_save_of(&name, &cart.stem) => None,
                    Some(core) => match stamp_of(&name) {
                        Some(stamp) => Some((core, stamp)),
                        None => continue,
                    },
                    None => continue,
                };
                let Some((id, file)) = inside(root, &copy.path) else {
                    continue;
                };
                let Ok(meta) = fs::metadata(&file) else {
                    whole = false;
                    continue;
                };
                // The first of a day has no time in its name; its file does.
                let made = meta.modified().ok();
                let made = made.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                let made = made.map(|d| d.as_secs()).filter(|s| day(*s) == copy.day);
                out.push(Found {
                    id,
                    file,
                    origin,
                    path: format!("{dir}/{name}"),
                    state,
                    time: made.unwrap_or(copy.at),
                    size: meta.len(),
                });
            }
        };
        add(format!("Saves/{tag}"), None);
        for core in Core::ALL.into_iter().filter(|c| c.runs(cart.platform)) {
            let dir = format!("States/{tag}/{}/{}", core.as_str(), cart.stem);
            add(dir, Some(core));
        }
    }
    (out, whole)
}

fn is_save_of(name: &str, stem: &str) -> bool {
    let its = Path::new(name).file_stem();
    !name.starts_with('.')
        && its.is_some_and(|s| s.to_string_lossy().to_lowercase() == stem.to_lowercase())
}

fn stamp_of(name: &str) -> Option<String> {
    let stamp = name.strip_suffix(".state")?;
    (stamp == RESUME || is_stamp(stamp)).then(|| stamp.to_owned())
}

/// Its path in `Backups` and its file, none when a link leads it out of the card.
fn inside(root: &Path, file: &Path) -> Option<(String, PathBuf)> {
    let path = file.strip_prefix(root).ok()?;
    let names: Option<Vec<&str>> = path.iter().map(|n| n.to_str()).collect();
    let names = names?;
    let file = at(root, &names).ok()?;
    Some((names[1..].join("/"), file))
}

fn restore(root: &Path, cart: &Cart, id: &str, measure: Measure) -> Result<Reply, Refused> {
    let _one = exclusive();
    let (all, _) = found(root, cart);
    let copy = all.iter().find(|c| c.id == id);
    let copy = copy.ok_or_else(|| Refused::new(404, "copy not found"))?;
    let slot = read_slot_state(root);
    let same_platform = slot.cart_platform.is_none_or(|p| p == cart.platform);
    if same_platform && slot.cart.as_deref() == Some(&cart.stem) {
        return Err(Refused::new(409, "the game is running"));
    }
    let path = goes_back_to(root, cart, copy);
    let names: Vec<&str> = path.split('/').collect();
    let dest = at(root, &names)?;
    // A save sets the game's resume states aside, a state takes the place of one file.
    let resumes = Core::ALL.into_iter().filter(|_| copy.state.is_none());
    let resumes = resumes.map(|core| resume_path(cart, core));
    let sizes: Vec<u64> = std::iter::once(path.clone())
        .chain(resumes)
        .filter_map(|p| fs::metadata(root.join(p)).ok())
        .map(|m| m.len())
        .chain([copy.size])
        .collect();
    if sizes.iter().any(|size| *size > MAX) {
        return Err(write_failed(&not_copied(
            io::ErrorKind::FileTooLarge.into(),
        )));
    }
    if same_file(&copy.file, &dest).unwrap_or(false) {
        return Ok(done(false, &[]));
    }
    // Room for the file and for the copies of all it replaces, beside the uploads under way.
    let need = sizes.iter().sum::<u64>();
    let claim = Claim::fresh(root).map_err(|e| write_failed(&e))?;
    claim.reserve(root, need, measure, 0)?;
    let cores = put_back(root, cart, copy, &path, &dest).map_err(|e| write_failed(&e))?;
    eprintln!("slot: copies: {path} given back from {}", copy.id);
    Ok(done(true, &cores))
}

fn done(changed: bool, cores: &[&str]) -> Reply {
    Reply::json(json!({ "ok": true, "changed": changed, "resumeCores": cores }))
}

/// The file a copy takes the place of. A `.sav` and a `.srm` are one save to the game, which
/// reads the first and looks at the other only without it: the one it reads is replaced.
fn goes_back_to(root: &Path, cart: &Cart, copy: &Found) -> String {
    let ends = |ext: &str| copy.path.to_lowercase().ends_with(ext);
    if copy.state.is_none() && (ends(".sav") || ends(".srm")) {
        let both = [".sav", ".srm"]
            .map(|ext| format!("Saves/{}/{}{ext}", cart.platform.dir_name(), cart.stem));
        let read = |p: &String| fs::metadata(root.join(p)).is_ok_and(|m| m.len() > 0);
        if let Some(path) = both.into_iter().find(read) {
            return path;
        }
    }
    copy.path.clone()
}

/// The cores whose resume state was set aside with the save it went with.
fn put_back(
    root: &Path,
    cart: &Cart,
    copy: &Found,
    path: &str,
    dest: &Path,
) -> io::Result<Vec<&'static str>> {
    let there = match fs::symlink_metadata(dest) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(not_copied(e)),
    };
    let kept = there && keep_first(root, RESTORE, &copy.file, path)?;
    let mut cores = Vec::new();
    let mut retired: Vec<StateRing> = Vec::new();
    if copy.state.is_none() {
        cores = keep_resumes(root, cart).map_err(not_copied)?;
    }
    let written = match copy.state {
        // Some cores keep the save in their states: one from before would undo this.
        None => retire_resumes(root, path, &mut retired),
        Some(_) => Ok(()),
    };
    let written = written.and_then(|()| {
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir)?;
        }
        atomic_copy(&copy.file, dest)
    });
    if let Err(e) = written {
        for ring in retired {
            if let Err(e) = ring.bring_resume_back() {
                eprintln!("slot: copies: {path}: its resume state stays aside: {e}");
            }
        }
        return Err(e);
    }
    if kept {
        purge(root, RESTORE, path);
    }
    cores.retain(|core| !ring(root, cart, *core).has_resume());
    Ok(cores.into_iter().map(Core::text).collect())
}

/// Copies the game's resume states. The cores that have one.
fn keep_resumes(root: &Path, cart: &Cart) -> io::Result<Vec<Core>> {
    let has = |c: &Core| c.runs(cart.platform) && ring(root, cart, *c).has_resume();
    let cores: Vec<Core> = Core::ALL.into_iter().filter(has).collect();
    for core in &cores {
        let path = resume_path(cart, *core);
        keep_once(root, RESTORE, &path)?;
        purge(root, RESTORE, &path);
    }
    Ok(cores)
}

fn resume_path(cart: &Cart, core: Core) -> String {
    let tag = cart.platform.dir_name();
    format!(
        "States/{tag}/{}/{}/{RESUME}.state",
        core.as_str(),
        cart.stem
    )
}

fn ring(root: &Path, cart: &Cart, core: Core) -> StateRing {
    StateRing::new(root, cart.platform, core, &cart.stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::space::Space;

    const RESUMED: &str = "States/GBA/mgba/Alpha/resume.state";

    fn card() -> (tempfile::TempDir, Cart) {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Games/GBA/Alpha.gba", 3);
        let cart = slot_store::scan(d.path()).unwrap().remove(0);
        (d, cart)
    }

    fn put(root: &Path, path: &str, size: u64) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(path).unwrap().set_len(size).unwrap();
    }

    fn give(root: &Path, cart: &Cart, path: &str) -> Result<Reply, Refused> {
        let room = |_: &Path| Space {
            total: 1000,
            free: 25,
            largest: None,
        };
        restore(root, cart, &format!("web/2026-01-02/{path}"), room)
    }

    /// Ten bytes over nine others: nineteen are needed, not twenty-eight.
    #[test]
    fn a_state_needs_room_for_itself_and_the_one_it_replaces() {
        let (d, cart) = card();
        put(d.path(), RESUMED, 9);
        put(d.path(), &format!("{WEB}/2026-01-02/{RESUMED}"), 10);
        assert!(give(d.path(), &cart, RESUMED).is_ok());
        assert_eq!(fs::metadata(d.path().join(RESUMED)).unwrap().len(), 10);
    }

    #[test]
    fn what_is_too_big_to_copy_is_neither_given_back_nor_set_aside() {
        let sav = "Saves/GBA/Alpha.sav";
        let of = |copy, save, resume| {
            let (d, cart) = card();
            put(d.path(), &format!("{WEB}/2026-01-02/{sav}"), copy);
            put(d.path(), sav, save);
            put(d.path(), RESUMED, resume);
            let refused = give(d.path(), &cart, sav).err().map(|r| r.status);
            assert_eq!(fs::metadata(d.path().join(sav)).unwrap().len(), save);
            assert!(d.path().join(RESUMED).exists());
            refused
        };
        assert_eq!(of(MAX + 1, 9, 1), Some(413));
        assert_eq!(of(10, MAX + 1, 1), Some(413));
        assert_eq!(of(10, 9, MAX + 1), Some(413));
        // Too big, but not even different.
        assert_eq!(of(MAX + 1, MAX + 1, 1), Some(413));
    }
}
