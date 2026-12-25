use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::json;
use slot_store::Platform;

use super::game_settings::{self, Game};
use super::overwrite;
use super::paths::{card_name, is_hidden, resolve, Refused};
use super::ports;
use super::refs;
use super::space::{Measure, RESERVE};
use super::transfer::{self, Claim, Upload};
use super::{Body, Reply, Request};
use crate::save_backup::exclusive;

const RESOURCES: [(&str, &str); 7] = [
    ("roms", "Games"),
    ("art", "Labels"),
    ("overlays", "Bezels"),
    ("saves", "Saves"),
    ("bios", "BIOS"),
    ("wallpapers", "Wallpapers"),
    ("guides", "Guides"),
];

const VOLUME: &str = "card";
const MAX_HEADERS: usize = 16 * 1024;
const MAX_JSON: usize = 64 * 1024;
const CHUNK: usize = 64 * 1024;

pub fn folder(resource: &str) -> Option<&'static str> {
    RESOURCES
        .iter()
        .find(|(r, _)| *r == resource)
        .map(|(_, f)| *f)
}

struct Target {
    base: Vec<String>,
    sub: Vec<String>,
    display: String,
    same_top: bool,
}

pub fn resource(root: &Path, req: Request, measure: Measure) -> Reply {
    let name = req.path[1].clone();
    let folder = folder(&name).unwrap_or_default().to_string();
    let sub: Vec<String> = req.path[2..].to_vec();
    let display = std::iter::once(folder.clone())
        .chain(sub.iter().cloned())
        .collect::<Vec<_>>()
        .join("/");
    serve(
        root,
        req,
        Target {
            base: vec![folder],
            sub,
            display,
            same_top: true,
        },
        measure,
    )
}

pub fn fs(root: &Path, req: Request, measure: Measure) -> Reply {
    if req.path.len() == 2 {
        if req.method != "GET" && req.method != "HEAD" {
            return Reply::error(405, "method not allowed");
        }
        return volumes(root, measure);
    }
    if req.path[2] != VOLUME {
        return Reply::error(404, "unknown volume");
    }
    let sub: Vec<String> = req.path[3..].to_vec();
    let display = std::iter::once(VOLUME.to_string())
        .chain(sub.iter().cloned())
        .collect::<Vec<_>>()
        .join("/");
    serve(
        root,
        req,
        Target {
            base: Vec::new(),
            sub,
            display,
            same_top: false,
        },
        measure,
    )
}

fn refused(r: Refused) -> Reply {
    Reply::error(r.status, &r.message)
}

fn ok() -> Reply {
    Reply::json(json!({ "ok": true }))
}

fn volumes(root: &Path, measure: Measure) -> Reply {
    let space = measure(root);
    let (total, free) = (space.total, transfer::sendable(root, space));
    Reply::json(json!({
        "volumes": [{ "id": VOLUME, "label": "SD Card", "totalBytes": total, "freeBytes": free }]
    }))
}

fn target_path(root: &Path, segs: &[String]) -> Result<PathBuf, Refused> {
    if segs.is_empty() {
        root.canonicalize()
            .map_err(|_| Refused::new(500, "card unavailable"))
    } else {
        resolve(root, segs)
    }
}

