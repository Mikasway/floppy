use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use slot_input::Millis;
use slot_store::Platform;

pub const PREFETCH_REST_MS: Millis = 500;

/// The biggest DS rom (.nds) warmed ahead (a whole GBA cart). A DS rom runs to 512 MB:
/// reading it through holds the card for seconds (22 s for 512 MB) while the shelf reads its
/// own faces, and fills more of the page cache than the core can keep anyway. Other roms keep
/// no cap: a Neo Geo set (40 to 120 MB) is still warmed whole.
pub const PREFETCH_MAX_BYTES: u64 = 32 << 20;

const CHUNK: usize = 1 << 20;

#[derive(Default)]
pub struct Prefetch {
    resting: Option<(PathBuf, Millis)>,
    read: Option<PathBuf>,
    turn: Arc<AtomicU64>,
    worker: Option<JoinHandle<u64>>,
}

impl Prefetch {
    pub fn browse(&mut self, rom: Option<&Path>, now: Millis) {
        // A disc image is hundreds of megabytes and the core streams it itself.
        let rom = rom.filter(|r| [Platform::Ps1, Platform::Dc, Platform::Psp].iter().all(|p| !p.accepts(r)));
        let Some(rom) = rom else {
            self.resting = None;
            self.read = None;
            self.turn.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let since = match &self.resting {
            Some((at, since)) if at == rom => *since,
            _ => {
                self.resting = Some((rom.to_path_buf(), now));
                self.read = None;
                self.turn.fetch_add(1, Ordering::Relaxed);
                return;
            }
        };
        if now.saturating_sub(since) < PREFETCH_REST_MS || self.read.as_deref() == Some(rom) {
            return;
        }
        self.read = Some(rom.to_path_buf());
        let turn = self.turn.clone();
        let mine = turn.fetch_add(1, Ordering::Relaxed) + 1;
        let path = rom.to_path_buf();
        self.worker = std::thread::Builder::new()
            .name("slot-prefetch".into())
            .spawn(move || read_through(&path, &turn, mine))
            .ok();
    }

    pub fn reading(&self) -> Option<&Path> {
        self.read.as_deref()
    }

    pub fn wait(&mut self) -> Option<u64> {
        self.worker.take().and_then(|w| w.join().ok())
    }
}

fn read_through(path: &Path, turn: &AtomicU64, mine: u64) -> u64 {
    let start = Instant::now();
    let Ok(mut file) = std::fs::File::open(path) else {
        return 0;
    };
    let nds = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("nds"));
    if nds {
        match file.metadata().map(|m| m.len()) {
            Ok(len) if len <= PREFETCH_MAX_BYTES => {}
            Ok(len) => {
                eprintln!(
                    "slot: prefetch: skipped {} bytes of {}, over the DS cap",
                    len,
                    path.display()
                );
                return 0;
            }
            Err(_) => return 0,
        }
    }
    let mut buf = vec![0u8; CHUNK];
    let mut total = 0u64;
    while turn.load(Ordering::Relaxed) == mine {
        match file.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => total += n as u64,
        }
    }
    eprintln!(
        "slot: prefetch: {} bytes of {} in {:.1} ms",
        total,
        path.display(),
        start.elapsed().as_secs_f64() * 1e3
    );
    total
}
