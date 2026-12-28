use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use slot_store::{collection_name_ok, read_collection, read_collections, Collection, NotMade};

use super::paths::Refused;
use super::space::{Measure, RESERVE};
use super::{games, transfer, Reply, Request};
use crate::save_backup::{exclusive, keep_and_check, COLLECTIONS};

const MAX_COVER: usize = 4 * 1024 * 1024;
const MAX_SIDE: u32 = 2048;
const COVER_DIR: &[&str] = &["Wallpapers", "Collections"];

pub(super) fn serve(root: &Path, mut req: Request, measure: Measure) -> Reply {
    let path = req.path[2..].to_vec();
    let result = serve_path(root, &mut req, &path, measure);
    if result.is_err() {
        games::drain(&mut req);
    }
    result.unwrap_or_else(|r| Reply::error(r.status, &r.message))
}

fn serve_path(
    root: &Path,
    req: &mut Request,
    path: &[String],
    measure: Measure,
) -> Result<Reply, Refused> {
    plain_dir(root, &[slot_store::COLLECTIONS_DIR])?;
    if path.first().is_some_and(|name| !collection_name_ok(name)) {
        return Err(Refused::new(400, "invalid collection name"));
    }
    match (req.method.as_str(), path) {
        ("GET", []) => {
            let collections: Vec<_> = read_collections(root).iter().map(summary).collect();
            Ok(Reply::json(json!({ "collections": collections })))
        }
        ("GET", [name]) => Ok(detail(&read_collection(root, name).map_err(card)?)),
        ("PATCH", [name]) => rename(root, name, req),
        ("DELETE", [name]) => {
            let _one = exclusive();
            slot_store::delete_collection(root, name, |path| {
                keep_and_check(root, COLLECTIONS, path)
            })
            .map_err(card)?;
            Ok(Reply::json(json!({ "ok": true })))
        }
        ("POST", [name, cover]) if cover == "cover" => upload(root, name, req, measure),
        ("DELETE", [name, cover]) if cover == "cover" => {
            let _one = exclusive();
            let collection = slot_store::set_collection_cover(root, name, None).map_err(card)?;
            Ok(detail(&collection))
        }
        (_, [] | [_]) => Err(Refused::new(405, "method not allowed")),
        _ => Err(Refused::new(404, "not found")),
    }
}

fn summary(collection: &Collection) -> Value {
    json!({ "name": collection.name, "cover": collection.cover, "count": collection.games.len() })
}

fn detail(collection: &Collection) -> Reply {
    let mut value = summary(collection);
    value["games"] = json!(collection
        .games
        .iter()
        .map(|game| json!({
            "name": game.stem,
            "system": game.platform.dir_name(),
        }))
        .collect::<Vec<_>>());
    Reply::json(value)
}

fn rename(root: &Path, from: &str, req: &mut Request) -> Result<Reply, Refused> {
    let bytes = body(req, 1024)?;
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| Refused::new(400, "invalid collection name"))?;
    let name = value["name"]
        .as_str()
        .ok_or_else(|| Refused::new(400, "invalid collection name"))?;
    let _one = exclusive();
    slot_store::rename_collection(root, from, name).map_err(|why| match why {
        NotMade::Name => Refused::new(400, "invalid collection name"),
        NotMade::Taken => Refused::new(409, "destination already exists"),
        NotMade::Full => Refused::new(409, "busy"),
        NotMade::Card(e) => card(e),
    })?;
    Ok(Reply::json(json!({ "name": name })))
}

fn body(req: &mut Request, max: usize) -> Result<Vec<u8>, Refused> {
    if req.body.len() > max as u64 {
        return Err(Refused::new(413, "file too large"));
    }
    let body = std::mem::replace(&mut req.body, super::Body::from_bytes(Vec::new()));
    body.read_all(max)
        .map_err(|_| Refused::new(400, "upload interrupted"))
}

fn upload(root: &Path, name: &str, req: &mut Request, measure: Measure) -> Result<Reply, Refused> {
    let bytes = body(req, MAX_COVER)?;
    let _one = exclusive();
    let _ = read_collection(root, name).map_err(card)?;
    let dir = plain_dir(root, COVER_DIR)?;
    // Inspect IHDR dimensions before the shared decoder allocates its output.
    let dimension = |at| {
        bytes
            .get(at..at + 4)
            .and_then(|b: &[u8]| b.try_into().ok())
            .map(u32::from_be_bytes)
            .is_some_and(|n| (1..=MAX_SIDE).contains(&n))
    };
    if bytes.get(..16) != Some(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        || !dimension(16)
        || !dimension(20)
        || slot_ui::decode_png_bytes(&bytes).is_none()
    {
        return Err(Refused::new(422, "invalid PNG cover"));
    }
    let room = measure(root).without(RESERVE);
    if room.is_some_and(|free| free < bytes.len() as u64 + slot_store::COLLECTION_BYTES_MAX as u64)
    {
        return Err(Refused::new(507, "not enough space on the card"));
    }
    fs::create_dir_all(&dir).map_err(card)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    // The image may be selected by another collection. Each upload gets its own file.
    let (file, path) = (0..100)
        .find_map(|i| {
            let file = format!("Cover-{stamp}-{i}.png");
            let path = dir.join(&file);
            matches!(fs::symlink_metadata(&path), Err(e) if e.kind() == ErrorKind::NotFound)
                .then_some((file, path))
        })
        .ok_or_else(|| Refused::new(500, "the card could not store the file"))?;
    slot_store::atomic_write(&path, &bytes).map_err(card)?;
    match slot_store::set_collection_cover(root, name, Some(&file)) {
        Ok(collection) => Ok(detail(&collection)),
        Err(error) => {
            let _ = fs::remove_file(path);
            Err(card(error))
        }
    }
}

fn plain_dir(root: &Path, parts: &[&str]) -> Result<PathBuf, Refused> {
    let mut dir = root.to_path_buf();
    for piece in parts {
        dir.push(piece);
        match fs::symlink_metadata(&dir) {
            Ok(meta) if !meta.is_dir() => return Err(Refused::new(403, "forbidden")),
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(card(error)),
            _ => {}
        }
    }
    Ok(dir)
}

fn card(error: io::Error) -> Refused {
    match error.kind() {
        ErrorKind::NotFound => Refused::new(404, "not found"),
        _ => transfer::write_failed(&error),
    }
}