fn serve(root: &Path, mut req: Request, t: Target, measure: Measure) -> Reply {
    let segs: Vec<String> = t.base.iter().chain(t.sub.iter()).cloned().collect();
    let path = match target_path(root, &segs) {
        Ok(p) => p,
        Err(r) => return refused(r),
    };
    let at_root = t.sub.is_empty() && t.base.is_empty();
    // Asked where an upload stands, too: the page asks first, and would send it for nothing.
    if !matches!(req.method.as_str(), "GET" | "HEAD") || req.query.contains_key("upload") {
        if let Err(r) = ports::refuse_write(root, &path) {
            transfer::drain(&mut req.body);
            return refused(r);
        }
    }
    match req.method.as_str() {
        "GET" if req.query.contains_key("upload") => Upload::new(root, &segs, &req.query)
            .and_then(|u| u.status(root, measure))
            .unwrap_or_else(refused),
        "GET" | "HEAD" => {
            if path.is_file() {
                Reply::file(path)
            } else if !path.exists() && !t.sub.is_empty() {
                Reply::error(404, "not found")
            } else {
                let recursive = req.query.get("recursive").map(String::as_str) == Some("true");
                list(&path, &t.display, recursive, at_root)
            }
        }
        "POST" => post(&mut req, root, &segs, measure),
        "PUT" => {
            if segs.is_empty() || t.sub.is_empty() && !t.base.is_empty() {
                return Reply::error(400, "path required");
            }
            if path.is_file() {
                return Reply::error(409, "a file with that name exists");
            }
            mkdir(&path)
        }
        "DELETE" => {
            if t.sub.is_empty() {
                return Reply::error(400, "path required");
            }
            if segs.len() == 1 && path.is_dir() {
                return Reply::error(403, "top-level folders can't be deleted");
            }
            delete(&path)
        }
        "PATCH" => {
            if t.sub.is_empty() {
                return Reply::error(400, "path required");
            }
            if segs.len() == 1 && path.is_dir() {
                let _ = io::copy(&mut req.body, &mut io::sink());
                return Reply::error(403, "top-level folders can't be renamed or moved");
            }
            let body = std::mem::replace(&mut req.body, Body::from_bytes(Vec::new()));
            patch(root, &t, &path, body)
        }
        _ => Reply::error(405, "method not allowed"),
    }
}

fn dotfile(name: &str) -> bool {
    slot_store::is_hidden(Path::new(name))
}

fn sort_key(name: &str) -> String {
    name.to_lowercase()
}

fn list(dir: &Path, display: &str, recursive: bool, hide_reserved: bool) -> Reply {
    let entries = match read(dir, recursive, hide_reserved) {
        Ok(entries) => entries,
        // Not made yet: nothing in it.
        Err(e) if e.kind() == io::ErrorKind::NotFound && !dir.exists() => Vec::new(),
        Err(_) => return Reply::error(500, "card unavailable"),
    };
    let list: Vec<_> = entries
        .into_iter()
        .map(|(is_dir, name, size)| json!({ "name": name, "type": if is_dir { "dir" } else { "file" }, "size": size }))
        .collect();
    Reply::json(json!({ "path": display, "entries": list }))
}

/// The whole folder or an error: part of it would look like files that are gone.
fn read(dir: &Path, recursive: bool, hide_reserved: bool) -> io::Result<Vec<(bool, String, u64)>> {
    let mut entries: Vec<(bool, String, u64)> = Vec::new();
    if recursive {
        walk(dir, dir, hide_reserved, &mut entries)?;
        entries.sort_by_key(|e| sort_key(&e.1));
        return Ok(entries);
    }
    for e in fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if hide_reserved && is_hidden(&name) || dotfile(&name) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let size = if ft.is_file() {
            e.metadata().map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        entries.push((ft.is_dir(), name, size));
    }
    entries.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| sort_key(&a.1).cmp(&sort_key(&b.1)))
    });
    Ok(entries)
}

fn walk(
    top: &Path,
    dir: &Path,
    hide_reserved: bool,
    out: &mut Vec<(bool, String, u64)>,
) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if hide_reserved && dir == top && is_hidden(&name) || dotfile(&name) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(top, &e.path(), hide_reserved, out)?;
        } else if ft.is_file() {
            let rel = e
                .path()
                .strip_prefix(top)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or(name);
            out.push((false, rel, e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
    Ok(())
}

pub(super) fn fresh_names(path: &Path) -> Result<(), Refused> {
    let mut p = path;
    while !p.exists() {
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            card_name(name)?;
        }
        match p.parent() {
            Some(parent) => p = parent,
            None => break,
        }
    }
    Ok(())
}

fn mkdir(path: &Path) -> Reply {
    if path.exists() {
        return Reply::json(json!({ "ok": true, "existed": true }));
    }
    if let Err(r) = fresh_names(path) {
        return refused(r);
    }
    match fs::create_dir_all(path) {
        Ok(()) => Reply::Json(201, json!({ "ok": true }).to_string()),
        Err(_) => Reply::error(500, "mkdir failed"),
    }
}

fn delete(path: &Path) -> Reply {
    if !path.exists() {
        return Reply::error(404, "not found");
    }
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => ok(),
        Err(_) => Reply::error(500, "delete failed"),
    }
}

