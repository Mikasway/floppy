//! `/api/bag`, the moving bag: the player's saves, lists and settings in one file, to take to
//! another card or console. `GET` makes one. `POST` takes one in and says what it would change,
//! `POST ?apply` unpacks it, `DELETE` throws it away. One bag waits at a time, none longer than
//! the server.
//!
//! With `keep`, the games that have another save on the card are left as they are: `POST ?keep`
//! asks for no room for them, and shows them still, `POST ?apply&keep` unpacks the rest.

mod check;
mod contents;
mod pack;
mod unpack;

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde_json::{json, Value};
use slot_store::read_slot_state;

use super::paths::Refused;
use super::space::{Measure, RESERVE};
use super::transfer::{self, write_failed};
use super::{Reply, Request};
use check::{check, Refusal, MAX_ARCHIVE};
use pack::{drop_file, pack, today, OUT};
use unpack::{apply, preview, preview_both};

pub(crate) use unpack::{applied, clear_applied, keep_card_keys};
#[cfg(test)]
pub(crate) use {contents::CONFIG_FILES, unpack::mark_applied};

pub(crate) fn bag_save_path(path: &str) -> bool {
    path.starts_with("Saves/") && contents::accepts(path)
}

const DIR: &str = "Cache/bag";
const IN: &str = "in.zip";
/// The id of the bag that waits, once checked: to know it again without reading it whole.
const IN_ID: &str = "in.id";

/// Why a request ends in an error, as the page is told: `code` is what it chooses its words by.
#[derive(Debug)]
struct Fault {
    status: u16,
    code: &'static str,
    message: String,
    /// Bytes needed, and bytes free.
    room: Option<(u64, u64)>,
    /// The file of the card it is about.
    path: Option<String>,
}

impl Fault {
    fn new(status: u16, code: &'static str, message: impl Into<String>) -> Fault {
        Fault {
            status,
            code,
            message: message.into(),
            room: None,
            path: None,
        }
    }

    fn of(mut self, path: &str) -> Fault {
        self.path.get_or_insert_with(|| path.into());
        self
    }

    fn unread(path: &str, e: &io::Error) -> Fault {
        eprintln!("slot: bag: {path}: {e}");
        Fault::new(500, "unread", "a file of the card could not be read").of(path)
    }

    fn closing() -> Fault {
        Fault::new(503, "closing", "the console is closing the page")
    }

    fn json(&self) -> Value {
        let mut out = json!({ "error": self.message, "code": self.code });
        if let Some((need, free)) = self.room {
            out["need"] = json!(need);
            out["free"] = json!(free);
        }
        if let Some(path) = &self.path {
            out["path"] = json!(path);
        }
        out
    }

    fn reply(&self) -> Reply {
        Reply::Json(self.status, self.json().to_string())
    }
}

impl From<Refusal> for Fault {
    fn from(refusal: Refusal) -> Fault {
        match refusal {
            Refusal::NotABag => Fault::new(400, "not_a_bag", "not a Floppy bag"),
            Refusal::Newer => Fault::new(400, "newer", "this bag comes from a newer Floppy"),
            Refusal::TooBig => Fault::new(413, "too_big", "this bag is too big"),
            Refusal::Closing => Fault::closing(),
            Refusal::Damaged => Fault::new(400, "damaged", "this bag is damaged"),
        }
    }
}

impl From<Refused> for Fault {
    fn from(refused: Refused) -> Fault {
        let code = match refused.status {
            409 => "interrupted",
            413 => "too_big",
            507 => "no_room",
            _ => "card",
        };
        Fault::new(refused.status, code, refused.message)
    }
}

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Fault {
        write_failed(&e).into()
    }
}

/// Refuses what would not fit beside the room left for saves.
fn room_for(root: &Path, need: u64, measure: Measure) -> Result<(), Fault> {
    match measure(root).without(RESERVE) {
        Some(free) if need > free => Err(Fault {
            room: Some((need, free)),
            ..Fault::new(507, "no_room", "not enough space on the card")
        }),
        _ => Ok(()),
    }
}

