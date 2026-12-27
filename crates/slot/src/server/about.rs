//! `/api/games/<SYS>/<id>/about`: what a game is about, a few lines brought over by the page. One
//! already on the card is never written over: `POST` takes `?new` only.

use std::fs;
use std::path::Path;

use serde_json::json;
use slot_store::{clean_about, find_about, read_about, Cart, ABOUT_DIR, ABOUT_MAX};

use super::games::{at, drain, ok, refused, still_there};
use super::paths::{card_name, Refused};
use super::space::Measure;
use super::{transfer, Body, Reply, Request};
use crate::save_backup::exclusive;

pub(super) fn about(root: &Path, cart: &Cart, req: &mut Request, measure: Measure) -> Reply {
    let done = match req.method.as_str() {
        "GET" | "HEAD" => return read(root, cart).unwrap_or_else(refused),
        "POST" => take(root, cart, req, measure),
        "DELETE" => delete(root, cart),
        _ => return Reply::error(405, "method not allowed"),
    };
    // The page reads the answer only once everything is sent.
    drain(req);
    done.map_or_else(refused, |()| ok())
}

/// The file on the card, as `resolve` allows it: not one a link leads to elsewhere.
fn file(root: &Path, cart: &Cart) -> Result<std::path::PathBuf, Refused> {
    let gone = || Refused::new(404, "not found");
    let path = find_about(root, cart.platform, &cart.stem).ok_or_else(gone)?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(gone)?;
    at(root, &[ABOUT_DIR, cart.platform.dir_name(), name])
}

fn read(root: &Path, cart: &Cart) -> Result<Reply, Refused> {
    let text = read_about(&file(root, cart)?).map_err(|e| {
        eprintln!("slot: a description could not be read: {e}");
        Refused::new(500, "card unavailable")
    })?;
    Ok(Reply::json(json!({ "text": text })))
}

fn take(root: &Path, cart: &Cart, req: &mut Request, measure: Measure) -> Result<(), Refused> {
    transfer::sized(&req.headers)?;
    if !req.query.contains_key("new") {
        return Err(Refused::new(400, "bad request"));
    }
    if req.body.len() > ABOUT_MAX as u64 {
        return Err(Refused::new(413, "file too large"));
    }
    let sent = std::mem::replace(&mut req.body, Body::from_bytes(Vec::new()));
    let bytes = sent
        .read_all(ABOUT_MAX)
        .map_err(|_| transfer::interrupted())?;
    let text = String::from_utf8(bytes).map_err(|_| Refused::new(400, "bad request"))?;
    let text = clean_about(&text);
    if text.is_empty() {
        return Err(Refused::new(400, "bad request"));
    }
    let name = format!("{}.txt", cart.stem);
    card_name(&name)?;
    // From this look to the end of the write: a rename may be giving the game another name.
    let _one = exclusive();
    still_there(cart)?;
    if find_about(root, cart.platform, &cart.stem).is_some() {
        return Err(Refused::new(409, "a file with that name exists"));
    }
    let segs = [ABOUT_DIR, cart.platform.dir_name(), &name].map(String::from);
    let mut body = Body::from_bytes(text.into_bytes());
    transfer::receive_whole(root, &segs, &mut body, measure).map(|_| ())
}

fn delete(root: &Path, cart: &Cart) -> Result<(), Refused> {
    let _one = exclusive();
    fs::remove_file(file(root, cart)?).map_err(|_| Refused::new(500, "delete failed"))
}
