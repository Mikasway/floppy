//! `/api/games/<SYS>/<id>/pictures`: where the game's label comes from, and another one in its
//! place. `POST ?find=<source>` asks one source and sets its picture aside, `GET ?see=<id>` shows
//! it on the game's own cart, `POST ?use=<id>` puts it there. The label it replaces is copied
//! first, and is put back the same way.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use slot_store::Cart;

use super::games::{at, label_name, ok, placed, refused, still_there};
use super::paths::Refused;
use super::space::Measure;
use super::{carts, overwrite, transfer, Body, Reply, Request};
use crate::art::source::{self, Origin, Source};
use crate::art::{choices, kept, make};
use crate::save_backup::exclusive;
use crate::update::UpdateFail;

/// Pictures found and not taken yet.
const FOUND: &str = "Cache/art/choice";
/// Past this many files, the oldest go.
const FOUND_MAX: usize = 40;
/// Copies the page is told of. The others stay on the card.
const SHOWN: usize = 10;

pub(super) type Find<'a> = &'a dyn Fn(&Cart, Source) -> Result<Option<Vec<u8>>, UpdateFail>;

pub(super) fn pictures(root: &Path, cart: &Cart, req: &Request, measure: Measure, find: Find) -> Reply {
    let asked = |what: &str| req.query.get(what).map(String::as_str);
    let done = match req.method.as_str() {
        "GET" | "HEAD" => match asked("see") {
            Some(id) => see(root, cart, id, req),
            None => Ok(Reply::json(told(root, cart))),
        },
        "POST" => match (asked("find"), asked("use")) {
            (Some(from), None) => look(root, cart, from, find),
            (None, Some(id)) => take(root, cart, id, measure).map(|()| ok()),
            _ => Err(Refused::new(400, "bad request")),
        },
        _ => return Reply::error(405, "method not allowed"),
    };
    done.unwrap_or_else(refused)
}

fn gone() -> Refused {
    Refused::new(404, "not found")
}

fn described(root: &Path, picture: &[u8]) -> Value {
    let origin = source::of(root, picture);
    let Origin { source, region } = match origin {
        Some(origin) => origin,
        None => return json!({ "id": source::id(picture), "source": null, "region": null }),
    };
    json!({ "id": source::id(picture), "source": source.name(), "region": region })
}

fn told(root: &Path, cart: &Cart) -> Value {
    // One that does not read is there all the same.
    let unread = || json!({ "id": "", "source": null, "region": null });
    let current = cart.label.as_deref().map(make::read_art);
    let current = current.map(|label| label.map_or_else(|_| unread(), |label| described(root, &label)));
    let mut previous: Vec<Value> = Vec::new();
    for copy in kept::of(root, cart) {
        let Some(one) = make::read_art(&copy).ok().map(|label| described(root, &label)) else {
            continue;
        };
        let known = |other: &Value| other["id"] == one["id"];
        if !current.as_ref().is_some_and(known) && !previous.iter().any(known) {
            previous.push(one);
        }
        if previous.len() == SHOWN {
            break;
        }
    }
    let sources: Vec<&str> = choices::sources(cart).into_iter().map(Source::name).collect();
    json!({ "current": current, "previous": previous, "sources": sources })
}

/// The label, copy or picture found that `id` names, by what it holds.
fn named(root: &Path, cart: &Cart, id: &str) -> Result<(PathBuf, Vec<u8>), Refused> {
    let plain = id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    if id.is_empty() || !plain {
        return Err(gone());
    }
    let found = root.join(FOUND).join(format!("{id}.png"));
    let all = std::iter::once(found).chain(cart.label.clone()).chain(kept::of(root, cart));
    all.filter_map(|path| Some((make::read_art(&path).ok()?, path)))
        .find(|(bytes, _)| source::id(bytes) == id)
        .map(|(bytes, path)| (path, bytes))
        .ok_or_else(gone)
}

fn see(root: &Path, cart: &Cart, id: &str, req: &Request) -> Result<Reply, Refused> {
    let (path, _) = named(root, cart, id)?;
    let worn = Cart { label: Some(path), ..cart.clone() };
    let name = format!("{}-{}-{id}.webp", cart.platform.dir_name(), carts::key(root, cart));
    let dest = root.join(FOUND).join(name);
    match carts::render_once(&dest, &req.stop, || carts::worn(&worn)) {
        true => Ok(Reply::file(dest)),
        false => Err(Refused::new(503, "cart not rendered")),
    }
}

fn look(root: &Path, cart: &Cart, from: &str, find: Find) -> Result<Reply, Refused> {
    let from = Source::parse(from)
        .filter(|from| choices::sources(cart).contains(from))
        .ok_or_else(|| Refused::new(400, "bad request"))?;
    let picture = find(cart, from)
        .map_err(|_| Refused::new(502, "art server unavailable"))?
        .ok_or_else(|| Refused::new(404, "no label found"))?;
    let dir = root.join(FOUND);
    drop_oldest(&dir);
    let path = dir.join(format!("{}.png", source::id(&picture)));
    make::write_replacing(&path, &picture).map_err(|e| transfer::write_failed(&e))?;
    Ok(Reply::json(described(root, &picture)))
}

fn drop_oldest(dir: &Path) {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut files: Vec<_> = files
        .map(|f| (f.metadata().and_then(|m| m.modified()).ok(), f.path()))
        .collect();
    files.sort();
    let over = files.len().saturating_sub(FOUND_MAX);
    for (_, path) in &files[..over] {
        let _ = fs::remove_file(path);
    }
}

fn take(root: &Path, cart: &Cart, id: &str, measure: Measure) -> Result<(), Refused> {
    let _one = exclusive();
    still_there(cart)?;
    let (_, picture) = named(root, cart, id)?;
    let tag = cart.platform.dir_name();
    let name = keep_label(root, cart)?.unwrap_or_else(|| format!("{}.png", cart.stem));
    let segs = ["Labels", tag, &name].map(String::from);
    let dest = transfer::receive_whole(root, &segs, &mut Body::from_bytes(picture), measure)?;
    placed(root, cart, dest);
    Ok(())
}

/// Copies the game's label, as it is now, before it goes. Its name on the card, if it has one.
/// The caller holds [`exclusive`].
pub(super) fn keep_label(root: &Path, cart: &Cart) -> Result<Option<String>, Refused> {
    let Some(name) = label_name(root, cart)? else {
        return Ok(None);
    };
    // Checked by `at`, then named from the root as copies are.
    at(root, &["Labels", cart.platform.dir_name(), &name])?;
    let label = root.join("Labels").join(cart.platform.dir_name()).join(&name);
    kept::keep(root, &label).map_err(|e| {
        eprintln!("slot: a label could not be copied: {e}");
        overwrite::refusal(&overwrite::not_copied(e)).unwrap_or_else(gone)
    })?;
    Ok(Some(name))
}

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;
