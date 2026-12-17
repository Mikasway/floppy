//! A real label's size, read from its PNG's header alone and kept, so the shelf can pick the
//! mould the scan was cut for every frame without decoding the picture.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

/// The file's modification time (ns) and length: a replaced label reads again.
type Stamp = (u128, u64);

/// Past this many labels the kept sizes are dropped and learned again as they are drawn.
const KEPT: usize = 4096;

/// Each label's stamp and the size read under it.
type Sizes = HashMap<PathBuf, (Stamp, Option<(u32, u32)>)>;

fn kept() -> &'static Mutex<Sizes> {
    static KEPT_SIZES: OnceLock<Mutex<Sizes>> = OnceLock::new();
    KEPT_SIZES.get_or_init(Mutex::default)
}

/// A label picture's width and height, None when it is missing or not a PNG.
pub fn label_dims(path: &Path) -> Option<(u32, u32)> {
    let meta = std::fs::metadata(path).ok()?;
    // A FIFO or a device would block the render thread on open: only a plain file is read.
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let stamp = (mtime, meta.len());
    let known = kept()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .copied();
    if let Some((s, dims)) = known {
        if s == stamp {
            return dims;
        }
    }
    let dims = png_header_dims(path);
    let mut kept = kept().lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= KEPT {
        kept.clear();
    }
    kept.insert(path.to_path_buf(), (stamp, dims));
    dims
}

/// The size an IHDR chunk gives, from the file's first 24 bytes.
fn png_header_dims(path: &Path) -> Option<(u32, u32)> {
    let mut head = [0u8; 24];
    let mut file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file.read_exact(&mut head).ok()?;
    if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([head[16], head[17], head[18], head[19]]);
    let h = u32::from_be_bytes([head[20], head[21], head[22], head[23]]);
    (w > 0 && h > 0).then_some((w, h))
}
