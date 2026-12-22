//! Files sent by the page. A file is received in `Cache/uploads` and only takes its name once
//! every byte is there. What was received stays while the server runs, so a cut upload goes on.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde_json::json;

use super::files::fresh_names;
use super::paths::{card_name, resolve, Refused};
use super::space::Measure;
use super::{Body, Reply};

pub const TEMP_DIR: &str = "Cache/uploads";
const CHUNK: usize = 64 * 1024;
const DRAIN: u64 = 1024 * 1024;

/// Temporary files being written right now: never swept, never written twice at once.
static ACTIVE: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn active() -> MutexGuard<'static, Option<HashSet<PathBuf>>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Claim(PathBuf);

impl Claim {
    fn new(temp: &Path) -> Option<Claim> {
        active()
            .get_or_insert_default()
            .insert(temp.to_path_buf())
            .then(|| Claim(temp.to_path_buf()))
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
        &self.0
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(set) = active().as_mut() {
            set.remove(&self.0);
        }
    }
}

fn idle(root: &Path, busy: &HashSet<PathBuf>) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(root.join(TEMP_DIR)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| !busy.contains(&e.path()))
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((e.path(), meta.len()))
        })
        .collect()
}

fn sweep_except(root: &Path, keep: Option<&Path>) {
    let mut guard = active();
    for (path, _) in idle(root, guard.get_or_insert_default()) {
        if keep != Some(path.as_path()) {
            if let Err(e) = fs::remove_file(&path) {
                eprintln!("slot: upload sweep: {}: {e}", path.display());
            }
        }
    }
}

/// Removes what unfinished uploads left behind.
pub fn sweep(root: &Path) {
    sweep_except(root, None);
}

/// What the page may still send: idle leftovers count as free, they go when room is short.
pub(super) fn sendable(root: &Path, measure: Measure) -> u64 {
    let left: u64 = idle(root, active().get_or_insert_default())
        .iter()
        .map(|(_, len)| len)
        .sum();
    measure(root)
        .for_uploads()
        .map_or(0, |free| free.saturating_add(left))
}

/// Refuses `need` more bytes that the card cannot take. `keep` is the upload asking.
pub(super) fn make_room(
    root: &Path,
    need: u64,
    keep: Option<&Path>,
    measure: Measure,
) -> Result<(), Refused> {
    let fits = || measure(root).for_uploads().is_none_or(|free| need <= free);
    if fits() {
        return Ok(());
    }
    sweep_except(root, keep);
    if fits() {
        return Ok(());
    }
    Err(full())
}

fn full() -> Refused {
    Refused::new(507, "not enough space on the card")
}

pub(super) fn write_failed(e: &io::Error) -> Refused {
    eprintln!("slot: upload: {e}");
    match e.kind() {
        io::ErrorKind::StorageFull => full(),
        io::ErrorKind::FileTooLarge => Refused::new(413, "the card cannot store a file this big"),
        _ => Refused::new(500, "the card could not store the file"),
    }
}

/// Gives a complete temporary file its name, over the old file if there is one.
pub(super) fn finish(root: &Path, temp: &Path, dest: &Path, segs: &[String]) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(temp, dest)?;
    slot_store::sync_dir(dest);
    // A label sent over one learned at boot is dated again on its next drawing, even if the
    // session ends without a rescan. Learned dates are keyed by the card path, not `dest`.
    crate::label_cache::forget_sent(root, segs);
    Ok(())
}

pub(super) struct Upload {
    name: String,
    segs: Vec<String>,
    dest: PathBuf,
    temp: PathBuf,
    size: u64,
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
        if dest.is_dir() {
            return Err(Refused::new(400, "a folder with that name exists"));
        }
        if let Some(parent) = dest.parent() {
            fresh_names(parent)?;
        }
        // The same file sent again finds what it left: same place, name, size and date.
        let mut key = DefaultHasher::new();
        (&dest, size, query.get("stamp")).hash(&mut key);
        let temp = root.join(TEMP_DIR).join(format!("{:016x}", key.finish()));
        Ok(Upload {
            name,
            segs,
            dest,
            temp,
            size,
        })
    }

    fn received(&self) -> u64 {
        fs::metadata(&self.temp).map_or(0, |m| m.len())
    }

    /// Before sending: where to start from, or why the card will not take the file.
    /// 409 always means the same thing to the page: ask again in a moment.
    pub(super) fn status(&self, root: &Path, measure: Measure) -> Result<Reply, Refused> {
        let _claim = self.claim()?;
        let received = self.received();
        make_room(
            root,
            self.size.saturating_sub(received),
            Some(&self.temp),
            measure,
        )?;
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
        let _claim = self.claim()?;
        if offset != self.received() {
            return Err(Refused::new(409, "the upload goes on from another point"));
        }
        make_room(root, body.len(), Some(&self.temp), measure)?;
        let dropped = |e: io::Error| {
            let _ = fs::remove_file(&self.temp);
            write_failed(&e)
        };
        let mut file = self.open().map_err(dropped)?;
        let mut chunk = vec![0u8; CHUNK];
        while !body.is_empty() {
            match body.read(&mut chunk) {
                // The link was cut: what arrived is kept for the rest to follow.
                Ok(0) | Err(_) => return Err(Refused::new(400, "upload interrupted")),
                Ok(n) => file.write_all(&chunk[..n]).map_err(dropped)?,
            }
        }
        file.sync_all().map_err(dropped)?;
        drop(file);
        if self.received() != self.size {
            return Err(dropped(io::Error::other("size on the card differs")));
        }
        finish(root, &self.temp, &self.dest, &self.segs).map_err(dropped)?;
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
/// The page asks for the status of a big one, and reads the refusal there.
pub(super) fn drain(body: &mut Body) {
    let _ = io::copy(&mut body.take(DRAIN), &mut io::sink());
}
