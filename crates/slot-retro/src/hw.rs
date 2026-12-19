//! SPIKE (psp-gpu, throwaway): what a core drawing with the GPU (PPSSPP) is lent by the
//! frontend, and the counters that measure how fast it runs.
//!
//! The frontend registers a provider (slot-gfx's shared GL context) only when the spike marker
//! is on the card; without one, SET_HW_RENDER is refused exactly as before.

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// What the frontend lends a GPU core, all called on the emulator's thread.
#[derive(Copy, Clone)]
pub struct HwProvider {
    /// Makes a GL context current on the calling thread and returns the framebuffer the core
    /// draws into, or None when no context could be made.
    pub begin: fn() -> Option<u32>,
    /// The address of a GL function for the core.
    pub proc_address: fn(*const c_char) -> *const c_void,
    /// The core drew a frame `w` by `h` into the framebuffer: hand it to the compositor.
    pub finish: fn(u32, u32),
    /// The core let its context go: free the framebuffers and the context.
    pub end: fn(),
}

static PROVIDER: Mutex<Option<HwProvider>> = Mutex::new(None);
pub(crate) static FBO: AtomicUsize = AtomicUsize::new(0);

pub fn set_hw_provider(p: Option<HwProvider>) {
    *PROVIDER.lock().unwrap_or_else(|e| e.into_inner()) = p;
}

pub(crate) fn provider() -> Option<HwProvider> {
    *PROVIDER.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) unsafe extern "C" fn get_current_framebuffer() -> usize {
    FBO.load(Ordering::Relaxed)
}

pub(crate) unsafe extern "C" fn get_proc_address(name: *const c_char) -> *const c_void {
    match provider() {
        Some(p) if !name.is_null() => (p.proc_address)(name),
        _ => std::ptr::null(),
    }
}

// Measurement: retro_run calls, frames the core drew on the GPU, frames it reported as dupes,
// time spent in retro_run. Logged every 5 s by `tick`.
pub(crate) static RUNS: AtomicU64 = AtomicU64::new(0);
pub(crate) static HW_FRAMES: AtomicU64 = AtomicU64::new(0);
pub(crate) static DUPES: AtomicU64 = AtomicU64::new(0);
pub(crate) static RUN_NS: AtomicU64 = AtomicU64::new(0);
pub(crate) static RUN_MAX_NS: AtomicU64 = AtomicU64::new(0);
/// Stereo frames of sound the core produced: PPSSPP makes them in emulated time, so their rate
/// over the core's sample rate is the emulator's real speed, whatever frames it skips.
pub(crate) static AUDIO_FRAMES: AtomicU64 = AtomicU64::new(0);
/// Frames handed to the compositor (drawn and not skipped): what the player sees.
pub(crate) static SHOWN: AtomicU64 = AtomicU64::new(0);
static SINCE: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) fn note_run(ns: u64) {
    RUNS.fetch_add(1, Ordering::Relaxed);
    RUN_NS.fetch_add(ns, Ordering::Relaxed);
    RUN_MAX_NS.fetch_max(ns, Ordering::Relaxed);
}

/// Logs the counters every 5 s (from the emulator's thread, after a retro_run), `fps` being the
/// game's own rate: 100 % speed is `fps` retro_run calls a second.
pub(crate) fn tick(fps: f64, sample_rate: f64) {
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let Some(start) = *since else {
        *since = Some(now);
        return;
    };
    let secs = now.duration_since(start).as_secs_f64();
    if secs < 5.0 {
        return;
    }
    *since = Some(now);
    let runs = RUNS.swap(0, Ordering::Relaxed);
    let hw = HW_FRAMES.swap(0, Ordering::Relaxed);
    let dupes = DUPES.swap(0, Ordering::Relaxed);
    let ns = RUN_NS.swap(0, Ordering::Relaxed);
    let max = RUN_MAX_NS.swap(0, Ordering::Relaxed);
    let rate = runs as f64 / secs;
    let sound = AUDIO_FRAMES.swap(0, Ordering::Relaxed) as f64 / secs;
    eprintln!(
        "slot: psp-gpu: {secs:.1} s: emulated speed {:.1} % ({sound:.0} sound frames/s of \
         {sample_rate:.0}), shown {:.1}/s",
        if sample_rate > 0.0 { sound * 100.0 / sample_rate } else { 0.0 },
        SHOWN.swap(0, Ordering::Relaxed) as f64 / secs,
    );
    eprintln!(
        "slot: psp-gpu: {secs:.1} s: runs {rate:.2}/s ({:.1} % of {fps:.2}), gpu frames {:.2}/s, \
         dupes {:.2}/s, run avg {:.2} ms max {:.2} ms",
        if fps > 0.0 { rate * 100.0 / fps } else { 0.0 },
        hw as f64 / secs,
        dupes as f64 / secs,
        if runs > 0 { ns as f64 / runs as f64 / 1e6 } else { 0.0 },
        max as f64 / 1e6,
    );
}
