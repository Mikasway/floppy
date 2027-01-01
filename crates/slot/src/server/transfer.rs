//! Files sent by the page. A file is received in `Cache/uploads` and only takes its name once
//! every byte is there. What was received stays while the server runs, so a cut upload goes on.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::json;

use super::files::fresh_names;
use super::overwrite;
use super::paths::{card_name, resolve, Refused};
use super::ports;
use super::reserved;
use super::space::{Measure, Space, RESERVE};
use super::{Body, Reply};

pub const TEMP_DIR: &str = "Cache/uploads";
const CHUNK: usize = 64 * 1024;
const DRAIN: u64 = 1024 * 1024;
/// Far past what the page sends for a game, so that its answer always comes.
const DRAIN_WHOLE: u64 = 64 * 1024 * 1024;
const DRAIN_TIME: Duration = Duration::from_secs(60);

struct Table {
    /// Temporary files in use, with the bytes still to come: never swept, never written twice.
    busy: HashMap<PathBuf, Arc<AtomicU64>>,
    /// How the last send of a temporary file ended, for a page that lost the answer.
    ended: HashMap<PathBuf, Result<(), Refused>>,
}

static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(|| {
    Mutex::new(Table {
        busy: HashMap::new(),
        ended: HashMap::new(),
    })
});

fn table() -> MutexGuard<'static, Table> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Claim {
    path: PathBuf,
    left: Arc<AtomicU64>,
}

impl Claim {
    fn new(temp: &Path) -> Option<Claim> {
        let mut table = table();
        if table.busy.contains_key(temp) {
            return None;
        }
        let left = Arc::new(AtomicU64::new(0));
        table.busy.insert(temp.to_path_buf(), left.clone());
        Some(Claim {
            path: temp.to_path_buf(),
            left,
        })
    }

    /// A temporary file of its own, for an upload that is not resumed.
    pub(super) fn fresh(root: &Path) -> io::Result<Claim> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = root.join(TEMP_DIR);
        fs::create_dir_all(&dir)?;
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        Claim::new(&dir.join(format!("once-{n}"))).ok_or(io::ErrorKind::AlreadyExists.into())
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    fn check_room(&self, root: &Path, need: u64, measure: Measure) -> Result<(), Refused> {
        make_room(&table(), root, need, Some(&self.path), measure, RESERVE)
    }

    /// Checks the room and keeps it from the other uploads, in one step. `keep` stays free.
    pub(super) fn reserve(
        &self,
        root: &Path,
        need: u64,
        measure: Measure,
        keep: u64,
    ) -> Result<(), Refused> {
        let table = table();
        make_room(&table, root, need, Some(&self.path), measure, keep)?;
        self.left.store(need, Ordering::Relaxed);
        Ok(())
    }

    pub(super) fn create(&self) -> io::Result<Receiving<'_>> {
        Ok(Receiving {
            file: File::create(&self.path)?,
            claim: self,
        })
    }

    fn wrote(&self, n: u64) {
        self.left.fetch_sub(n, Ordering::Relaxed);
    }
}

/// A file being written, whose bytes leave the room kept for it.
pub(super) struct Receiving<'a> {
    file: File,
    claim: &'a Claim,
}

impl Receiving<'_> {
    pub(super) fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.claim.wrote(bytes.len() as u64);
        Ok(())
    }

    pub(super) fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all()
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        table().busy.remove(&self.path);
    }
}

fn idle(root: &Path, table: &Table) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(root.join(TEMP_DIR)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| !table.busy.contains_key(&e.path()))
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((e.path(), meta.len()))
        })
        .collect()
}

fn remove_idle(root: &Path, table: &Table) {
    for (path, _) in idle(root, table) {
        if let Err(e) = fs::remove_file(&path) {
            eprintln!("slot: upload sweep: {}: {e}", path.display());
        }
    }
}

/// Removes what unfinished uploads left behind.
pub fn sweep(root: &Path) {
    let mut table = table();
    remove_idle(root, &table);
    let dir = root.join(TEMP_DIR);
    table.ended.retain(|temp, _| !temp.starts_with(&dir));
}

/// Room left once the other uploads under way are complete. `None`: the card could not be read.
fn room(root: &Path, table: &Table, asking: Option<&Path>, space: Space, keep: u64) -> Option<u64> {
    let coming: u64 = table
        .busy
        .iter()
        .filter(|(path, _)| path.starts_with(root) && Some(path.as_path()) != asking)
        .map(|(_, left)| left.load(Ordering::Relaxed))
        .sum();
    Some(space.without(keep)?.saturating_sub(coming))
}

fn idle_bytes(root: &Path, table: &Table) -> u64 {
    idle(root, table).iter().map(|(_, len)| len).sum()
}

/// What the page may still send: idle leftovers count as free, they go when room is short.
pub(super) fn sendable(root: &Path, space: Space) -> u64 {
    let table = table();
    let swept = Space {
        free: space.free.saturating_add(idle_bytes(root, &table)),
        ..space
    };
    room(root, &table, None, swept, RESERVE).unwrap_or(0)
}

