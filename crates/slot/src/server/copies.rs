//! The copies of a game's saves and states in `Backups`: the page lists them, and has one given
//! back. What it takes the place of is copied first, so that this too can be undone. No copy is
//! ever deleted from here.

use std::path::Path;

use serde_json::{json, Value};
use slot_store::{read_slot_state, Cart, Core};

use super::games::{at, refused};
use super::paths::Refused;
use super::space::Measure;
use super::transfer::{write_failed, Claim};
use super::{Reply, Request};
use crate::save_backup::{exclusive, same_file};
use crate::save_restore::{found, goes_to, newest_first, put_back, room, Kept, Origin};

/// The name the page knows each origin by.
fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Web => "web",
        Origin::Load => "load",
        Origin::Link => "link",
        Origin::Restore => "restore",
        Origin::Console => "console",
        Origin::Sync => "sync",
        Origin::Play => "play",
    }
}

impl Kept {
    fn json(&self) -> Value {
        let name = self.path.rsplit('/').next().unwrap_or_default();
        let mut out = json!({
            "id": self.id,
            "kind": if self.state.is_some() { "state" } else { "save" },
            "origin": origin_name(self.origin),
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
            newest_first(&mut all);
            let all: Vec<Value> = all.iter().map(Kept::json).collect();
            Reply::json(json!({ "copies": all, "complete": whole }))
        }
        "POST" => match req.query.get("id") {
            Some(id) => restore(root, cart, id, measure).unwrap_or_else(refused),
            None => Reply::error(400, "id param required"),
        },
        _ => Reply::error(405, "method not allowed"),
    }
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
    let path = goes_to(root, cart, copy);
    let names: Vec<&str> = path.split('/').collect();
    let dest = at(root, &names)?;
    // Room for the file and for the copies of all it replaces, beside the uploads under way.
    let need = room(root, cart, copy, &path).map_err(|e| write_failed(&e))?;
    if same_file(&copy.file, &dest).unwrap_or(false) {
        return Ok(done(false, &[]));
    }
    let claim = Claim::fresh(root).map_err(|e| write_failed(&e))?;
    claim.reserve(root, need, measure, 0)?;
    let cores = put_back(root, cart, copy, &path, &dest).map_err(|e| write_failed(&e))?;
    eprintln!("slot: copies: {path} given back from {}", copy.id);
    Ok(done(true, &cores))
}

fn done(changed: bool, cores: &[Core]) -> Reply {
    let cores: Vec<&str> = cores.iter().map(|core| core.text()).collect();
    Reply::json(json!({ "ok": true, "changed": changed, "resumeCores": cores }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_backup::WEB;
    use crate::server::overwrite::MAX;
    use crate::server::space::Space;
    use std::fs;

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
