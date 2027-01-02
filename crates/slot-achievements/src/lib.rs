//! Optional, softcore RetroAchievements. Emulator threads only copy RAM into a bounded,
//! nonblocking queue; evaluation/storage and HTTPS each have their own worker. A console with too
//! much RAM to copy is evaluated on the emulator's thread instead (`direct.rs`).
mod badges;
mod core;
mod direct;
mod disc;
mod disc_chd;
mod disc_cso;
mod disc_hash;
mod disc_tracks;
mod ds_hash;
mod library;
mod md5;
mod network;
mod outside;
mod runtime;
mod storage;
#[cfg(test)]
mod tests;
mod token_sweep;
pub mod wipe;

/// The MD5 of `data`, as 32 lowercase hex digits.
pub fn md5_hex(data: &[u8]) -> String {
    format!("{:x}", md5::compute(data))
}

/// The hash RetroAchievements knows a PlayStation disc by, for `examples/disc_hash.rs`.
pub fn disc_hash(path: &std::path::Path) -> Result<String, String> {
    disc_hash::playstation(path)
}

/// The `PARAM.SFO` of a PSP disc, where the number of the game is.
pub fn psp_sfo(path: &std::path::Path) -> Result<Vec<u8>, String> {
    disc_hash::psp_sfo(path)
}

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub use badges::{load_badge, BadgeImage};
pub use library::console_for;
use slot_retro::RetroCore;
use storage::{Config, Store, Unlock};

const RAM_SIZE: usize = 0x58000;
// Address-space coverage for every console but the GBA: which bytes of
// the snapshot a core actually mapped (GB/GBC 0x17000, SNES 0x40000).
const COVERAGE_SIZE: usize = 0x40000;

/// RetroAchievements console IDs Floppy evaluates: Mega Drive 1, Super Nintendo 3, Game Boy 4,
/// GBA 5, Game Boy Color 6, NES 7, Master System 11, PlayStation 12, Game Gear 15,
/// Nintendo DS 18, Arcade 27 (Neo Geo), Dreamcast 40, PSP 41, and TIC-80 65.
pub fn supported_console(console: u32) -> bool {
    matches!(console, 1 | 3..=7 | 11 | 12 | 15 | 18 | 27 | 40 | 41 | 65)
}

/// Whether a ROM run as `rom` can play `game`'s set: the same console, or a
/// Game Boy set on a Game Boy Color ROM. RetroAchievements files colourised
/// "DX" hacks under the original Game Boy game; the Game Boy's memory is the
/// Game Boy Color's, at the same addresses, so RetroArch plays that set on
/// them (#117).
pub(crate) fn same_console(rom: u32, game: u32) -> bool {
    rom == game || (rom == 6 && game == 4)
}
// RetroArch evaluates every real frame. Here a frame the worker cannot take
// is lost and resets all progress ("Achievement tracking interrupted"), so
// the queue must absorb an unlock's fsync or a Fast Forward burst: about
// half a second at 1x. Snapshots are allocated only while the worker lags.
const QUEUE_SIZE: usize = 32;
// F10: if nothing arrives, poll HTTP preparation / award retries at most
// four times per second. Frames and controls signal the evaluator instantly.
const EVALUATOR_IDLE_WATCHDOG: Duration = Duration::from_millis(250);

/// Where the app keeps its own journal, when it has one.
static JOURNAL: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// The app's journal also gets these diagnostics, from then on.
pub fn journal_to(write: fn(&str)) {
    let _ = JOURNAL.set(write);
}

/// Diagnostics go to stderr (Floppy's log) and the app's journal. Never a credential.
fn log(message: &str) {
    if let Some(write) = JOURNAL.get() {
        write(&format!("slot-ra: {message}"));
    }
    eprintln!("slot: achievements: {message}");
}

fn wake_evaluator(wake: &mpsc::SyncSender<()>) {
    // Coalesce signals: only one pending wake is necessary. Never allow a
    // network/evaluator wakeup to backpressure a libretro frame or Android UI.
    let _ = wake.try_send(());
}

/// A passive shelf indicator. Reading it never acquires a worker's lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SyncStatus {
    Disabled,
    Syncing,
    Ready,
    Offline,
    Attention,
}

/// What the HTTP worker is doing or waiting on, in one or two words.
/// Read with [`Service::sync_detail`]; it refines [`SyncStatus`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SyncDetail {
    None,
    /// Game metadata for the library is being cached.
    Games,
    /// Badge and game icon images are being cached.
    Badges,
    /// A download failed for a moment; it is retried automatically.
    Retrying,
    /// The account is missing or the server refused the login.
    Login,
    /// The server answered with an error.
    Server,
    /// Config, cache files or saved unlocks could not be read or written.
    Storage,
}

#[derive(Default)]
struct Status {
    network: AtomicU8,
    detail: AtomicU8,
    unsaved: AtomicBool,
    reconnect: AtomicBool,
    // Zero means unknown; otherwise percent + 1, keeping Default valid.
    progress: AtomicU8,
    pending: AtomicBool,
    // Shared only by the evaluator and HTTP workers, never gameplay/UI.
    presence: Mutex<Option<(u64, String)>>,
    indicators: Mutex<Option<IndicatorSnapshot>>,
    /// Wi-Fi is up: the HTTP worker may talk to the server.
    online: AtomicBool,
    /// The account's cache folder, once the worker has opened it.
    dir: Mutex<Option<PathBuf>>,
    /// Each library ROM's unlocked and total achievement counts, for the shelf.
    table: Mutex<Arc<BTreeMap<PathBuf, Progress>>>,
    table_dirty: AtomicBool,
    /// A made game was identified: the library is looked at again once back on the shelf.
    made: AtomicBool,
}

/// A game's achievements: how many are unlocked out of how many.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Progress {
    pub unlocked: u32,
    pub total: u32,
}

