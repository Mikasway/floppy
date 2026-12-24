//! `/api/bag`, the moving bag: the player's saves, lists and settings in one file, to take to
//! another card or console. `GET` makes one. `POST` takes one in and says what it would change,
//! `POST ?apply` unpacks it, `DELETE` throws it away. One bag waits at a time, none longer than
//! the server.

mod check;
mod contents;
mod pack;
mod unpack;

use std::collections::HashSet;
use std::fs;
use std::io;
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
use unpack::{apply, preview};

#[cfg(test)]
pub(crate) use {contents::CONFIG_FILES, unpack::mark_applied};
pub(crate) use unpack::{applied, clear_applied, keep_card_keys};

const DIR: &str = "Cache/bag";
const IN: &str = "in.zip";

/// Why a request ends in an error, as the page is told: `code` is what it chooses its words by.
#[derive(Debug)]
struct Fault {
    status: u16,
    code: &'static str,
    message: String,
    /// Bytes needed, and bytes free.
    room: Option<(u64, u64)>,
}

impl Fault {
    fn new(status: u16, code: &'static str, message: impl Into<String>) -> Fault {
        Fault {
            status,
            code,
            message: message.into(),
            room: None,
        }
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

pub(super) fn bag(root: &Path, mut req: Request, measure: Measure) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    let _one = alone();
    if let Err(closing) = go_on(&req.stop) {
        return closing.reply();
    }
    let apply = req.query.contains_key("apply");
    let done = match req.method.as_str() {
        "GET" => send(root, &req, measure),
        "POST" if apply => unpack_it(root, &req, measure),
        "POST" => {
            let taken = take_in(root, &mut req, measure);
            if taken.is_err() {
                // All of it: the page reads the answer only once everything is sent.
                let _ = io::copy(&mut req.body, &mut io::sink());
                let _ = drop_file(&root.join(DIR).join(IN));
            }
            taken
        }
        "DELETE" => drop_file(&root.join(DIR).join(IN))
            .map(|()| Reply::json(json!({ "ok": true })))
            .map_err(Fault::from),
        _ => return Reply::error(405, "method not allowed"),
    };
    done.unwrap_or_else(|fault| fault.reply())
}

fn send(root: &Path, req: &Request, measure: Measure) -> Result<Reply, Fault> {
    none_seated(root)?;
    let (out, skipped) = pack(root, measure, &req.stop)?;
    let name = format!("attachment; filename=\"floppy-bag-{}.zip\"", today());
    Ok(Reply::file(out)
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
    drop_file(&waiting)?;
    room_for(root, req.body.len(), measure)?;
    transfer::receive_then(root, &mut req.body, measure, RESERVE, |temp| {
        fs::create_dir_all(root.join(DIR))?;
        fs::rename(temp, &waiting)
    })?;
    let checked = check(&waiting, &req.stop)?;
    let (changes, need) = preview(root, &waiting, &checked, &req.stop)?;
    room_for(root, need, measure)?;
    let mut out = changes.json();
    out["skipped"] = json!(checked.skipped);
    Ok(Reply::json(out))
}

fn unpack_it(root: &Path, req: &Request, measure: Measure) -> Result<Reply, Fault> {
    none_seated(root)?;
    let waiting = root.join(DIR).join(IN);
    if !waiting.is_file() {
        return Err(Fault::new(409, "no_bag", "no bag is waiting"));
    }
    let checked = check(&waiting, &req.stop)?;
    let (_, need) = preview(root, &waiting, &checked, &req.stop)?;
    room_for(root, need, measure)?;
    let done = apply(root, &waiting, &checked, &req.stop);
    // Done or not, the same bag is sent again to go on: its room is given back.
    let _ = drop_file(&waiting);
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
            let mut out = stopped.why.json();
            out["reason"] = out["code"].take();
            out["code"] = json!("stopped");
            out["files"] = json!(stopped.files);
            out["at"] = stopped.at.map_or(Value::Null, |game| game.json());
            Ok(Reply::Json(stopped.why.status, out.to_string()))
        }
    }
}

/// An eject the card refused leaves the game seated: its save is still to be written.
/// One refused before another game was played is only in memory: a bag would go without it, and
/// it would be written over the one a bag brings.
fn none_seated(root: &Path) -> Result<(), Fault> {
    if held().contains(root) {
        return Err(Fault::new(409, "save_waiting", "a save is still to be written"));
    }
    match read_slot_state(root).cart.is_some_and(|cart| !cart.is_empty()) {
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
    for name in [OUT, IN] {
        if let Err(e) = drop_file(&root.join(DIR).join(name)) {
            eprintln!("slot: bag sweep: {name}: {e}");
        }
    }
    let _ = fs::remove_dir_all(root.join(DIR).join(unpack::READ));
}
