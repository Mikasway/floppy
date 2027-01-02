//! One-way copies. The menu only polls a worker mailbox. Gamebit can request a copy but
//! the console starts it only once it is on the shelf with an existing Wi-Fi connection.
mod dav;
#[cfg(test)]
mod flow_tests;
mod retry;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::sync::files::{day, sha, MAX_FILE};
pub(crate) use dav::Fault;
use dav::{Dav, Settings};

pub(crate) const SETTINGS: &str = "nas.conf";
const BOOK: &str = "nas-copy.json";
const MAX_BOOK: u64 = 4 << 20;
/// The longest card path that is copied, in bytes.
const MAX_PATH: usize = 400;
/// As many files as the book holds, were every path the longest.
const MAX_ENTRIES: usize = 8192;
const MAX_TOTAL: u64 = 512 << 20;
const MAX_RUNTIME: Duration = Duration::from_secs(8 * 60);
static EDIT: Mutex<()> = Mutex::new(());
static ASK: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The cards whose copy is under way: their book says "interrupted" until the end, for a cut.
static RUNNING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
/// How long a failed request waits for word that the Wi-Fi went: it is asked every 3 s.
const WIFI_WORD: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 4 });
static CARD_ERROR: Mutex<Option<PathBuf>> = Mutex::new(None);
static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Default)]
struct Book {
    target: String,
    attempted: String,
    last_good: String,
    error: Option<Fault>,
    /// Stopped by a game, the lid or the Wi-Fi: the shelf goes on with it.
    paused: bool,
    /// Files the last copy had to leave behind.
    missing: usize,
    /// Files have left since `last_good`.
    sent: bool,
    /// When a failed copy is tried again, 0 when nothing waits, and the failures in a row.
    retry: u64,
    failures: u32,
    hashes: BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct Status {
    address: Option<String>,
    last_good: String,
    error: Option<Fault>,
    paused: bool,
    missing: usize,
    pending: bool,
    retry: u64,
}

impl Status {
    pub fn json(&self) -> Value {
        json!({
            "address": self.address, "lastGood": self.last_good,
            "error": self.error.map(Fault::code), "pending": self.pending,
            "paused": self.paused, "missing": self.missing,
        })
    }