/// Asked between two files: the page being closed, and the power, wait for none more.
fn go_on(stop: &AtomicBool) -> Result<(), Fault> {
    match stop.load(Ordering::SeqCst) {
        true => Err(Fault::closing()),
        false => Ok(()),
    }
}

/// One request at a time: they share the files of [`DIR`].
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// How much of a refused bag is read on: the page reads the answer only once everything is sent.
/// One bigger than any bag of saves, a film chosen by mistake, is cut short instead.
const READ_ON: u64 = 64 << 20;

pub(super) fn bag(root: &Path, mut req: Request, measure: Measure) -> Reply {
    let reply = answer(root, &mut req, measure);
    // Once the others may go on.
    let _ = io::copy(&mut (&mut req.body).take(READ_ON), &mut io::sink());
    reply
}

fn answer(root: &Path, req: &mut Request, measure: Measure) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    let _one = alone();
    if let Err(closing) = go_on(&req.stop) {
        return closing.reply();
    }
    let apply = req.query.get("apply").cloned();
    let done = match (req.method.as_str(), apply) {
        ("GET", _) => send(root, req, measure),
        ("POST", Some(id)) => unpack_it(root, req, &id, measure),
        ("POST", None) => {
            let taken = take_in(root, req, measure);
            if taken.is_err() {
                let _ = drop_waiting(root);
            }
            taken
        }
        // Another page may have sent its own bag meanwhile: that one stays.
        ("DELETE", _) if req.query.get("id").is_some_and(|id| !waits(root, id)) => {
            Ok(Reply::json(json!({ "ok": true })))
        }
        ("DELETE", _) => drop_waiting(root)
            .map(|()| Reply::json(json!({ "ok": true })))
            .map_err(Fault::from),
        _ => return Reply::error(405, "method not allowed"),
    };
    done.unwrap_or_else(|fault| fault.reply())
}

fn drop_waiting(root: &Path) -> io::Result<()> {
    let dir = root.join(DIR);
    drop_file(&dir.join(IN)).and(drop_file(&dir.join(IN_ID)))
}

/// Whether the bag that waits is the one the page was told of as `id`.
fn waits(root: &Path, id: &str) -> bool {
    fs::read(root.join(DIR).join(IN_ID)).is_ok_and(|there| there == id.as_bytes())
}

fn send(root: &Path, req: &Request, measure: Measure) -> Result<Reply, Fault> {
    none_seated(root)?;
    let (out, skipped) = pack(root, measure, &req.stop)?;
    let bag = File::open(&out)?;
    // Sent from here on whatever becomes of its name, which is the next one's.
    if let Err(e) = drop_file(&out) {
        eprintln!("slot: bag: {OUT}: {e}");
    }
    let name = format!("attachment; filename=\"floppy-bag-{}.zip\"", today());
    Ok(Reply::Opened(bag, "application/zip")
        .with_header("Content-Disposition", &name)
        // As the manifest has it, for a page that does not open the file.
        .with_header("X-Floppy-Skipped", &skipped.to_string())
        .with_header("Cache-Control", "no-store")
        .with_header("X-Content-Type-Options", "nosniff"))
}

/// Receives a bag, and answers with what it would change.
fn take_in(root: &Path, req: &mut Request, measure: Measure) -> Result<Reply, Fault> {
    transfer::sized(&req.headers)?;
    none_seated(root)?;
    if req.body.len() > MAX_ARCHIVE {
        return Err(Refusal::TooBig.into());
    }
    let waiting = root.join(DIR).join(IN);
    drop_waiting(root)?;
    room_for(root, req.body.len(), measure)?;
    transfer::receive_then(root, &mut req.body, measure, RESERVE, |temp| {
        fs::create_dir_all(root.join(DIR))?;
        fs::rename(temp, &waiting)
    })?;
    let checked = check(&waiting, &req.stop)?;
    let (changes, need, replacing) = preview_both(root, &waiting, &checked, &req.stop)?;
    let all = room_for(root, need, measure);
    let room_for_all = all.is_ok();
    match req.query.contains_key("keep") {
        true => room_for(root, need - replacing, measure)?,
        false => all?,
    }
    let id = checked.id();
    fs::write(root.join(DIR).join(IN_ID), &id)?;
    let mut out = changes.json();
    out["skipped"] = json!(checked.skipped);
    out["room_for_all"] = json!(room_for_all);
    out["id"] = json!(id);
    Ok(Reply::json(out))
}

