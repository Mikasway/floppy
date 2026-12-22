//! The games a card holds twice: the very same bytes under different names. Read only.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::Platform;

/// The games of the card that hold the very same bytes under different names, a group for
/// each content, in the order of their paths. Empty files are nobody's twins.
///
/// This reads every game that shares its length with another, to its last byte: it is for a
/// report asked for, away from the thread that draws, never for the start or a launch.
pub fn duplicates(root: &Path) -> Vec<Vec<PathBuf>> {
    let mut by_size: std::collections::BTreeMap<u64, Vec<PathBuf>> = Default::default();
    for platform in Platform::ALL {
        let dir = root.join("Games").join(platform.dir_name());
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if crate::scan::is_hidden(&path) || !platform.accepts(&path) {
                continue;
            }
            // Never a link, a pipe or a device: only the card's own plain files are read.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file() && meta.len() > 0 {
                by_size.entry(meta.len()).or_default().push(path);
            }
        }
    }
    let mut groups = Vec::new();
    for (_, mut same_size) in by_size {
        if same_size.len() < 2 {
            continue;
        }
        same_size.sort();
        same_size.dedup();
        // Each file is read once for its sum; only those of one sum are then compared, each
        // joining the first group whose bytes it shares.
        let mut by_sum: std::collections::BTreeMap<u64, Vec<PathBuf>> = Default::default();
        for path in same_size {
            if let Some(sum) = content_sum(&path) {
                by_sum.entry(sum).or_default().push(path);
            }
        }
        for (_, same_sum) in by_sum {
            if same_sum.len() < 2 {
                continue;
            }
            let mut alike: Vec<Vec<PathBuf>> = Vec::new();
            for path in same_sum {
                match alike.iter_mut().find(|group| same_bytes(&group[0], &path)) {
                    Some(group) => group.push(path),
                    None => alike.push(vec![path]),
                }
            }
            groups.extend(alike.into_iter().filter(|group| group.len() > 1));
        }
    }
    groups.sort();
    groups
}

/// A sum of the file's bytes (FNV-1a, 64 bits), to tell most different files apart in one
/// read. None for a file that cannot be read.
fn content_sum(path: &Path) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(sum);
        }
        for byte in &buf[..n] {
            sum = (sum ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// Whether two files of the same length hold the same bytes. A file that cannot be read is
/// nobody's twin.
fn same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let (mut left, mut right) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let Ok(n) = a.read(&mut left) else {
            return false;
        };
        if n == 0 {
            // The other must end here too.
            return matches!(b.read(&mut right[..1]), Ok(0));
        }
        if b.read_exact(&mut right[..n]).is_err() || left[..n] != right[..n] {
            return false;
        }
    }
}