fn patch(root: &Path, t: &Target, src: &Path, body: Body) -> Reply {
    let to = body
        .read_all(MAX_JSON)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("to").and_then(|s| s.as_str().map(str::to_string)))
        .unwrap_or_default();
    let to_segs: Vec<String> = to
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if to_segs.is_empty() {
        return Reply::error(400, "missing 'to' field");
    }
    if t.same_top {
        let flat = t.sub.len() == 1 && to_segs.len() == 1;
        let same = flat
            || t.sub.len() >= 2 && to_segs.len() >= 2 && t.sub[0].eq_ignore_ascii_case(&to_segs[0]);
        if !same {
            return Reply::error(403, "moves must stay within the same subdirectory");
        }
    }
    let full: Vec<String> = t.base.iter().chain(to_segs.iter()).cloned().collect();
    let mut dst = match resolve(root, &full) {
        Ok(p) => p,
        Err(r) => return refused(r),
    };
    if let Some(leaf) = to_segs.last() {
        dst.set_file_name(leaf);
    }
    if let Err(r) = ports::refuse_write(root, &dst) {
        return refused(r);
    }
    // From the look at the name to the end of the move: a save being written may be about to take
    // it. Not before, the page may be slow to send what it asks.
    let _one = exclusive();
    if !src.exists() {
        return Reply::error(404, "source not found");
    }
    if dst.exists() && !same_file(src, &dst) {
        return Reply::error(409, "destination already exists");
    }
    if let Some(leaf) = to_segs.last() {
        if let Err(r) = card_name(leaf) {
            return refused(r);
        }
    }
    if let Err(r) = fresh_names(&dst) {
        return refused(r);
    }
    if let Some(parent) = dst.parent() {
        if fs::create_dir_all(parent).is_err() {
            return Reply::error(500, "move failed");
        }
    }
    let from = game_at(root, src);
    if move_path(src, &dst).is_err() {
        return Reply::error(500, "move failed");
    }
    if let (Some(from), Some(to)) = (from, game_at(root, &dst)) {
        follow(root, from, to);
    }
    ok()
}

/// The game that file is, its name as the card spells it: the page may ask in other capitals.
fn game_at(root: &Path, path: &Path) -> Option<(Platform, String)> {
    let root = root.canonicalize().ok()?;
    let mut place = path.strip_prefix(&root).ok()?.iter().map(|s| s.to_str());
    let (games, tag, leaf) = (place.next()??, place.next()??, place.next()??);
    if place.next().is_some() || !games.eq_ignore_ascii_case("Games") {
        return None;
    }
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name().eq_ignore_ascii_case(tag))?;
    if !platform.accepts(Path::new(leaf)) || !path.is_file() {
        return None;
    }
    let names: Vec<String> = fs::read_dir(path.parent()?)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    let stem = Path::new(spelled(&names, leaf)?).file_stem()?.to_str()?.to_string();
    Some((platform, stem))
}

/// The one of `names` the card finds for `leaf`, its capitals aside.
fn spelled<'a>(names: &'a [String], leaf: &str) -> Option<&'a String> {
    let lower = leaf.to_lowercase();
    let same = names.iter().find(|n| *n == leaf);
    same.or_else(|| names.iter().find(|n| n.to_lowercase() == lower))
}

/// What is kept by the game's name goes with it. Its files among the others are moved by hand.
fn follow(root: &Path, (platform, stem): (Platform, String), (to, new): (Platform, String)) {
    let from = Game { platform, stem: &stem };
    // Another file by that name is still the game the lists show.
    if platform == to && stem != new && from.files(root) == 0 {
        refs::carry(root, platform, &stem, &new, None);
        super::games::forget_gift(root, platform, &stem, Some(&new));
    } else {
        game_settings::carry(root, from, Game { platform: to, stem: &new });
    }
}

