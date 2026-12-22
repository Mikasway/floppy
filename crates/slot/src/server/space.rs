use std::path::Path;

/// Room uploads leave on the card, so a save can still be written after them.
pub const RESERVE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
}

impl Space {
    /// `None` when the size of the card could not be read.
    pub fn for_uploads(self) -> Option<u64> {
        (self.total > 0).then(|| self.free.saturating_sub(RESERVE))
    }
}

pub type Measure = fn(&Path) -> Space;

const UNKNOWN: Space = Space { total: 0, free: 0 };

#[cfg(not(unix))]
pub fn space(_root: &Path) -> Space {
    UNKNOWN
}

#[cfg(unix)]
pub fn space(root: &Path) -> Space {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(root.as_os_str().as_bytes()) else {
        return UNKNOWN;
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        eprintln!("slot: card space: {}", std::io::Error::last_os_error());
        return UNKNOWN;
    }
    let unit = st.f_frsize as u64;
    Space {
        total: st.f_blocks as u64 * unit,
        free: st.f_bavail as u64 * unit,
    }
}