/// Unpacks the bag that waits, when it is still the one the page was told of as `id`.
fn unpack_it(root: &Path, req: &Request, id: &str, measure: Measure) -> Result<Reply, Fault> {
    none_seated(root)?;
    let waiting = root.join(DIR).join(IN);
    if !waiting.is_file() {
        return Err(Fault::new(409, "no_bag", "no bag is waiting"));
    }
    let mut checked = check(&waiting, &req.stop)?;
    checked.keep = req.query.contains_key("keep");
    if checked.id() != id {
        return Err(Fault::new(409, "other_bag", "another bag is waiting"));
    }
    let (_, need) = preview(root, &waiting, &checked, &req.stop)?;
    room_for(root, need, measure)?;
    let done = apply(root, &waiting, &checked, &req.stop);
    // Done or not, the same bag is sent again to go on: its room is given back.
    let _ = drop_waiting(root);
    match done {
        Ok(done) => {
            eprintln!("slot: bag: {} files unpacked", done.files);
            let mut out = done.changes.json();
            out["ok"] = json!(true);
            out["files"] = json!(done.files);
            Ok(Reply::json(out))
        }
        Err(stopped) => {
            eprintln!("slot: bag: stopped after {} files", stopped.files);
            Ok(Reply::Json(stopped.why.status, stopped.json().to_string()))
        }
    }
}

/// An eject the card refused leaves the game seated: its save is still to be written.
/// One refused before another game was played is only in memory: a bag would go without it, and
/// it would be written over the one a bag brings.
fn none_seated(root: &Path) -> Result<(), Fault> {
    if held().contains(root) {
        return Err(Fault::new(
            409,
            "save_waiting",
            "a save is still to be written",
        ));
    }
    match read_slot_state(root)
        .cart
        .is_some_and(|cart| !cart.is_empty())
    {
        true => Err(Fault::new(409, "game_seated", "a game is in the slot")),
        false => Ok(()),
    }
}

/// The cards with a save the application could not write yet.
fn held() -> MutexGuard<'static, HashSet<PathBuf>> {
    static HELD: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn saves_held(root: &Path, any: bool) {
    match any {
        true => held().insert(root.to_owned()),
        false => held().remove(root),
    };
}

/// Removes the bags left there. What says that one was unpacked stays for the application.
pub(super) fn sweep(root: &Path) {
    for name in [OUT, IN, IN_ID] {
        if let Err(e) = drop_file(&root.join(DIR).join(name)) {
            eprintln!("slot: bag sweep: {name}: {e}");
        }
    }
    let _ = fs::remove_dir_all(root.join(DIR).join(unpack::READ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::http::sent;
    use crate::server::{Body, Space};
    use std::sync::Arc;

    fn get(root: &Path, measure: Measure) -> Reply {
        let req = Request {
            method: "GET".into(),
            path: vec!["api".into(), "bag".into()],
            query: Default::default(),
            headers: Default::default(),
            body: Body::from_bytes(Vec::new()),
            stop: Arc::default(),
        };
        bag(root, req, measure)
    }

    /// Two clicks: the second bag is begun before the first is sent.
    #[test]
    fn a_bag_is_sent_whole_whatever_becomes_of_the_next() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
        fs::write(d.path().join("Saves/GBA/Alpha.sav"), b"alpha").unwrap();
        let first = get(d.path(), |_| Space {
            total: 1 << 40,
            free: 1 << 39,
            largest: None,
        });
        let second = get(d.path(), |_| Space {
            total: 1 << 40,
            free: 0,
            largest: None,
        });
        assert!(sent(second).starts_with(b"HTTP/1.1 507"));
        let first = sent(first);
        assert!(
            first.starts_with(b"HTTP/1.1 200"),
            "{}",
            String::from_utf8_lossy(&first)
        );
        let at = first.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let there = d.path().join("got.zip");
        fs::write(&there, &first[at..]).unwrap();
        assert_eq!(
            check(&there, &AtomicBool::new(false)).unwrap().items.len(),
            1
        );
    }
}
