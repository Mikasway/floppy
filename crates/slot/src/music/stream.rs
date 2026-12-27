//! A track on its way to the ring. One thread reads the card two seconds ahead, so a slow card is
//! not heard; the other gives the ring what it has room for, never more: nothing is dropped, and
//! the track waits when nothing drains the ring.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use super::levels::{Bars, Levels};
use super::wav::Wav;
use crate::audio::{volume, Ring, OUTPUT_HZ};
use crate::resample::Resampler;

/// Fiftieths of a second: what one step carries, and how many are kept ahead.
const STEPS: u32 = 50;
const AHEAD: usize = 2 * STEPS as usize;
const NAP: Duration = Duration::from_millis(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Played to its end.
    Done,
    /// The file can't be read: its format, or the card.
    Bad,
}

enum Step {
    /// The rate of what follows.
    Open(u32),
    Sound(Vec<i16>),
    End(End),
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    volume: AtomicU8,
    /// Milliseconds given to the ring, from the start of the track.
    at: AtomicU64,
    /// The bars of the last steps given to the ring, and the frames given once each was.
    levels: Mutex<VecDeque<(u64, Bars)>>,
    end: OnceLock<End>,
}

/// More steps than the ring holds.
const LEVELS_KEPT: usize = 16;

pub struct Stream {
    shared: Arc<Shared>,
    feeder: Option<JoinHandle<()>>,
    ring: Arc<Ring>,
}

impl Stream {
    pub fn start(path: &Path, from_ms: u64, volume: u8, ring: Arc<Ring>) -> io::Result<Stream> {
        let shared = Arc::new(Shared {
            volume: AtomicU8::new(volume),
            at: AtomicU64::new(from_ms),
            ..Shared::default()
        });
        let (tx, rx) = sync_channel(AHEAD);
        let path = path.to_path_buf();
        // Not waited for: a card that hangs would hold the screen. It ends with its channel.
        std::thread::Builder::new()
            .name("slot-music-read".into())
            .spawn(move || read_ahead(path, from_ms, &tx))?;
        let (told, out) = (shared.clone(), ring.clone());
        let feeder = std::thread::Builder::new()
            .name("slot-music".into())
            .spawn(move || feed(&rx, &told, &out, from_ms))?;
        Ok(Stream { shared, feeder: Some(feeder), ring })
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn set_volume(&self, volume: u8) {
        self.shared.volume.store(volume, Ordering::Relaxed);
    }

    pub fn ms(&self) -> u64 {
        self.shared.at.load(Ordering::Relaxed)
    }

    /// The bars of what comes out now: the ring still holds what was given last.
    pub fn levels(&self) -> Bars {
        let levels = self.shared.levels.lock().unwrap_or_else(PoisonError::into_inner);
        let given = levels.back().map_or(0, |(end, _)| *end);
        let out = given.saturating_sub(self.ring.queued_frames() as u64);
        levels.iter().find(|(end, _)| *end > out).or(levels.back()).map(|(_, bars)| *bars).unwrap_or_default()
    }

    pub fn end(&self) -> Option<End> {
        self.shared.end.get().copied()
    }
}

impl Drop for Stream {
    /// The ring is given back before this returns: nothing of the track goes in it any more, and
    /// one stopped on its way is silent at once.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(feeder) = self.feeder.take() {
            let _ = feeder.join();
        }
        if self.end() != Some(End::Done) {
            self.ring.hush();
        }
    }
}

fn read_ahead(path: PathBuf, from_ms: u64, tx: &SyncSender<Step>) {
    let read = std::panic::catch_unwind(|| read_file(&path, from_ms, tx));
    let end = match read {
        Ok(Ok(())) => End::Done,
        Ok(Err(e)) => {
            // Not its name: the log can leave the console.
            eprintln!("slot: music: {e}");
            End::Bad
        }
        Err(_) => End::Bad,
    };
    let _ = tx.send(Step::End(end));
}

fn read_file(path: &Path, from_ms: u64, tx: &SyncSender<Step>) -> io::Result<()> {
    let mut wav = open(path)?;
    wav.seek(from_ms)?;
    if tx.send(Step::Open(wav.rate())).is_err() {
        return Ok(());
    }
    loop {
        let mut sound = Vec::new();
        wav.read((wav.rate() / STEPS) as usize, &mut sound)?;
        if sound.is_empty() || tx.send(Step::Sound(sound)).is_err() {
            return Ok(());
        }
    }
}

fn open(path: &Path) -> io::Result<Wav<BufReader<File>>> {
    Wav::open(BufReader::new(slot_store::plain_file::open(path)?))
}

/// How long the track is, `None` when it can't be read.
pub fn length_ms(path: &Path) -> Option<u64> {
    std::panic::catch_unwind(|| open(path).ok().map(|wav| wav.ms())).ok().flatten()
}

fn feed(rx: &Receiver<Step>, shared: &Shared, ring: &Ring, from_ms: u64) {
    let stopped = || shared.stop.load(Ordering::Relaxed);
    let (mut rate, mut frames, mut given) = (OUTPUT_HZ, 0u64, 0u64);
    let mut levels = Levels::new(ring.sample_rate());
    let mut resampler = Resampler::new(1.0, 1.0);
    let mut out = Vec::new();
    while !stopped() {
        let sound = match rx.recv_timeout(NAP) {
            Ok(Step::Open(hz)) => {
                rate = hz;
                resampler = Resampler::new(f64::from(hz), f64::from(ring.sample_rate().max(1)));
                continue;
            }
            Ok(Step::Sound(sound)) => sound,
            Ok(Step::End(end)) => {
                let _ = shared.end.set(end);
                return;
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                let _ = shared.end.set(End::Bad);
                return;
            }
        };
        resampler.process(&sound, &mut out);
        while shared.paused.load(Ordering::Relaxed)
            || ring.queued_frames() + out.len() / 2 > ring.capacity_frames()
        {
            if stopped() {
                return;
            }
            std::thread::sleep(NAP);
        }
        if stopped() {
            return;
        }
        let bars = levels.hear(&out);
        given += (out.len() / 2) as u64;
        {
            let mut kept = shared.levels.lock().unwrap_or_else(PoisonError::into_inner);
            kept.push_back((given, bars));
            if kept.len() > LEVELS_KEPT {
                kept.pop_front();
            }
        }
        volume::apply(&mut out, shared.volume.load(Ordering::Relaxed));
        ring.push(&out);
        frames += (sound.len() / 2) as u64;
        shared.at.store(from_ms + frames * 1000 / u64::from(rate), Ordering::Relaxed);
    }
}