pub fn move_path(src: &Path, dst: &Path) -> io::Result<()> {
    if src.file_name() != dst.file_name() && same_file(src, dst) {
        rename_via_temp(src, dst, &|a, b| fs::rename(a, b))
    } else {
        fs::rename(src, dst)
    }
}

pub fn rename_via_temp(
    src: &Path,
    dst: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut n = 0u32;
    let temp = loop {
        let candidate = parent.join(format!(".slot-rename-{}-{stamp}-{n}", std::process::id()));
        if fs::symlink_metadata(&candidate).is_err() {
            break candidate;
        }
        n += 1;
    };
    rename(src, &temp)?;
    if let Err(e) = rename(&temp, dst) {
        let _ = fs::rename(&temp, src);
        return Err(e);
    }
    Ok(())
}

#[cfg(not(unix))]
pub(super) fn same_inode(_a: &Path, _b: &Path) -> bool {
    false
}

/// Whether two names of the card are one file, which is how a rename that only changes the case
/// is told from a real clash. Off Unix there is no inode to compare: the two are one file when
/// they resolve to the same path. Only the file moves here ask it that way: a game's rename
/// carries its saves and lists along, and off Unix still refuses a name that exists.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        same_inode(a, b)
    }
    #[cfg(not(unix))]
    {
        matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
    }
}

#[cfg(unix)]
pub(super) fn same_inode(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

fn post(req: &mut Request, root: &Path, dir: &[String], measure: Measure) -> Reply {
    let ctype = req.headers.get("content-type").cloned().unwrap_or_default();
    if req
        .headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        return Reply::error(400, "chunked upload not supported");
    }
    if req.query.contains_key("upload") {
        let sent = Upload::new(root, dir, &req.query)
            .and_then(|u| u.receive(root, &req.query, &mut req.body, measure));
        return sent.unwrap_or_else(|r| {
            transfer::drain(&mut req.body);
            refused(r)
        });
    }
    let Some(boundary) = boundary(&ctype) else {
        return Reply::error(400, "multipart upload required");
    };
    let result = upload(root, dir, &mut req.body, &boundary, measure);
    match result {
        Ok(names) if names.is_empty() => Reply::error(400, "no file in upload"),
        Ok(names) => Reply::json(json!({ "ok": true, "files": names })),
        Err(Failure::Refused(r)) => {
            transfer::drain(&mut req.body);
            refused(r)
        }
        Err(Failure::Io) => Reply::error(500, "upload failed"),
    }
}

fn boundary(ctype: &str) -> Option<String> {
    if !ctype.to_ascii_lowercase().starts_with("multipart/") {
        return None;
    }
    let idx = ctype.to_ascii_lowercase().find("boundary=")?;
    let rest = &ctype[idx + "boundary=".len()..];
    let value = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next()?,
        None => rest.split(';').next()?.trim(),
    };
    (!value.is_empty()).then(|| value.to_string())
}

enum Failure {
    Refused(Refused),
    Io,
}

impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Failure {
        Failure::Io
    }
}

struct Parts<'a> {
    body: &'a mut Body,
    buf: Vec<u8>,
}