/// Refuses `need` more bytes that the card cannot take. Leftovers are only given up when that
/// is enough. `asking` is the upload that needs the room.
fn make_room(
    table: &Table,
    root: &Path,
    need: u64,
    asking: Option<&Path>,
    measure: Measure,
    keep: u64,
) -> Result<(), Refused> {
    let space = measure(root);
    let Some(free) = room(root, table, asking, space, keep) else {
        return Ok(());
    };
    if need <= free {
        return Ok(());
    }
    let swept = Space {
        free: space.free.saturating_add(idle_bytes(root, table)),
        ..space
    };
    if room(root, table, asking, swept, keep).is_some_and(|free| need > free) {
        return Err(full());
    }
    remove_idle(root, table);
    match room(root, table, asking, measure(root), keep) {
        Some(free) if need > free => Err(full()),
        _ => Ok(()),
    }
}

/// Answered as "ask again": the page may only have lost the link for a moment.
pub(super) fn interrupted() -> Refused {
    Refused::new(409, "upload interrupted")
}

fn too_big() -> Refused {
    Refused::new(413, "the card cannot store a file this big")
}

fn full() -> Refused {
    Refused::new(507, "not enough space on the card")
}

pub(super) fn write_failed(e: &io::Error) -> Refused {
    eprintln!("slot: upload: {e}");
    if let Some(refused) = overwrite::refusal(e) {
        return refused;
    }
    match e.kind() {
        io::ErrorKind::StorageFull => full(),
        io::ErrorKind::FileTooLarge => too_big(),
        io::ErrorKind::ReadOnlyFilesystem => Refused::new(500, "the card is read-only"),
        _ => Refused::new(500, "the card could not store the file"),
    }
}

/// Gives a complete temporary file its name, over the old file if there is one: a save or a
/// state is copied first.
pub(super) fn finish(root: &Path, temp: &Path, dest: &Path, segs: &[String]) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    overwrite::with_copy(root, temp, dest, || {
        fs::rename(temp, dest)?;
        slot_store::sync_dir(dest);
        Ok(())
    })?;
    // A label sent over one learned at boot is dated again on its next drawing, even if the
    // session ends without a rescan. Learned dates are keyed by the card path, not `dest`.
    crate::label_cache::forget_sent(root, segs);
    Ok(())
}

/// Takes a file sent whole in one request, as the page of a game does. It may use the room that
/// big uploads leave: that room is there for saves.
pub(super) fn receive_whole(
    root: &Path,
    segs: &[String],
    body: &mut Body,
    measure: Measure,
) -> Result<PathBuf, Refused> {
    let dest = resolve(root, segs)?;
    ports::refuse_write(root, &dest)?;
    receive_then(root, body, measure, 0, |temp| finish(root, temp, &dest, segs))?;
    Ok(dest)
}

/// Receives a whole file aside, then has `put` give it its place. `keep` bytes stay free.
pub(super) fn receive_then(
    root: &Path,
    body: &mut Body,
    measure: Measure,
    keep: u64,
    put: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), Refused> {
    let size = body.len();
    if measure(root).largest.is_some_and(|max| size > max) {
        return Err(too_big());
    }
    let claim = Claim::fresh(root).map_err(|e| write_failed(&e))?;
    claim.reserve(root, size, measure, keep)?;
    let result = write_whole(&claim, size, body)
        .and_then(|()| put(claim.path()).map_err(|e| write_failed(&e)));
    if result.is_err() {
        let _ = fs::remove_file(claim.path());
    }
    result
}

fn write_whole(claim: &Claim, size: u64, body: &mut Body) -> Result<(), Refused> {
    let mut file = claim.create().map_err(|e| write_failed(&e))?;
    let mut chunk = vec![0u8; CHUNK];
    while !body.is_empty() {
        let n = match body.read(&mut chunk) {
            Ok(0) => return Err(interrupted()),
            Err(e) => {
                eprintln!("slot: upload cut: {e}");
                return Err(interrupted());
            }
            Ok(n) => n,
        };
        file.write_all(&chunk[..n]).map_err(|e| write_failed(&e))?;
    }
    file.sync_all().map_err(|e| write_failed(&e))?;
    drop(file);
    match fs::metadata(claim.path()) {
        Ok(m) if m.len() == size => Ok(()),
        Ok(_) => Err(write_failed(&io::Error::other("size on the card differs"))),
        Err(e) => Err(write_failed(&e)),
    }
}

/// A file sent without its size would pass for an empty one, and replace the old file.
pub(super) fn sized(headers: &HashMap<String, String>) -> Result<(), Refused> {
    if headers.contains_key("content-length") && !headers.contains_key("transfer-encoding") {
        Ok(())
    } else {
        Err(Refused::new(400, "the size of the file is required"))
    }
}

pub(super) struct Upload {
    name: String,
    segs: Vec<String>,
    dest: PathBuf,
    temp: PathBuf,
    size: u64,
    retry: bool,
}