/// One achievement of a game, as the achievements sheet lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetItem {
    pub id: u32,
    pub title: String,
    pub description: String,
    pub points: u32,
    pub unlocked: bool,
    /// The cached badge image, if it was downloaded.
    pub badge: Option<PathBuf>,
}

/// A game's achievements, in the server's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub title: String,
    pub items: Vec<SheetItem>,
}

impl Sheet {
    pub fn progress(&self) -> Progress {
        Progress {
            unlocked: self.items.iter().filter(|i| i.unlocked).count() as u32,
            total: self.items.len() as u32,
        }
    }
}

impl Status {
    fn set(&self, value: SyncStatus) {
        self.network.store(value as u8, Ordering::Release);
    }

    fn explain(&self, value: SyncStatus, detail: SyncDetail) {
        self.detail.store(detail as u8, Ordering::Release);
        self.set(value);
    }

    fn detail(&self) -> SyncDetail {
        if self.unsaved.load(Ordering::Acquire) {
            return SyncDetail::Storage;
        }
        match self.detail.load(Ordering::Acquire) {
            1 => SyncDetail::Games,
            2 => SyncDetail::Badges,
            3 => SyncDetail::Retrying,
            4 => SyncDetail::Login,
            5 => SyncDetail::Server,
            6 => SyncDetail::Storage,
            _ => SyncDetail::None,
        }
    }

