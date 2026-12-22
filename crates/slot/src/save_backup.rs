//! Copies of a save put aside in `Backups/` before something else takes its place.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Where a save goes before a blank, cut or unreadable one is replaced on this console.
pub const BACKUPS: &str = "Backups/saves";

/// Copies `path` (from the root of the card) to `<under>/<date>/<path>`. Nothing to copy is fine.
pub fn keep(root: &Path, under: &str, path: &str) -> std::io::Result<()> {
    let bytes = match std::fs::read(root.join(path)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut to = root
        .join(under)
        .join(crate::sync::files::day(secs))
        .join(path);
    if to.exists() {
        let name = to
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        to.set_file_name(format!("{name}.{secs}"));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    slot_store::atomic_write(&to, &bytes)
}

/// Whether writing `new` over `old` would lose a save: `new` is blank where `old` was not, or
/// is `old` cut short. A smaller save is not one by itself: cores change their save's size.
pub fn loses(old: &[u8], new: &[u8]) -> bool {
    if blank(old) {
        return false;
    }
    blank(new)
        || (new.len() < old.len()
            && old.starts_with(new)
            && old[new.len()..].iter().any(|b| !matches!(b, 0 | 0xff)))
}

/// Nothing was ever saved: one same 0x00 or 0xff throughout, the clock after the last whole
/// 512 bytes left out.
fn blank(sav: &[u8]) -> bool {
    let whole = sav.len() / 512 * 512;
    let body = if whole == 0 { sav } else { &sav[..whole] };
    body.iter().all(|b| *b == 0) || body.iter().all(|b| *b == 0xff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_blank_or_cut_save_loses_one() {
        let old: Vec<u8> = (0..2048u32).map(|i| (i % 251) as u8).collect();
        let mut clocked = vec![0xff; 1024];
        clocked.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        let mut played = old.clone();
        played[5] = 99;
        assert!(loses(&old, &[0; 2048]));
        assert!(loses(&old, &[0xff; 2048]));
        assert!(loses(&old, &clocked), "the clock hid a blank save");
        assert!(loses(&old, &old[..1024]));
        assert!(!loses(&old, &played));
        assert!(!loses(&old, &played[..1024]), "a smaller save was refused");
        assert!(!loses(&[0; 2048], &[0xff; 2048]), "blank over blank");
        let mut padded = old.clone();
        padded.extend([0xff; 1024]);
        assert!(!loses(&padded, &old), "only padding went");
    }
}
