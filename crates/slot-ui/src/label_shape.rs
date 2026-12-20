//! A real label's size, read from its PNG's header alone and kept, so the shelf can pick the
//! mould the scan was cut for every frame without decoding the picture; and whether Floppy made
//! it (`house_mark`), read with it and kept the same way.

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

/// What is known of one label: its stamp (None when it is no plain file), its size, whether
/// Floppy made it, and when the file was last looked at.
#[derive(Clone, Copy)]
struct Kept {
    stamp: Option<Stamp>,
    dims: Option<(u32, u32)>,
    made: bool,
    checked: Instant,
}

type Sizes = HashMap<PathBuf, Kept>;

fn kept() -> &'static Mutex<Sizes> {
    static KEPT_SIZES: OnceLock<Mutex<Sizes>> = OnceLock::new();
    KEPT_SIZES.get_or_init(Mutex::default)
}

/// A label picture's width and height, None when it is missing or not a PNG.
pub fn label_dims(path: &Path) -> Option<(u32, u32)> {
    dims_in(kept(), path, Instant::now(), stamp_of)
}

/// Whether the label picture is one Floppy made (`house_mark::is_house_label`), kept as its size
/// is: the file is read again only when its stamp changes.
pub fn label_made(path: &Path) -> bool {
    look_in(kept(), path, Instant::now(), stamp_of).made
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
    look_in(sizes, path, now, stat).dims
}

/// What is known of the label at `path`, at `now`, looking the file up with `stat`.
fn look_in(
    sizes: &Mutex<Sizes>,
    path: &Path,
    now: Instant,
    stat: impl Fn(&Path) -> Option<Stamp>,
) -> Kept {
    let known = sizes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .copied();
    if let Some(k) = known {
        if now.saturating_duration_since(k.checked) < RECHECK {
            return k;
        }
    }
    let stamp = stat(path);
    let (dims, made) = match known {
        Some(k) if k.stamp == stamp => (k.dims, k.made),
        _ => {
            let dims = stamp.and_then(|_| png_header_dims(path));
            (dims, dims.is_some() && crate::house_mark::is_house_label(path))
        }
    };
    let mut sizes = sizes.lock().unwrap_or_else(|e| e.into_inner());
    if sizes.len() >= KEPT && !sizes.contains_key(path) {
        sizes.clear();
    }
    let kept = Kept {
        stamp,
        dims,
        made,
        checked: now,
    };
    sizes.insert(path.to_path_buf(), kept);
    kept
}

/// The size an IHDR chunk gives, from the file's first 24 bytes: nothing past them is read. The
/// open does not wait: a FIFO swapped in after the stamp was taken would hold the render thread.
fn png_header_dims(path: &Path) -> Option<(u32, u32)> {
    let mut head = [0u8; 24];
    crate::plain_file::open(path)
        .ok()?
        .read_exact(&mut head)
        .ok()?;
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

    /// A PNG of the given size carrying Floppy's `slot-label` mark.
    fn made_png(w: u32, h: u32) -> Vec<u8> {
        let rgba = vec![9u8; (w * h * 4) as usize];
        crate::house_label::text_png(&rgba, w, h, [1, 2, 3])
    }

    #[test]
    fn whether_floppy_made_a_label_is_kept_with_its_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.png");
        std::fs::write(&path, made_png(4, 3)).unwrap();
        let sizes = Mutex::default();
        let stats = Cell::new(0);
        let stat = |p: &Path| {
            stats.set(stats.get() + 1);
            stamp_of(p)
        };
        let start = Instant::now();
        assert!(look_in(&sizes, &path, start, stat).made);
        // The file gone, the next frame still answers from what was kept, without a look.
        std::fs::remove_file(&path).unwrap();
        let next_frame = start + Duration::from_millis(16);
        assert!(look_in(&sizes, &path, next_frame, stat).made);
        assert_eq!(stats.get(), 1, "the next frame takes the kept mark");
    }

    #[test]
    fn a_label_replaced_by_a_scan_is_seen_once_the_wait_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.png");
        std::fs::write(&path, made_png(4, 3)).unwrap();
        let sizes = Mutex::default();
        let start = Instant::now();
        assert!(look_in(&sizes, &path, start, stamp_of).made);
        std::fs::write(&path, header(600, 230, 7)).unwrap();
        assert!(look_in(&sizes, &path, start + RECHECK / 2, stamp_of).made, "kept a while");
        let later = look_in(&sizes, &path, start + RECHECK, stamp_of);
        assert!(!later.made, "a scan once its stamp is looked at again");
        assert_eq!(later.dims, Some((600, 230)));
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