    fn get(&self) -> SyncStatus {
        if self.unsaved.load(Ordering::Acquire) {
            return SyncStatus::Attention;
        }
        match self.network.load(Ordering::Acquire) {
            0 => SyncStatus::Disabled,
            1 => SyncStatus::Syncing,
            2 => SyncStatus::Ready,
            3 => SyncStatus::Offline,
            _ => SyncStatus::Attention,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Status,
    Earned,
    /// Every achievement of the game now unlocked (RetroArch's completion
    /// placard), shown with the game's icon (3.2.3-beta16).
    Completed,
    Synced {
        id: u32,
        deferred: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Notice {
    /// Local cached image, read only by the notification raster worker.
    pub badge: Option<PathBuf>,
    pub generation: u64,
    pub title: String,
    pub detail: String,
    pub kind: NoticeKind,
    pub award_id: Option<u32>,
}

impl Notice {
    fn status(generation: u64, title: &str) -> Self {
        // Background diagnostics only; routine status is represented by the shelf icon.
        log(title);
        Self {
            badge: None,
            generation,
            title: title.into(),
            detail: String::new(),
            kind: NoticeKind::Status,
            award_id: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct IndicatorSnapshot {
    pub generation: u64,
    pub challenges: Vec<IndicatorBadge>,
    pub progress: Option<IndicatorBadge>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct IndicatorBadge {
    pub id: u32,
    pub badge: Option<PathBuf>,
    pub text: String,
}

enum Control {
    /// The game loaded, and where to send its achievements when its core evaluates them.
    Load(network::Load, Option<mpsc::Sender<direct::Order>>),
    Unload(u64),
    Flush(Arc<AtomicBool>),
    Shutdown,
    // Android's SAF scanner sends only full-ROM MD5s; no ROM bytes go over HTTP.
    PrefetchHash(String, u32),
    /// From a game evaluated on its core's thread: achievements earned, what its screens show,
    /// and a core that gives no memory.
    Earned {
        generation: u64,
        ids: Vec<u32>,
        earned_at: u64,
    },
    Seen(u64, direct::Seen),
    Blind(u64),
}

struct Frame {
    generation: u64,
    sequence: u64,
    timeline: u64,
    earned_at: u64,
    ram: Vec<u8>,
    valid: [usize; 3],
    console: u32,
    recycle: mpsc::SyncSender<Vec<u8>>,
}

/// Outlives games, so pending unlocks sync while the player is on the shelf, too.
pub struct Service {
    controls: mpsc::Sender<Control>,
    frames: mpsc::SyncSender<Frame>,
    wake: mpsc::SyncSender<()>,
    notices: mpsc::Receiver<Notice>,
    enabled: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    flushing: AtomicBool,
    flushed: Arc<AtomicBool>,
    status: Arc<Status>,
    stopping: AtomicBool,
    evaluator_stopped: Arc<AtomicBool>,
    http_shutdown: Arc<AtomicBool>,
    http_stopped: Arc<AtomicBool>,
}

impl Service {
    /// Starts the workers for the account in `root/Config/retroachievements.toml`, if any.
    /// `version` is Floppy's, for the server's user agent.
    pub fn start(root: PathBuf, version: &str) -> Self {
        Self::start_with(root, network::Http::new(version))
    }

    fn start_with(root: PathBuf, transport: impl network::Transport + Send + 'static) -> Self {
        let (controls, control_rx) = mpsc::channel();
        let (frames, frame_rx) = mpsc::sync_channel(QUEUE_SIZE);
        let (wake, wake_rx) = mpsc::sync_channel(1);
        let network_signal = wake.clone();
        let (notice_tx, notices) = mpsc::channel();
        let enabled = Arc::new(AtomicBool::new(false));
        let current = Arc::new(AtomicU64::new(0));
        let flushed = Arc::new(AtomicBool::new(false));
        let worker_flushed = flushed.clone();
        let worker_enabled = enabled.clone();
        let evaluator_stopped = Arc::new(AtomicBool::new(false));
        let http_shutdown = Arc::new(AtomicBool::new(false));
        // No HTTP thread exists until initialization reaches network startup.
        // Early configuration failure must not strand the shutdown barrier.
        let http_stopped = Arc::new(AtomicBool::new(true));
        let eval_done = evaluator_stopped.clone();
        let network_stop = http_shutdown.clone();
        let network_done = http_stopped.clone();
        let status = Arc::new(Status::default());
        let worker_status = status.clone();
        let spawned = std::thread::Builder::new()
            .name("slot-ra".into())
            .spawn(move || {
                run(
                    root,
                    worker_enabled.clone(),
                    control_rx,
                    frame_rx,
                    wake_rx,
                    network_signal,
                    notice_tx,
                    worker_status,
                    network_stop,
                    network_done,
                    transport,
                );
                worker_enabled.store(false, Ordering::Release);
                worker_flushed.store(true, Ordering::Release);
                eval_done.store(true, Ordering::Release);
            });
        if spawned.is_err() {
            status.set(SyncStatus::Attention);
            flushed.store(true, Ordering::Release);
            evaluator_stopped.store(true, Ordering::Release);
            http_stopped.store(true, Ordering::Release);
            eprintln!("slot: achievements worker could not start");
        }
        Self {
            controls,
            frames,
            wake,
            notices,
            enabled,
            current,
            flushing: AtomicBool::new(false),
            flushed,
            status,
            stopping: AtomicBool::new(false),
            evaluator_stopped,
            http_shutdown,
            http_stopped,
        }
    }

    pub fn sync_progress(&self) -> Option<u8> {
        self.status.progress.load(Ordering::Acquire).checked_sub(1)
    }

    pub fn sync_pending(&self) -> bool {
        self.status.pending.load(Ordering::Acquire) || self.status.unsaved.load(Ordering::Acquire)
    }

    /// Critical distinction for account sign-out: an award still waiting for
    /// a successful atomic write is NOT safe to discard with the process.
    pub fn has_unsaved_awards(&self) -> bool {
        self.status.unsaved.load(Ordering::Acquire)
    }

    pub fn sync_status(&self) -> SyncStatus {
        self.status.get()
    }

    pub fn sync_detail(&self) -> SyncDetail {
        self.status.detail()
    }

    /// The Wi-Fi worker observed a new connection. Wake retries without blocking the UI.
    pub fn network_available(&self) {
        self.status.reconnect.store(true, Ordering::Release);
    }

    /// Whether the console is online. Nothing is sent or prepared while it is not: on Floppy a
    /// game turns Wi-Fi off, and unlocks wait on the card for the shelf.
    pub fn set_online(&self, online: bool) {
        let was = self.status.online.swap(online, Ordering::AcqRel);
        if online && !was {
            self.network_available();
            wake_evaluator(&self.wake);
        }
    }

    /// The unlocked and total achievements of a library ROM (its path as the shelf scans it),
    /// once its game was prepared. Never blocks: a table being rebuilt answers next time.
    pub fn progress(&self, rom: &std::path::Path) -> Option<Progress> {
        self.status.table.try_lock().ok()?.get(rom).copied()
    }

    /// The game's achievements for its sheet, read from the cache. Call on opening the sheet.
    pub fn sheet(&self, rom: &std::path::Path) -> Option<Sheet> {
        let dir = self.status.dir.lock().ok()?.clone()?;
        sheet_from(&dir, rom)
    }

    /// What PPSSPP needs to follow the game itself, for a file it reads (`outside.rs`): its
    /// achievements, and nothing of the account. None for a game that is not prepared.
    pub fn outside(&self, rom: &std::path::Path) -> Option<String> {
        let dir = self.status.dir.lock().ok()?.clone()?;
        outside::handoff(&dir, rom)
    }

    /// True once per ROM: the first time its game is seen fully completed on the shelf.
    pub fn celebrate(&self, rom: &std::path::Path) -> bool {
        let Some(dir) = self.status.dir.lock().ok().and_then(|d| d.clone()) else {
            return false;
        };
        let path = dir.join("celebrated.json");
        let mut seen: std::collections::BTreeSet<PathBuf> =
            storage::read(&path).unwrap_or_default();
        if !seen.insert(rom.to_path_buf()) {
            return false;
        }
        let _ = storage::write(&path, &seen);
        true
    }

    /// Whether an account is configured and its workers run.
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Enqueue one uncompressed GBA ROM hash without touching the network or the UI.
    /// The HTTP worker deduplicates hashes and throttles all requests.
    pub fn prefetch_rom_hash(&self, hash: &str) -> bool {
        self.prefetch_rom_hash_for_console(hash, 5)
    }

    pub fn prefetch_rom_hash_for_console(&self, hash: &str, console: u32) -> bool {
        if !supported_console(console)
            || hash.len() != 32
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return false;
        }
        let sent = self
            .controls
            .send(Control::PrefetchHash(hash.to_ascii_lowercase(), console))
            .is_ok();
        if sent {
            wake_evaluator(&self.wake);
        }
        sent
    }

    /// Poll during power-off. The UI keeps rendering while the evaluator drains final
    /// frames and fsyncs their awards; an HTTP request is never part of this barrier.
    pub fn flush_ready(&self) -> bool {
        if !self.flushing.swap(true, Ordering::AcqRel) {
            if self
                .controls
                .send(Control::Flush(self.flushed.clone()))
                .is_err()
            {
                self.flushed.store(true, Ordering::Release);
            } else {
                wake_evaluator(&self.wake);
            }
        }
        self.flushed.load(Ordering::Acquire)
    }

    /// Nonblocking two-worker shutdown for Android in-place account logout.
    /// Caller must first pass flush_ready and the no-unsaved-awards barrier.
    /// Never remove auth/config while either old-account worker may still run.
    pub fn shutdown_ready(&self) -> bool {
        let stopping = self.stopping.load(Ordering::Acquire);
        if !stopping && (!self.flushed.load(Ordering::Acquire) || self.has_unsaved_awards()) {
            return false;
        }
        if !self.stopping.swap(true, Ordering::AcqRel) {
            self.http_shutdown.store(true, Ordering::Release);
        }
        // Asked again on each call until the evaluator is out: it stays while an award could
        // not be saved, and retries saving it on each ask.
        if !self.evaluator_stopped.load(Ordering::Acquire)
            && self.controls.send(Control::Shutdown).is_ok()
        {
            wake_evaluator(&self.wake);
        }
        self.evaluator_stopped.load(Ordering::Acquire) && self.http_stopped.load(Ordering::Acquire)
    }

    /// Signs out without racing this service's workers: call it once a frame until it answers.
    /// The workers are flushed and stopped first ([`Self::flush_ready`], then
    /// [`Self::shutdown_ready`]), so none can write the token back; only then do the config
    /// and every cached token go. `Some(false)` when a file holding a token could not be
    /// removed. Start a new [`Service`] afterwards: this one is stopped for good.
    pub fn sign_out_ready(&self, root: &std::path::Path) -> Option<bool> {
        let stopped = self.flush_ready() && self.shutdown_ready();
        stopped.then(|| sign_out(root))
    }

    /// The core, tracked for `console`'s achievements. `card_rom` is the ROM as the library
    /// knows it (a .zip on the card) when the core opens an unpacked copy.
    pub fn wrap(
        &self,
        core: Box<dyn RetroCore>,
        console: u32,
        card_rom: Option<PathBuf>,
    ) -> Box<dyn RetroCore> {
        assert!(supported_console(console));
        Box::new(core::Tracked::new(core, self, console, card_rom, false))
    }

    /// The same for a game made away from the card, which no file of the library is: it is
    /// identified by the file the core opens, each time it starts, and known by `key` from
    /// then on.
    pub fn wrap_made(
        &self,
        core: Box<dyn RetroCore>,
        console: u32,
        key: PathBuf,
    ) -> Box<dyn RetroCore> {
        assert!(supported_console(console));
        Box::new(core::Tracked::new(core, self, console, Some(key), true))
    }

    pub fn take_indicators(&self) -> Option<IndicatorSnapshot> {
        let snapshot = self.status.indicators.try_lock().ok()?.take()?;
        if snapshot.generation == self.current.load(Ordering::Acquire) {
            Some(snapshot)
        } else {
            Some(IndicatorSnapshot::default())
        }
    }

    pub fn take_notice(&self) -> Option<Notice> {
        while let Ok(notice) = self.notices.try_recv() {
            // Earned notices survive an eject; stale loading notices do not.
            if matches!(notice.kind, NoticeKind::Earned | NoticeKind::Completed)
                || notice.generation == 0
                || notice.generation == self.current.load(Ordering::Acquire)
            {
                return Some(notice);
            }
        }
        None
    }
}

struct Playing {
    generation: u64,
    hash: String,
    console: u32,
    runtime: runtime::Runtime,
    achievements: BTreeMap<u32, storage::Achievement>,
    previous: Option<(u64, u64)>,
    warned_gap: bool,
    /// The achievements still to unlock, and the game's title, icon and
    /// count for its completion card; None when it cannot be completed
    /// here (some unsupported) or already was.
    left: std::collections::BTreeSet<u32>,
    completion: Option<(String, Option<PathBuf>, usize)>,
    /// Set when the core's thread evaluates this game: `runtime` then only holds what is being
    /// prepared for it.
    remote: Option<direct::Remote>,
}

impl Playing {
    /// Hands over what was just prepared in `runtime` to the thread that evaluates it.
    fn hand_over(&mut self) {
        let Some(remote) = &self.remote else {
            return;
        };
        if let Some(empty) = runtime::Runtime::new() {
            let ready = std::mem::replace(&mut self.runtime, empty);
            let _ = remote.orders.send(direct::Order::Follow(Box::new(ready)));
        }
    }

    fn challenges(&self) -> Vec<u32> {
        match &self.remote {
            Some(remote) => remote.seen.challenges.clone(),
            None => self.runtime.challenges().collect(),
        }
    }

    fn measured(&self) -> Option<(u32, &str)> {
        match &self.remote {
            Some(remote) => remote.measured(),
            None => self.runtime.measured(),
        }
    }

    fn presence(&self) -> String {
        match &self.remote {
            Some(remote) => remote.seen.presence.clone(),
            None => self.runtime.presence(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    root: PathBuf,
    enabled: Arc<AtomicBool>,
    controls: mpsc::Receiver<Control>,
    frames: mpsc::Receiver<Frame>,
    wake: mpsc::Receiver<()>,
    wake_network: mpsc::SyncSender<()>,
    notices: mpsc::Sender<Notice>,
    status: Arc<Status>,
    http_shutdown: Arc<AtomicBool>,
    http_stopped: Arc<AtomicBool>,
    transport: impl network::Transport + Send + 'static,
) {
    let config_path = root.join("Config/retroachievements.toml");
    if !config_path.exists() {
        return;
    }
    let config = match Config::read(&config_path) {
        Ok(config) => config,
        Err(_) => {
            status.explain(SyncStatus::Attention, SyncDetail::Storage);
            let _ = notices.send(Notice::status(0, "Invalid RetroAchievements config"));
            return;
        }
    };
    if !config.enabled {
        return;
    }
    if config.username.trim().is_empty() {
        status.explain(SyncStatus::Attention, SyncDetail::Login);
        let _ = notices.send(Notice::status(0, "Achievements need an account"));
        return;
    }
    let store = match Store::open(&root, &config.username) {
        Ok(mut store) => {
            match outside::import(&mut store) {
                Ok(0) => {}
                Ok(n) => log(&format!("{n} unlocked in PPSSPP")),
                // The journal stays for the next start.
                Err(error) => log(&error),
            }
            *status.dir.lock().unwrap() = Some(store.dir.clone());
            status.table_dirty.store(true, Ordering::Release);
            Arc::new(Mutex::new(store))
        }
        Err(error) => {
            status.explain(SyncStatus::Attention, SyncDetail::Storage);
            let _ = notices.send(Notice::status(0, &error));
            return;
        }
    };
    let (loads, load_rx) = mpsc::channel();
    let (prefetch_tx, prefetch_rx) = mpsc::channel();
    let (prepared_tx, prepared_rx) = mpsc::channel();
    let network_store = store.clone();
    let network_notices = notices.clone();
    let cached_prepared = prepared_tx.clone();
    let network_status = status.clone();
    let network_stop = http_shutdown.clone();
    let network_done = http_stopped.clone();
    status.set(SyncStatus::Syncing);
    // The pending HTTPS worker must explicitly acknowledge exit before the
    // old account's token can be deleted.
    http_stopped.store(false, Ordering::Release);
    if std::thread::Builder::new()
        .name("slot-ra-http".into())
        .spawn(move || {
            network::run(
                root,
                config,
                network_store,
                load_rx,
                prefetch_rx,
                prepared_tx,
                wake_network,
                network_notices,
                network_status,
                network_stop,
                transport,
            );
            network_done.store(true, Ordering::Release);
        })
        .is_err()
    {
        http_stopped.store(true, Ordering::Release);
        status.set(SyncStatus::Attention);
        let _ = notices.send(Notice::status(0, "Achievements network worker failed"));
        return;
    }
    enabled.store(true, Ordering::Release);
    let mut generation = 0;
    let mut playing: Option<Playing> = None;
    let mut orders: Option<mpsc::Sender<direct::Order>> = None;
    let mut unsaved = BTreeMap::new();
    let mut retried = Instant::now();
    let mut presence_updated = Instant::now();
    let mut indicator_updated = Instant::now();
    let indicator_dir = store.lock().unwrap().dir.clone();
    let mut last_indicators = IndicatorSnapshot::default();
    loop {
        if retried.elapsed() >= Duration::from_secs(1) {
            retry_unsaved(&mut unsaved, &store, &notices);
            retried = Instant::now();
        }
        loop {
            // Frames queued before an eject/load must be evaluated before retiring that game.
            for _ in 0..QUEUE_SIZE {
                let Ok(frame) = frames.try_recv() else {
                    break;
                };
                evaluate(frame, &mut playing, &store, &notices, &mut unsaved);
            }
            match controls.try_recv() {
                Ok(Control::PrefetchHash(hash, console)) => {
                    let _ = prefetch_tx.send((hash, console));
                }
                Ok(Control::Flush(done)) => {
                    retry_unsaved(&mut unsaved, &store, &notices);
                    done.store(true, Ordering::Release);
                }
                Ok(Control::Shutdown) => {
                    retry_unsaved(&mut unsaved, &store, &notices);
                    status.unsaved.store(!unsaved.is_empty(), Ordering::Release);
                    if unsaved.is_empty() {
                        // The HTTP worker has its own cancellation flag and
                        // must separately acknowledge exit before auth deletion.
                        return;
                    }
                }
                Ok(Control::Earned {
                    generation: from,
                    ids,
                    earned_at,
                }) => {
                    if let Some(game) = playing.as_mut().filter(|g| g.generation == from) {
                        for id in ids {
                            award(game, id, earned_at, &store, &notices, &mut unsaved);
                        }
                    }
                }
                Ok(Control::Seen(from, seen)) => {
                    if let Some(remote) = playing
                        .as_mut()
                        .filter(|g| g.generation == from)
                        .and_then(|g| g.remote.as_mut())
                    {
                        remote.seen = seen;
                        remote.heard = Instant::now();
                    }
                }
                Ok(Control::Blind(from)) => {
                    let title = "Core does not expose achievement RAM";
                    let _ = notices.send(Notice::status(from, title));
                }
                Ok(Control::Load(mut load, to)) => {
                    generation = load.generation;
                    orders = to;
                    playing = None;
                    *status.presence.lock().unwrap() = None;
                    // Cached games can start evaluating even while the HTTP worker is
                    // waiting on a timeout or preparing another ROM in the library.
                    let dir = store.lock().unwrap().dir.clone();
                    status.table_dirty.store(true, Ordering::Release);
                    let signed_in = storage::read::<storage::Auth>(&dir.join("auth.json")).is_ok();
                    let made = load.made.is_some();
                    if signed_in || made {
                        let started = Instant::now();
                        let hash = match &load.made {
                            Some(file) => library::made_hash(&dir, &load.path, file, load.console),
                            None => library::hash(&dir, &load.path, load.console),
                        };
                        log(&format!(
                            "cart identified in {} ms",
                            started.elapsed().as_millis()
                        ));
                        if made {
                            load.hash = hash.clone().ok();
                            status.made.store(true, Ordering::Release);
                            // Its patch may have changed: the counts of the last one go.
                            status.table_dirty.store(true, Ordering::Release);
                        }
                        if let (true, Ok(hash)) = (signed_in, hash) {
                            if let Ok((game, unlocked)) =
                                storage::read::<(storage::Game, std::collections::BTreeSet<u32>)>(
                                    &dir.join(format!("{hash}.json")),
                                )
                            {
                                if supported_console(game.console) {
                                    let _ = cached_prepared.send(network::Prepared {
                                        generation,
                                        hash,
                                        game,
                                        unlocked,
                                    });
                                }
                            }
                        }
                    }
                    // A made game nothing identifies is not followed, online either.
                    let known = !made || load.hash.is_some();
                    let _ = loads.send(known.then_some(load));
                }
                Ok(Control::Unload(id)) if id == generation => {
                    // Unlocks earned in the game show on the shelf.
                    status.table_dirty.store(true, Ordering::Release);
                    generation = 0;
                    playing = None;
                    *status.presence.lock().unwrap() = None;
                    let _ = loads.send(None);
                }
                Ok(_) => {}
                Err(mpsc::TryRecvError::Disconnected) => return,
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        for prepared in prepared_rx.try_iter() {
            if prepared.generation != generation {
                continue;
            }
            if let Some(game) = playing.as_mut() {
                // Preserve hits for unchanged definitions. Retire removed/unlocked entries
                // and activate new or revised definitions when online data arrives.
                game.runtime.activate_presence(&prepared.game.presence);
                let store = store.lock().unwrap();
                let mut updated = BTreeMap::new();
                let mut revised = Vec::new();
                for achievement in prepared.game.achievements {
                    if achievement.flags != 3
                        || prepared.unlocked.contains(&achievement.id)
                        || store.unlocks.contains_key(&achievement.id)
                        || unsaved.contains_key(&achievement.id)
                    {
                        continue;
                    }
                    let unchanged = game
                        .achievements
                        .get(&achievement.id)
                        .is_some_and(|old| old.definition == achievement.definition);
                    if unchanged
                        || game
                            .runtime
                            .activate(achievement.id, &achievement.definition)
                    {
                        if !unchanged {
                            revised.push(achievement.id);
                        }
                        updated.insert(achievement.id, achievement);
                    }
                }
                for id in game
                    .achievements
                    .keys()
                    .filter(|id| !updated.contains_key(id))
                {
                    game.runtime.deactivate(*id);
                    revised.push(*id);
                }
                game.achievements = updated;
                if let Some(remote) = &game.remote {
                    let _ = remote.orders.send(direct::Order::Forget(revised));
                }
                game.hand_over();
                continue;
            }
            let activating = Instant::now();
            let Some(mut runtime) = runtime::Runtime::new() else {
                continue;
            };
            runtime.activate_presence(&prepared.game.presence);
            let store = store.lock().unwrap();
            // Server unlocks plus locally recorded (including pending-sync)
            // awards, counted once and limited to core/official achievements.
            let total = prepared
                .game
                .achievements
                .iter()
                .filter(|achievement| achievement.flags == 3)
                .count();
            let unlocked_count = prepared
                .game
                .achievements
                .iter()
                .filter(|achievement| {
                    achievement.flags == 3
                        && (prepared.unlocked.contains(&achievement.id)
                            || store.unlocks.contains_key(&achievement.id)
                            || unsaved.contains_key(&achievement.id))
                })
                .count();
            let game_icon = badges::game_icon_path(&store.dir, &prepared.game.image_icon);
            let mut achievements = BTreeMap::new();
            let mut unsupported = 0;
            for achievement in prepared.game.achievements {
                if achievement.flags != 3
                    || prepared.unlocked.contains(&achievement.id)
                    || store.unlocks.contains_key(&achievement.id)
                {
                    continue;
                }
                if runtime.activate(achievement.id, &achievement.definition) {
                    achievements.insert(achievement.id, achievement);
                } else {
                    unsupported += 1;
                }
            }
            drop(store);
            let left: std::collections::BTreeSet<u32> = achievements.keys().copied().collect();
            let completion =
                (prepared.game.id != 0 && unsupported == 0 && total > 0 && !left.is_empty())
                    .then(|| (prepared.game.title.clone(), game_icon.clone(), total));
            log(&format!(
                "tracking {} achievements ({unsupported} unsupported) after {} ms",
                achievements.len(),
                activating.elapsed().as_millis()
            ));
            let title = if prepared.game.id == 0 {
                "No achievements for this ROM".into()
            } else {
                prepared.game.title
            };
            let detail = if prepared.game.id == 0 {
                String::new()
            } else if unsupported == 0 {
                format!("You have {unlocked_count} of {total} achievements unlocked")
            } else {
                format!("You have {unlocked_count} of {total} achievements unlocked ({unsupported} unsupported)")
            };
            let _ = notices.send(Notice {
                badge: game_icon,
                generation,
                title,
                detail,
                kind: NoticeKind::Status,
                award_id: None,
            });
            let mut game = Playing {
                generation,
                hash: prepared.hash,
                console: prepared.game.console,
                runtime,
                achievements,
                previous: None,
                warned_gap: false,
                left,
                completion,
                remote: orders.clone().map(direct::Remote::new),
            };
            game.hand_over();
            playing = Some(game);
            // Activating a large set takes over a second on the device
            // (Pokémon Emerald: 197 achievements). Frames queued meanwhile
            // predate tracking, and the queue overflowed behind them: start
            // from the next live frame, as RetroArch does once its set is
            // loaded, instead of reporting that gap as an interruption.
            for frame in frames.try_iter() {
                let _ = frame.recycle.try_send(frame.ram);
            }
        }
        // At most ten UI snapshots per second. A single latest value replaces
        // earlier progress, leaving the durable award queue entirely separate.
        if indicator_updated.elapsed() >= Duration::from_millis(100) {
            let next = playing
                .as_ref()
                .map_or_else(IndicatorSnapshot::default, |game| {
                    let badge = |id, text: &str| {
                        game.achievements.get(&id).map(|a| IndicatorBadge {
                            id,
                            badge: badges::path(&indicator_dir, &a.badge),
                            text: text.to_owned(),
                        })
                    };
                    IndicatorSnapshot {
                        generation: game.generation,
                        challenges: game
                            .challenges()
                            .into_iter()
                            .filter_map(|id| badge(id, ""))
                            .collect(),
                        progress: game.measured().and_then(|(id, value)| badge(id, value)),
                    }
                });
            if next != last_indicators {
                *status.indicators.lock().unwrap() = Some(next.clone());
                last_indicators = next;
            }
            indicator_updated = Instant::now();
        }
        // F10: frames and controls now wake this worker immediately with
        // a bounded, nonblocking notification. On silence (paused, ejected,
        // sleeping), park for 250ms rather than polling at 5/40/100ms.
        // Retain a watchdog to consume HTTP-prepared games, retry unsaved
        // awards every second and refresh rich presence even if no signal.
        match wake.recv_timeout(EVALUATOR_IDLE_WATCHDOG) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if presence_updated.elapsed() >= Duration::from_secs(1) {
            *status.presence.lock().unwrap() = playing
                .as_ref()
                .map(|game| (game.generation, game.presence()));
            presence_updated = Instant::now();
        }
        status.unsaved.store(!unsaved.is_empty(), Ordering::Release);
    }
}

fn evaluate(
    frame: Frame,
    playing: &mut Option<Playing>,
    store: &Arc<Mutex<Store>>,
    notices: &mpsc::Sender<Notice>,
    unsaved: &mut BTreeMap<u32, (Unlock, Notice)>,
) {
    if let Some(game) = playing
        .as_mut()
        .filter(|g| g.generation == frame.generation)
    {
        if let Some((sequence, timeline)) = game.previous {
            if timeline != frame.timeline || sequence + 1 != frame.sequence {
                game.runtime.reset();
                if timeline == frame.timeline {
                    log(&format!(
                        "achievements skipped {} frames",
                        frame.sequence.saturating_sub(sequence + 1)
                    ));
                }
                if timeline == frame.timeline && !game.warned_gap {
                    let _ = notices.send(Notice::status(
                        game.generation,
                        "Achievement tracking interrupted",
                    ));
                    game.warned_gap = true;
                }
            }
        }
        game.previous = Some((frame.sequence, frame.timeline));
        if frame.valid[0] == 0 || (frame.console == 5 && frame.valid[1] == 0) {
            game.runtime.clear_indicators();
            if !game.warned_gap {
                let _ = notices.send(Notice::status(
                    game.generation,
                    if frame.console == 3 {
                        // Pinned bsnes exposes neither system RAM nor libretro
                        // memory maps; achievements are impossible on that core.
                        // Snes9x is the compatible SNES alternative.
                        "SNES core has no achievement RAM; use Snes9x"
                    } else {
                        "Core does not expose achievement RAM"
                    },
                ));
                game.warned_gap = true;
            }
        } else {
            let earned = if same_console(frame.console, game.console) {
                game.runtime
                    .frame(&frame.ram, &frame.valid, frame.console)
                    .to_vec()
            } else {
                // ROM with an incompatible RA console ID: no false awards.
                game.runtime.clear_indicators();
                Vec::new()
            };
            for id in earned {
                award(game, id, frame.earned_at, store, notices, unsaved);
                game.runtime.deactivate(id);
            }
        }
    }
    let _ = frame.recycle.try_send(frame.ram);
}

/// Records an achievement of the game played, once, and announces it.
fn award(
    game: &mut Playing,
    id: u32,
    earned_at: u64,
    store: &Arc<Mutex<Store>>,
    notices: &mpsc::Sender<Notice>,
    unsaved: &mut BTreeMap<u32, (Unlock, Notice)>,
) {
    let unlock = Unlock {
        id,
        hash: game.hash.clone(),
        earned_at,
        synced: false,
    };
    if let Some(achievement) = game.achievements.get(&id) {
        let notice = Notice {
            badge: badges::path(&store.lock().unwrap().dir, &achievement.badge),
            generation: game.generation,
            title: format!("{} (+{})", achievement.title, achievement.points),
            detail: achievement.description.clone(),
            kind: NoticeKind::Earned,
            award_id: Some(id),
        };
        match store.lock().unwrap().record(unlock.clone()) {
            Ok(true) => {
                log(&format!("unlock {id} earned"));
                let _ = notices.send(notice);
                game.left.remove(&id);
                if game.left.is_empty() {
                    if let Some((title, icon, total)) = game.completion.take() {
                        log("game completed");
                        let _ = notices.send(Notice {
                            badge: icon,
                            generation: game.generation,
                            title,
                            detail: format!("All {total} achievements unlocked"),
                            kind: NoticeKind::Completed,
                            award_id: None,
                        });
                    }
                }
            }
            Ok(false) => {}
            Err(error) => {
                let _ = notices.send(Notice::status(game.generation, &error));
                unsaved.insert(id, (unlock, notice));
            }
        }
    }
}

fn retry_unsaved(
    unsaved: &mut BTreeMap<u32, (Unlock, Notice)>,
    store: &Arc<Mutex<Store>>,
    notices: &mpsc::Sender<Notice>,
) {
    unsaved.retain(
        |_, (unlock, notice)| match store.lock().unwrap().record(unlock.clone()) {
            Ok(true) => {
                let _ = notices.send(notice.clone());
                false
            }
            Ok(false) => false,
            Err(_) => true,
        },
    );
}

/// The game's achievements from the account's cache in `dir`.
fn sheet_from(dir: &std::path::Path, rom: &std::path::Path) -> Option<Sheet> {
    let hash = library::cached_hash(dir, rom)?;
    let (game, server): (storage::Game, std::collections::BTreeSet<u32>) =
        storage::read(&dir.join(format!("{hash}.json"))).ok()?;
    if game.id == 0 {
        return None;
    }
    let local: BTreeMap<u32, Unlock> = storage::read(&dir.join("unlocks.json")).unwrap_or_default();
    let items: Vec<SheetItem> = game
        .achievements
        .into_iter()
        .filter(|a| a.flags == 3)
        .map(|a| SheetItem {
            id: a.id,
            unlocked: server.contains(&a.id) || local.contains_key(&a.id),
            badge: badges::path(dir, &a.badge).filter(|p| p.is_file()),
            title: a.title,
            description: a.description,
            points: a.points,
        })
        .collect();
    (!items.is_empty()).then_some(Sheet {
        title: game.title,
        items,
    })
}

/// Rebuilds the shelf's per-ROM counts when something changed, at most every two seconds.
/// Parsed games are kept by hash and file time, so a rebuild rereads only changed games.
pub(crate) struct Table {
    games: std::collections::HashMap<String, (std::time::SystemTime, Vec<u32>, Vec<u32>)>,
    built: Option<Instant>,
}

impl Table {
    pub fn new() -> Self {
        Self {
            games: std::collections::HashMap::new(),
            built: None,
        }
    }

    pub fn refresh(&mut self, dir: &std::path::Path, status: &Status, store: &Mutex<Store>) {
        if !status.table_dirty.load(Ordering::Acquire)
            || self
                .built
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        status.table_dirty.store(false, Ordering::Release);
        self.built = Some(Instant::now());
        let local: std::collections::BTreeSet<u32> =
            store.lock().unwrap().unlocks.keys().copied().collect();
        let mut table = BTreeMap::new();
        for (rom, hash) in library::hashes(dir) {
            let file = dir.join(format!("{hash}.json"));
            let Some(modified) = file.metadata().and_then(|m| m.modified()).ok() else {
                continue;
            };
            let fresh = self
                .games
                .get(&hash)
                .is_some_and(|(at, _, _)| *at == modified);
            if !fresh {
                let Ok((game, server)) =
                    storage::read::<(storage::Game, std::collections::BTreeSet<u32>)>(&file)
                else {
                    continue;
                };
                let ids: Vec<u32> = game
                    .achievements
                    .iter()
                    .filter(|a| a.flags == 3 && game.id != 0)
                    .map(|a| a.id)
                    .collect();
                self.games
                    .insert(hash.clone(), (modified, ids, server.into_iter().collect()));
            }
            let (_, ids, server) = &self.games[&hash];
            if ids.is_empty() {
                continue;
            }
            let unlocked = ids
                .iter()
                .filter(|id| server.binary_search(id).is_ok() || local.contains(id))
                .count();
            table.insert(
                rom,
                Progress {
                    unlocked: unlocked as u32,
                    total: ids.len() as u32,
                },
            );
        }
        *status.table.lock().unwrap() = Arc::new(table);
    }
}

/// Why a login failed, in words for its player.
#[derive(Debug, PartialEq, Eq)]
pub enum LoginError {
    /// The server could not be reached.
    Offline,
    /// The server refused this username and password.
    Refused,
    /// The server's answer, the config or the cache could not be used.
    Failed,
}

/// Logs in with a username and password (typed on the console) and keeps only the token:
/// `Config/retroachievements.toml` gets the username and token, never the password. Restart
/// the [`Service`] afterwards to use the account. The account's name as the server spells it.
pub fn login(
    root: &std::path::Path,
    version: &str,
    username: &str,
    password: &str,
) -> Result<String, LoginError> {
    login_with(root, &mut network::Http::new(version), username, password)
}

fn login_with(
    root: &std::path::Path,
    http: &mut impl network::Transport,
    username: &str,
    password: &str,
) -> Result<String, LoginError> {
    let username = username.trim();
    if username.is_empty() || password.is_empty() {
        return Err(LoginError::Refused);
    }
    let mut config = Config {
        enabled: true,
        username: username.into(),
        token: String::new(),
        password: password.into(),
    };
    let said = network::login(http, &config, None);
    wipe::wipe(&mut config.password);
    let auth = said.map_err(|e| match e {
        network::Failure::Network => LoginError::Offline,
        network::Failure::Rejected | network::Failure::Authentication => LoginError::Refused,
        network::Failure::Invalid => LoginError::Failed,
    })?;
    // The name as the server spells it; the folder is the same, made from it lowercased.
    let username = auth.username.trim();
    let dir = storage::account_dir(root, username);
    std::fs::create_dir_all(&dir).map_err(|_| LoginError::Failed)?;
    storage::write(&dir.join("auth.json"), &auth).map_err(|_| LoginError::Failed)?;
    Config::remember(
        &root.join("Config/retroachievements.toml"),
        username,
        &auth.token,
    )
    .map_err(|_| LoginError::Failed)?;
    log("logged in");
    Ok(username.to_string())
}

/// The account name in the config, for the settings. Never the token. A config turned off
/// still names its account while it holds a credential, so it can be signed out.
pub fn account(root: &std::path::Path) -> Option<String> {
    let config = Config::read(&root.join("Config/retroachievements.toml")).ok()?;
    let held = config.enabled || !config.token.is_empty() || !config.password.is_empty();
    (held && !config.username.trim().is_empty()).then_some(config.username)
}

/// Signs out: the config with the account's token goes, and so does every token cached with
/// an account's unlocks. The unlocks themselves stay, for the next sign-in. Only once no
/// [`Service`] runs: [`Service::sign_out_ready`]. `false` when a file holding a token could
/// not be removed: the config then stays too, so the account still shows and can be signed
/// out again.
fn sign_out(root: &std::path::Path) -> bool {
    use token_sweep::{account_folders, remove};
    let path = root.join("Config/retroachievements.toml");
    let mut gone = true;
    if let Ok(config) = Config::read(&path) {
        // The name as it is, untrimmed: the folder `Store::open` made for it.
        let auth = storage::account_dir(root, &config.username).join("auth.json");
        gone &= remove(&auth);
    }
    // Every account's folder, too: a config gone or unreadable names none.
    match account_folders(root) {
        Some(accounts) => {
            for account in accounts {
                gone &= remove(&account.join("auth.json"));
            }
        }
        None => gone = false,
    }
    gone &= token_sweep::purge_backups(root);
    if gone {
        gone = remove(&path);
    }
    log(match gone {
        true => "signed out",
        false => "sign-out incomplete: a token could not be removed",
    });
    gone
}
