//! A real label's size, read from its PNG's header alone and kept, so the shelf can pick the
//! mould the scan was cut for every frame without decoding the picture.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The file's modification time (ns) and length: a replaced label reads again.
type Stamp = (u128, u64);

/// Past this many labels the kept sizes are dropped and learned again as they are drawn.
const KEPT: usize = 4096;

/// A kept size is trusted this long before the file is looked at again: the shelf draws every
/// frame, and a label the art jobs replace is seen within this long.
const RECHECK: Duration = Duration::from_secs(5);

/// What is known of one label: its stamp (None when it is no plain file), its size, and when the
/// file was last looked at.
#[derive(Clone, Copy)]
struct Kept {
    stamp: Option<Stamp>,
    dims: Option<(u32, u32)>,
    checked: Instant,
}

#[derive(Default)]
struct Sizes {
    entries: HashMap<PathBuf, Kept>,
    generation: u64,
}

/// A studio write can change the mould before the next periodic size check.
pub fn forget_label_dims(path: &Path) {
    forget_in(kept(), path);
}

fn forget_in(sizes: &Mutex<Sizes>, path: &Path) {
    let mut sizes = sizes.lock().unwrap_or_else(|e| e.into_inner());
    sizes.entries.remove(path);
    sizes.generation = sizes.generation.wrapping_add(1);
}

fn kept() -> &'static Mutex<Sizes> {
    static KEPT_SIZES: OnceLock<Mutex<Sizes>> = OnceLock::new();
    KEPT_SIZES.get_or_init(Mutex::default)
}

/// A label picture's width and height, None when it is missing or not a PNG.
pub fn label_dims(path: &Path) -> Option<(u32, u32)> {
    dims_in(kept(), path, Instant::now(), stamp_of)
}

/// The label's stamp, None when it is missing or no plain file (a FIFO or a device would block
/// the render thread on open).
fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some((mtime, meta.len()))
}

/// `label_dims` over the given kept sizes, at `now`, looking the file up with `stat`.
fn dims_in(
    sizes: &Mutex<Sizes>,
    path: &Path,
    now: Instant,
    stat: impl Fn(&Path) -> Option<Stamp>,
) -> Option<(u32, u32)> {
    let (known, generation) = {
        let sizes = sizes.lock().unwrap_or_else(|e| e.into_inner());
        (sizes.entries.get(path).copied(), sizes.generation)
    };
    if let Some(k) = known {
        if now.saturating_duration_since(k.checked) < RECHECK {
            return k.dims;
        }
    }
    let stamp = stat(path);
    let dims = match known {
        Some(k) if k.stamp == stamp => k.dims,
        _ => stamp.and_then(|_| png_header_dims(path)),
    };
    let mut sizes = sizes.lock().unwrap_or_else(|e| e.into_inner());
    // A read started before a write must not put the old dimensions back.
    if sizes.generation != generation {
        return dims;
    }
    if sizes.entries.len() >= KEPT && !sizes.entries.contains_key(path) {
        sizes.entries.clear();
    }
    sizes.entries.insert(
        path.to_path_buf(),
        Kept {
            stamp,
            dims,
            checked: now,
        },
    );
    dims
}

/// The label opened for reading, None unless it is a plain file. The open does not wait: a FIFO
/// swapped in after the stamp was taken would hold the render thread until a writer came.
fn open_plain(path: &Path) -> Option<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// The size an IHDR chunk gives, from the file's first 24 bytes: nothing past them is read.
fn png_header_dims(path: &Path) -> Option<(u32, u32)> {
    let mut head = [0u8; 24];
    open_plain(path)?.read_exact(&mut head).ok()?;
    if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([head[16], head[17], head[18], head[19]]);
    let h = u32::from_be_bytes([head[20], head[21], head[22], head[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The first bytes of a PNG of the given size, and `extra` bytes after.
    fn header(w: u32, h: u32, extra: usize) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&h.to_be_bytes());
        out.resize(out.len() + extra, 0);
        out
    }

    #[test]
    fn a_label_drawn_again_soon_is_not_looked_up_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.png");
        std::fs::write(&path, header(600, 257, 0)).unwrap();
        let sizes = Mutex::default();
        let stats = Cell::new(0);
        let stat = |p: &Path| {
            stats.set(stats.get() + 1);
            stamp_of(p)
        };
        let start = Instant::now();
        assert_eq!(dims_in(&sizes, &path, start, stat), Some((600, 257)));
        let next_frame = start + Duration::from_millis(16);
        assert_eq!(dims_in(&sizes, &path, next_frame, stat), Some((600, 257)));
        assert_eq!(stats.get(), 1, "the next frame takes the kept size");
    }

    #[test]
    fn a_replaced_label_is_read_again_once_the_wait_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.png");
        std::fs::write(&path, header(600, 257, 0)).unwrap();
        let sizes = Mutex::default();
        let start = Instant::now();
        assert_eq!(dims_in(&sizes, &path, start, stamp_of), Some((600, 257)));
        std::fs::write(&path, header(600, 209, 1)).unwrap();
        assert_eq!(
            dims_in(&sizes, &path, start + RECHECK, stamp_of),
            Some((600, 209))
        );
    }

    #[test]
    fn a_replaced_scan_takes_the_other_mould_once_the_wait_is_over() {
        use crate::HomeMould;
        use slot_store::Platform;
        let mould = |path: &Path| {
            crate::home_pick_labelled(Platform::Snes, "Game (Europe)", Some(path)).map(|p| p.0)
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Game (Europe).png");
        std::fs::write(&path, header(600, 209, 0)).unwrap();
        assert_eq!(mould(&path), Some(HomeMould::Snes));
        // A different size and length, so the stamp changes even where mtimes are coarse.
        std::fs::write(&path, header(700, 300, 1)).unwrap();
        // The wait runs out on the sizes the shelf itself keeps: the file is looked at again.
        let later = Instant::now() + RECHECK;
        assert_eq!(dims_in(kept(), &path, later, stamp_of), Some((700, 300)));
        assert_eq!(mould(&path), Some(HomeMould::SnesUs));
    }

    #[test]
    fn a_read_in_progress_cannot_cache_a_missing_label_after_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.png");
        let sizes = Mutex::default();
        let now = Instant::now();
        let missing = dims_in(&sizes, &path, now, |path| {
            let stamp = stamp_of(path);
            std::fs::write(path, header(600, 209, 0)).unwrap();
            forget_in(&sizes, path);
            stamp
        });
        assert_eq!(missing, None);
        assert_eq!(dims_in(&sizes, &path, now, stamp_of), Some((600, 209)));
    }

    #[test]
    fn a_missing_label_has_no_size() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(label_dims(&dir.path().join("none.png")), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_in_place_of_a_label_does_not_block() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("label.png");
        let c_path = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
        let (tx, rx) = std::sync::mpsc::channel();
        // The FIFO swapped in after the stamp was taken: the header read itself must not wait.
        std::thread::spawn(move || {
            let _ = tx.send(png_header_dims(&fifo));
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(None));
    }
}