fn number(query: &HashMap<String, String>, key: &str) -> Result<u64, Refused> {
    query
        .get(key)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| Refused::new(400, format!("{key} param required")))
}

impl Upload {
    pub(super) fn new(
        root: &Path,
        dir: &[String],
        query: &HashMap<String, String>,
    ) -> Result<Upload, Refused> {
        let name = query.get("name").cloned().unwrap_or_default();
        card_name(&name)?;
        let size = number(query, "size")?;
        let mut segs = dir.to_vec();
        segs.push(name.clone());
        let dest = resolve(root, &segs)?;
        ports::refuse_write(root, &dest)?;
        reserved::refuse(root, &dest)?;
        if dest.is_dir() {
            return Err(Refused::new(400, "a folder with that name exists"));
        }
        if let Some(parent) = dest.parent() {
            fresh_names(parent)?;
        }
        // The same file sent again finds what it left: same place, name,
        // size and stamp, which holds a digest of its content.
        let mut key = DefaultHasher::new();
        (&dest, size, query.get("stamp")).hash(&mut key);
        let temp = root.join(TEMP_DIR).join(format!("{:016x}", key.finish()));
        Ok(Upload {
            name,
            segs,
            dest,
            temp,
            size,
            retry: query.contains_key("retry"),
        })
    }

    fn received(&self) -> u64 {
        fs::metadata(&self.temp).map_or(0, |m| m.len())
    }

    /// Before sending: where to start from, or why the card will not take the file.
    /// 409 always means the same thing to the page: ask again in a moment.
    pub(super) fn status(&self, root: &Path, measure: Measure) -> Result<Reply, Refused> {
        let claim = self.claim()?;
        // A cut can hide how the last send ended: the page that asks again is told.
        let ended = table().ended.remove(&self.temp);
        if self.retry {
            match ended {
                Some(Err(refusal)) => return Err(refusal),
                Some(Ok(())) if fs::metadata(&self.dest).is_ok_and(|m| m.len() == self.size) => {
                    table().ended.insert(self.temp.clone(), Ok(()));
                    return Ok(Reply::json(json!({ "received": self.size, "done": true })));
                }
                _ => {}
            }
        }
        if measure(root).largest.is_some_and(|max| self.size > max) {
            return Err(too_big());
        }
        let received = self.received();
        claim.check_room(root, self.size.saturating_sub(received), measure)?;
        Ok(Reply::json(json!({ "received": received })))
    }

    fn claim(&self) -> Result<Claim, Refused> {
        Claim::new(&self.temp).ok_or_else(|| Refused::new(409, "this file is already being sent"))
    }

    /// Takes the rest of the file, from `offset` to its end.
    pub(super) fn receive(
        &self,
        root: &Path,
        query: &HashMap<String, String>,
        body: &mut Body,
        measure: Measure,
    ) -> Result<Reply, Refused> {
        let offset = number(query, "offset")?;
        if offset.checked_add(body.len()) != Some(self.size) {
            return Err(Refused::new(400, "the size sent is not the size announced"));
        }
        let claim = self.claim()?;
        if offset != self.received() {
            return Err(Refused::new(409, "the upload goes on from another point"));
        }
        claim.reserve(root, body.len(), measure, RESERVE)?;
        let dropped = |e: io::Error| {
            let _ = fs::remove_file(&self.temp);
            let refusal = write_failed(&e);
            let kept = Err(refusal.clone());
            table().ended.insert(self.temp.clone(), kept);
            refusal
        };
        let mut file = self.open().map_err(dropped)?;
        let mut chunk = vec![0u8; CHUNK];
        while !body.is_empty() {
            match body.read(&mut chunk) {
                // The link was cut: what arrived is kept for the rest to follow.
                Ok(0) => return Err(interrupted()),
                Err(e) => {
                    eprintln!("slot: upload cut: {e}");
                    return Err(interrupted());
                }
                Ok(n) => {
                    file.write_all(&chunk[..n]).map_err(dropped)?;
                    claim.wrote(n as u64);
                }
            }
        }
        file.sync_all().map_err(dropped)?;
        drop(file);
        if self.received() != self.size {
            return Err(dropped(io::Error::other("size on the card differs")));
        }
        finish(root, &self.temp, &self.dest, &self.segs).map_err(dropped)?;
        table().ended.insert(self.temp.clone(), Ok(()));
        Ok(Reply::json(json!({ "ok": true, "files": [self.name] })))
    }

    fn open(&self) -> io::Result<File> {
        if let Some(dir) = self.temp.parent() {
            fs::create_dir_all(dir)?;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.temp)
    }
}

/// Reads a little of a refused body, so that a small one gets its answer instead of a reset.
/// The page never sees the answer to a big one: its next status call gives it the refusal.
pub(super) fn drain(body: &mut Body) {
    body.drain(DRAIN, DRAIN_TIME);
}

/// Reads a refused body to its end: the page reads this answer, and only this one. One that is
/// too long, or too slow, is cut.
pub(super) fn drain_whole(body: &mut Body) {
    body.drain(DRAIN_WHOLE, DRAIN_TIME);
}