impl Parts<'_> {
    fn fill(&mut self) -> io::Result<()> {
        let mut chunk = vec![0u8; CHUNK];
        let n = self.body.read(&mut chunk)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    fn find(&self, needle: &[u8]) -> Option<usize> {
        self.buf.windows(needle.len()).position(|w| w == needle)
    }

    fn need(&mut self, n: usize) -> io::Result<()> {
        while self.buf.len() < n {
            self.fill()?;
        }
        Ok(())
    }

    fn until(&mut self, delim: &[u8], mut out: Option<&mut transfer::Receiving>) -> io::Result<()> {
        loop {
            if let Some(i) = self.find(delim) {
                if let Some(f) = out.as_deref_mut() {
                    f.write_all(&self.buf[..i])?;
                }
                self.buf.drain(..i);
                return Ok(());
            }
            let safe = self.buf.len().saturating_sub(delim.len() - 1);
            if let Some(f) = out.as_deref_mut() {
                f.write_all(&self.buf[..safe])?;
            }
            self.buf.drain(..safe);
            self.fill()?;
        }
    }

    fn headers(&mut self) -> io::Result<String> {
        loop {
            if let Some(i) = self.find(b"\r\n\r\n") {
                let text = String::from_utf8_lossy(&self.buf[..i]).into_owned();
                self.buf.drain(..i + 4);
                return Ok(text);
            }
            if self.buf.len() > MAX_HEADERS {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.fill()?;
        }
    }
}

fn filename_of(headers: &str) -> Option<String> {
    let line = headers
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("content-disposition:"))?;
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("filename=\"")? + "filename=\"".len();
    let end = line[idx..].find('"')?;
    let raw = &line[idx..idx + end];
    Some(raw.rsplit(['/', '\\']).next().unwrap_or(raw).to_string())
}

fn upload(
    root: &Path,
    dir: &[String],
    body: &mut Body,
    boundary: &str,
    measure: Measure,
) -> Result<Vec<String>, Failure> {
    let delim = format!("\r\n--{boundary}").into_bytes();
    let mut parts = Parts {
        body,
        buf: b"\r\n".to_vec(),
    };
    let mut written = Vec::new();
    let mut made_dir = false;
    loop {
        parts.until(&delim, None)?;
        parts.buf.drain(..delim.len());
        parts.need(2)?;
        if parts.buf.starts_with(b"--") {
            return Ok(written);
        }
        while parts.find(b"\r\n").is_none() {
            if parts.buf.len() > MAX_HEADERS {
                return Err(io::Error::from(io::ErrorKind::InvalidData).into());
            }
            parts.fill()?;
        }
        let eol = parts.find(b"\r\n").unwrap_or(0);
        parts.buf.drain(..eol + 2);
        let headers = parts.headers()?;
        let Some(name) = filename_of(&headers).filter(|n| !n.is_empty()) else {
            parts.until(&delim, None)?;
            continue;
        };
        card_name(&name).map_err(Failure::Refused)?;
        let mut segs = dir.to_vec();
        segs.push(name.clone());
        let dest = resolve(root, &segs).map_err(Failure::Refused)?;
        ports::refuse_write(root, &dest).map_err(Failure::Refused)?;
        let parent = dest.parent().map(Path::to_path_buf).unwrap_or_default();
        if !made_dir {
            fresh_names(&parent).map_err(Failure::Refused)?;
            fs::create_dir_all(&parent)?;
            made_dir = true;
        }
        let temp = Claim::fresh(root)?;
        let need = parts.body.len() + parts.buf.len() as u64;
        temp.reserve(root, need, measure, RESERVE)
            .map_err(Failure::Refused)?;
        let result = (|| -> io::Result<()> {
            let mut f = temp.create()?;
            parts.until(&delim, Some(&mut f))?;
            f.sync_all()?;
            drop(f);
            transfer::finish(root, temp.path(), &dest, &segs)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(temp.path());
            return Err(match e.kind() {
                _ if overwrite::refusal(&e).is_some() => {
                    Failure::Refused(transfer::write_failed(&e))
                }
                io::ErrorKind::StorageFull | io::ErrorKind::FileTooLarge => {
                    Failure::Refused(transfer::write_failed(&e))
                }
                _ => {
                    eprintln!("slot: upload: {e}");
                    Failure::Io
                }
            });
        }
        written.push(name);
    }
}

#[cfg(test)]
mod game_settings_tests {
    use super::spelled;

    #[test]
    fn a_name_is_taken_as_the_card_spells_it() {
        let names = ["ALPHA.gba", "Alpha.gba", "Beta.gba"].map(String::from);
        assert_eq!(spelled(&names, "Alpha.gba").unwrap(), "Alpha.gba");
        assert_eq!(spelled(&names, "beta.GBA").unwrap(), "Beta.gba");
        assert_eq!(spelled(&names, "Gamma.gba"), None);
    }
}