    pub fn console(&self) -> String {
        if let Some(error) = self.error {
            slot_ui::i18n::tr(match error {
                Fault::Address => "Check NAS address",
                Fault::Credentials => "Check NAS login",
                Fault::Full => "NAS is full",
                Fault::Unreachable => "NAS unreachable",
                Fault::Refused => "NAS refused the copy",
                Fault::ReadOnly => "No write access on the NAS",
                Fault::Store => "File refused by the NAS. Is it full?",
                Fault::Card => "Card read or write failed",
                Fault::Limit => "NAS copy limit reached",
                Fault::Interrupted => "NAS copy interrupted",
            })
            .into_owned()
        } else if self.address.is_none() {
            slot_ui::i18n::tr("Set it up in Gamebit").into_owned()
        } else if self.paused {
            slot_ui::i18n::tr("Paused. It goes on from the shelf.").into_owned()
        } else if self.missing > 0 {
            slot_ui::i18n::tr(&format!("Partial copy. Files left out: {}", self.missing))
                .into_owned()
        } else if self.last_good.is_empty() {
            slot_ui::i18n::tr("Waiting for first copy").into_owned()
        } else {
            slot_ui::i18n::tr(&format!("Last copy: {}", self.last_good)).into_owned()
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn config(root: &Path) -> Result<PathBuf, Fault> {
    let dir = root.join("Config");
    if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        return Err(Fault::Card);
    }
    Ok(dir)
}

fn load(dir: &Path, name: &str, max: u64) -> Option<Value> {
    let bytes = read_plain(dir, Path::new(name), max).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write(dir: &Path, name: &str, value: &Value) -> Result<(), Fault> {
    let path = dir.join(name);
    let bytes = serde_json::to_vec(value).map_err(|_| Fault::Card)?;
    slot_store::atomic_write(&path, &bytes).map_err(|_| Fault::Card)
}

fn save_settings(dir: &Path, candidate: &Settings) -> Result<(), Fault> {
    let path = dir.join(SETTINGS);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = dir.join(format!(".{SETTINGS}.{}.{stamp}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let bytes = serde_json::to_vec(&candidate.json()).map_err(|_| Fault::Card)?;
    let mut file = options.open(&temp).map_err(|_| Fault::Card)?;
    let written = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.and_then(|_| fs::rename(&temp, &path)).is_err() {
        let _ = fs::remove_file(&temp);
        return Err(Fault::Card);
    }
    slot_store::sync_dir(&path);
    Ok(())
}

fn settings(dir: &Path) -> Option<Settings> {
    Settings::parse(&load(dir, SETTINGS, 4096)?).ok()
}

fn target(settings: &Settings) -> String {
    sha(format!(
        "{}\0{}",
        settings.address.trim_end_matches('/'),
        settings.username
    )
    .as_bytes())
}

fn book(dir: &Path, settings: &Settings) -> Book {
    let target = target(settings);
    let Some(value) = load(dir, BOOK, MAX_BOOK).filter(|v| v["target"].as_str() == Some(&target))
    else {
        return Book {
            target,
            ..Book::default()
        };
    };
    let date = |key: &str| {
        value[key]
            .as_str()
            .filter(|s| crate::sync::files::day_start(s).is_some())
            .unwrap_or_default()
            .to_owned()
    };
    Book {
        target,
        attempted: date("attempted"),
        last_good: date("lastGood"),
        error: value["error"].as_str().and_then(Fault::from_code),
        paused: value["paused"] == true,
        missing: value["missing"].as_u64().unwrap_or_default() as usize,
        sent: value["sent"] == true,
        retry: value["retry"].as_u64().unwrap_or_default(),
        failures: value["failures"].as_u64().unwrap_or_default().min(99) as u32,
        hashes: value["hashes"]
            .as_object()
            .into_iter()
            .flatten()
            .take(MAX_ENTRIES)
            .filter_map(|(name, hash)| Some((name.clone(), hash.as_str()?.to_owned())))
            .collect(),
    }
}

pub(crate) fn status(root: &Path) -> Status {
    let Ok(dir) = config(root) else {
        return Status::default();
    };
    let Some(settings) = settings(&dir) else {
        return Status::default();
    };
    let book = book(&dir, &settings);
    Status {
        address: Some(settings.address),
        last_good: book.last_good,
        error: if lock(&CARD_ERROR).as_deref() == Some(root) {
            Some(Fault::Card)
        } else if lock(&RUNNING).contains(root) {
            None
        } else {
            book.error
        },
        paused: book.paused,
        missing: book.missing,
        pending: lock(&ASK).as_deref() == Some(root),
        retry: book.retry,
    }
}

pub(crate) fn connect(root: &Path, bytes: &[u8]) -> Result<(), Fault> {
    let candidate = Settings::parse(&serde_json::from_slice(bytes).map_err(|_| Fault::Address)?)?;
    Dav::new(&candidate).probe()?;
    let _edit = lock(&EDIT);
    let dir = config(root)?;
    save_settings(&dir, &candidate)?;
    REVISION.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

pub(crate) fn remove(root: &Path) -> Result<(), Fault> {
    let _edit = lock(&EDIT);
    let dir = config(root)?;
    match fs::remove_file(dir.join(SETTINGS)) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(Fault::Card),
    }
    REVISION.fetch_add(1, Ordering::Relaxed);
    let mut pending = lock(&ASK);
    if pending.as_deref() == Some(root) {
        *pending = None;
    }
    Ok(())
}

pub(crate) fn request(root: &Path) -> Result<(), Fault> {
    if settings(&config(root)?).is_none() {
        return Err(Fault::Address);
    }
    *lock(&ASK) = Some(root.to_path_buf());
    Ok(())
}

#[derive(Default)]
pub(crate) struct Scheduler {
    attempted: Option<u64>,
    wake: Option<u64>,
    revision: Option<u64>,
    task: Option<Receiver<Status>>,
    stop: Option<Arc<AtomicBool>>,
    pub status: Status,
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Scheduler {
    fn cancel(&self) {
        if let Some(stop) = &self.stop {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn tick(&mut self, root: Option<&Path>, enabled: bool) {
        if !enabled {
            self.cancel();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Some(task) = &self.task {
            match task.try_recv() {
                Ok(view) => {
                    self.wake = retry::wake(view.retry, now);
                    self.status = view;
                }
                Err(mpsc::TryRecvError::Disconnected) => {}
                Err(mpsc::TryRecvError::Empty) => return,
            }
            self.task = None;
            if self
                .stop
                .take()
                .is_some_and(|stop| stop.load(Ordering::Relaxed))
            {
                self.attempted = None;
            }
        }
        let today = now / 86_400;
        let revision = REVISION.load(Ordering::Relaxed);
        let refresh = self.revision != Some(revision);
        let Some(root) = root.map(Path::to_path_buf) else {
            return;
        };
        let request = enabled && {
            let mut pending = lock(&ASK);
            (pending.as_deref() == Some(&root))
                .then(|| pending.take())
                .is_some()
        };
        let again = self.wake.is_some_and(|at| !retry::waiting(at, now));
        let copy = enabled && (request || refresh || again || self.attempted != Some(today));
        if !copy && !refresh {
            return;
        }
        let (send, receive) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let started = std::thread::Builder::new()
            .name("nas-copy".into())
            .spawn(move || {
                if copy {
                    run(&root, request, &cancelled);
                }
                let _ = send.send(status(&root));
            });
        if started.is_ok() {
            self.revision = Some(revision);
            self.attempted = copy.then_some(today);
            self.wake = None;
            self.stop = Some(stop);
            self.task = Some(receive);
        }
    }
}

fn run(root: &Path, requested: bool, stop: &AtomicBool) {
    let Ok(dir) = config(root) else {
        return;
    };
    let Some(settings) = settings(&dir) else {
        return;
    };
    let mut book = book(&dir, &settings);
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let today = day(epoch.as_secs());
    let waits = retry::waiting(book.retry, epoch.as_secs());
    if !requested && (book.attempted == today || waits) {
        return;
    }
    let revision = REVISION.load(Ordering::Relaxed);
    let cancelled = || stop.load(Ordering::Relaxed) || REVISION.load(Ordering::Relaxed) != revision;
    if cancelled() {
        if requested && REVISION.load(Ordering::Relaxed) == revision {
            let _ = request(root);
        }
        return;
    }
    // A restart after a cut must not start another automatic upload on the same day.
    book.attempted = today.clone();
    book.error = Some(Fault::Interrupted);
    book.paused = false;
    book.retry = 0;
    if !store_book(root, &dir, &book, &settings) {
        return;
    }
    lock(&RUNNING).insert(root.to_path_buf());
    let result = copy(root, &settings, &mut book, &today, epoch.as_nanos(), &cancelled);
    if result == Err(Fault::Unreachable) {
        let failed = Instant::now();
        while !cancelled() && failed.elapsed() < WIFI_WORD {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    book.error = result.err();
    if result.is_err() && cancelled() {
        // Nothing went wrong: the day keeps its attempt, and what has left is known.
        book.attempted.clear();
        book.error = None;
        book.paused = true;
    } else if result.is_err() {
        // Not the copy of the day: the shelf tries again, later each time.
        book.attempted.clear();
        book.failures = book.failures.saturating_add(1);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        book.retry = retry::at(now.as_secs(), book.failures);
    } else {
        book.failures = 0;
        if book.missing == 0 && book.sent {
            book.last_good = today;
            book.sent = false;
        }
    }
    store_book(root, &dir, &book, &settings);
    lock(&RUNNING).remove(root);
}

fn store_book(root: &Path, dir: &Path, book: &Book, settings: &Settings) -> bool {
    let _edit = lock(&EDIT);
    if !self::settings(dir)
        .is_some_and(|s| target(&s) == book.target && s.password == settings.password)
    {
        return false;
    }
    let result = write(
        dir,
        BOOK,
        &json!({
            "target": book.target, "attempted": book.attempted, "lastGood": book.last_good,
            "error": book.error.map(Fault::code), "paused": book.paused,
            "missing": book.missing, "sent": book.sent,
            "retry": book.retry, "failures": book.failures, "hashes": book.hashes,
        }),
    );
    *lock(&CARD_ERROR) = result.as_ref().err().map(|_| root.to_path_buf());
    result.is_ok()
}

/// Sends what changed. A file that cannot go is counted in `book.missing`, and the others leave.
fn copy(
    root: &Path,
    settings: &Settings,
    book: &mut Book,
    today: &str,
    nonce: u128,
    stop: &impl Fn() -> bool,
) -> Result<(), Fault> {
    let deadline = Instant::now() + MAX_RUNTIME;
    let mut files = Vec::new();
    let mut missing = 0;
    collect(root, "Saves", &mut files, &mut missing, deadline, stop)?;
    collect(root, "States", &mut files, &mut missing, deadline, stop)?;
    files.sort_unstable();
    missing += files.len().saturating_sub(MAX_ENTRIES);
    files.truncate(MAX_ENTRIES);
    let hashes = &mut book.hashes;
    hashes.retain(|name, _| files.binary_search(name).is_ok());
    let server = Dav::new(settings);
    let base = format!("Floppy/{today}/{nonce}");
    let mut folders = HashSet::new();
    let mut total = 0;
    for name in files {
        if stop() || Instant::now() >= deadline {
            return Err(Fault::Limit);
        }
        let Ok(bytes) = read_plain(root, Path::new(&name), MAX_FILE) else {
            missing += 1;
            continue;
        };
        let hash = sha(&bytes);
        if hashes.get(&name) != Some(&hash) {
            total += bytes.len() as u64;
            if total > MAX_TOTAL {
                return Err(Fault::Limit);
            }
            let mut path = base.clone();
            for component in name.split('/') {
                path.push('/');
                path.push_str(&crate::art::covers::encode(component));
            }
            let (parents, _) = path.rsplit_once('/').ok_or(Fault::Card)?;
            for (end, _) in parents
                .match_indices('/')
                .chain(std::iter::once((parents.len(), "")))
            {
                if stop() || Instant::now() >= deadline {
                    return Err(Fault::Limit);
                }
                let folder = &parents[..end];
                if folders.insert(folder.to_owned()) {
                    server.mkdir(folder, folder != base, stop)?;
                }
            }
            if stop() || Instant::now() >= deadline {
                return Err(Fault::Limit);
            }
            let sent = server.upload(
                &format!("{parents}/.{}.part", sha(name.as_bytes())),
                &path,
                bytes,
                deadline.saturating_duration_since(Instant::now()),
                stop,
            );
            if matches!(sent, Err(Fault::Unreachable | Fault::Store)) && Instant::now() >= deadline {
                return Err(Fault::Limit);
            }
            sent?;
            book.sent = true;
        }
        hashes.insert(name, hash);
    }
    book.missing = missing;
    Ok(())
}

fn collect(
    root: &Path,
    name: &str,
    out: &mut Vec<String>,
    missing: &mut usize,
    deadline: Instant,
    stop: &impl Fn() -> bool,
) -> Result<(), Fault> {
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound && matches!(name, "Saves" | "States") => {
            return Ok(())
        }
        Err(_) => {
            *missing += 1;
            return Ok(());
        }
    }
    // On the device, enumerate the directory we opened with O_NOFOLLOW. Its card
    // path could have been replaced between checking it and beginning the walk.
    #[cfg(target_os = "linux")]
    let directory = {
        use std::os::fd::AsRawFd;
        let folder = open_plain(root, Path::new(name))
            .and_then(|fd| Ok(fd.metadata()?.is_dir().then_some(fd)));
        let Ok(Some(fd)) = folder else {
            *missing += 1;
            return Ok(());
        };
        fs::read_dir(format!("/proc/self/fd/{}", fd.as_raw_fd()))
    };
    #[cfg(not(target_os = "linux"))]
    let directory = fs::read_dir(path);
    let Ok(directory) = directory else {
        *missing += 1;
        return Ok(());
    };
    for entry in directory {
        if Instant::now() >= deadline || stop() {
            return Err(Fault::Limit);
        }
        let Ok(entry) = entry else {
            *missing += 1;
            continue;
        };
        let Ok(component) = entry.file_name().into_string() else {
            continue;
        };
        if component.starts_with('.') {
            continue;
        }
        // Could be the short name of a folder that stays, `RETROA~1`. Further down, `~` is only
        // part of a game's name: "Bare Knuckle ~ Streets of Rage".
        let barred = component.contains(['\\', ':']);
        if name == "Saves" && (barred || component.contains('~')) {
            continue;
        }
        if name == "Saves" && component.eq_ignore_ascii_case("RetroAchievements") {
            continue;
        }
        let child = format!("{name}/{component}");
        let Ok(kind) = entry.file_type() else {
            *missing += 1;
            continue;
        };
        let wanted = kind.is_dir()
            || kind.is_file() && (crate::server::bag_save_path(&child) || state_file(&child));
        if !wanted {
            continue;
        }
        if barred || child.len() > MAX_PATH {
            *missing += 1;
        } else if kind.is_dir() {
            collect(root, &child, out, missing, deadline, stop)?;
        } else {
            out.push(child);
        }
    }
    Ok(())
}

fn state_file(name: &str) -> bool {
    let path: Vec<_> = name.split('/').collect();
    let ["States", console, core, game, file] = path[..] else {
        return false;
    };
    let Some(platform) = slot_store::Platform::ALL
        .into_iter()
        .find(|p| p.dir_name() == console)
    else {
        return false;
    };
    if crate::server::card_name(game).is_err()
        || !slot_store::Core::ALL
            .into_iter()
            .any(|c| c.as_str() == core && c.runs(platform))
    {
        return false;
    }
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    if matches!(stem, "resume" | "resume-before" | "resume-refused") {
        return ext == "state";
    }
    let stamp = stem
        .strip_prefix("before-load_")
        .or_else(|| stem.strip_prefix("session-start_"))
        .unwrap_or(stem);
    slot_store::is_stamp(stamp) && matches!(ext, "state" | "png" | "keep")
}

fn read_plain(root: &Path, rel: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = open_plain(root, rel)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::Error::other("not a bounded plain file"));
    }
    let before = meta.modified()?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&file).take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != meta.len() || file.metadata()?.modified()? != before {
        return Err(io::Error::other("file changed while reading"));
    }
    Ok(bytes)
}

#[cfg(unix)]
fn open_plain(root: &Path, rel: &Path) -> io::Result<fs::File> {
    use std::{
        ffi::CString,
        os::fd::{AsRawFd, FromRawFd},
        os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    };
    let mut fd = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(root)?;
    let mut parts = rel.components().peekable();
    while let Some(std::path::Component::Normal(part)) = parts.next() {
        let part = CString::new(part.as_bytes())?;
        let flags = libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if parts.peek().is_some() {
                libc::O_DIRECTORY
            } else {
                0
            };
        // Open relative to the already checked directory, without following a swapped symlink.
        let open = unsafe { libc::openat(fd.as_raw_fd(), part.as_ptr(), flags) };
        if open < 0 {
            return Err(io::Error::last_os_error());
        }
        fd = unsafe { fs::File::from_raw_fd(open) };
    }
    Ok(fd)
}

#[cfg(not(unix))]
fn open_plain(root: &Path, rel: &Path) -> io::Result<fs::File> {
    let mut full = root.to_path_buf();
    for component in rel.iter() {
        full.push(component);
        if fs::symlink_metadata(&full)?.file_type().is_symlink() {
            return Err(io::Error::other("link is not a save"));
        }
    }
    slot_store::plain_file::open(&full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{route, Body, Reply, Request};

    #[test]
    fn only_save_files_enter_the_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in [
            "Saves/GB/one.sav",
            "Saves/GB/one.state",
            "Saves/GB/changing.part",
            "Saves/RetroAchievements/account/auth.json",
            "Saves/PSP/SYSTEM/token",
            "Saves/PSP/SAVEDATA/game/data.bin",
            "States/GBA/mgba/one/resume.state",
            "States/GBA/mgba/one/2026-12-30_10-20-30.state",
            "States/GBA/mgba/one/token.json",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"example").unwrap();
        }
        let mut files = Vec::new();
        collect(
            root,
            "Saves",
            &mut files,
            &mut 0,
            Instant::now() + Duration::from_secs(2),
            &|| false,
        )
        .unwrap();
        collect(
            root,
            "States",
            &mut files,
            &mut 0,
            Instant::now() + Duration::from_secs(2),
            &|| false,
        )
        .unwrap();
        files.sort();
        assert_eq!(
            files,
            [
                "Saves/GB/one.sav",
                "Saves/GB/one.state",
                "Saves/PSP/SAVEDATA/game/data.bin",
                "States/GBA/mgba/one/2026-12-30_10-20-30.state",
                "States/GBA/mgba/one/resume.state",
            ]
        );
    }

    #[test]
    fn unchanged_saves_do_not_need_a_request_or_count_as_a_new_copy() {
        let dir = tempfile::tempdir().unwrap();
        let name = "Saves/GB/game.sav";
        fs::create_dir_all(dir.path().join("Saves/GB")).unwrap();
        fs::write(dir.path().join(name), b"already copied").unwrap();
        let mut book = Book {
            hashes: BTreeMap::from([(name.into(), sha(b"already copied"))]),
            ..Book::default()
        };
        let settings = Settings {
            address: "invalid URL".into(),
            username: String::new(),
            password: String::new(),
        };
        assert_eq!(
            copy(dir.path(), &settings, &mut book, "2026-12-30", 1, &|| false),
            Ok(())
        );
        assert!(!book.sent);
        assert_eq!(book.hashes.get(name), Some(&sha(b"already copied")));
    }

    #[cfg(unix)]
    #[test]
    fn neither_linked_files_nor_linked_folders_are_read() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Saves/GB")).unwrap();
        fs::write(root.join("private"), b"keep on card").unwrap();
        symlink(root.join("private"), root.join("Saves/GB/link.sav")).unwrap();
        symlink(root, root.join("Saves/linked-system")).unwrap();
        assert!(read_plain(root, Path::new("Saves/GB/link.sav"), 1024).is_err());
        assert!(read_plain(root, Path::new("Saves/linked-system/private"), 1024).is_err());
    }

    #[test]
    fn the_api_never_returns_the_login_and_refuses_a_child() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Config")).unwrap();
        let mut state = slot_store::SlotState::default();
        slot_store::write_slot_state(root, &state).unwrap();
        save_settings(
            &root.join("Config"),
            &Settings {
                address: "https://nas.example/dav".into(),
                username: "test-login".into(),
                password: "fake-secret".into(),
            },
        )
        .unwrap();
        let get = || Request {
            method: "GET".into(),
            path: vec!["api".into(), "nas".into()],
            query: Default::default(),
            headers: Default::default(),
            body: Body::from_bytes(vec![]),
            stop: Default::default(),
        };
        let Reply::Headed(_, reply) = route(root, get()) else {
            panic!("status has no cache policy");
        };
        let Reply::Json(200, status) = *reply else {
            panic!("no status");
        };
        assert!(status.contains("https://nas.example/dav"));
        assert!(!status.contains("test-login"));
        assert!(!status.contains("fake-secret"));
        state.kid_mode = slot_store::KidMode::OneShelf;
        slot_store::write_slot_state(root, &state).unwrap();
        assert!(matches!(route(root, get()), Reply::Empty(403)));
    }
}
