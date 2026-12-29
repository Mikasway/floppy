use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write_if(path, bytes, || Ok(()))
}

/// [`atomic_write`], given up on an error of `still`, asked once the new bytes are on the card and
/// only have to take the place of the old ones.
pub(crate) fn atomic_write_if(
    path: &Path,
    bytes: &[u8],
    still: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let tmp = temp_path(path);
    match write_then_rename(&tmp, path, bytes, still) {
        Ok(()) => {}
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    sync_dir(path);
    Ok(())
}

/// [`atomic_write`] of another file's bytes, never all in memory.
pub fn atomic_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let tmp = temp_path(to);
    let copied = File::open(from).and_then(|mut from| {
        let mut f = File::create(&tmp)?;
        std::io::copy(&mut from, &mut f)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, to)
    });
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir(to);
    Ok(())
}

pub fn sync_dir(path: &Path) {
    if let Some(dir) = path.parent() {
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
            #[cfg(target_os = "linux")]
            unsafe {
                libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&d));
            }
        }
    }
}

/// Writes out everything waiting for the file system `dir` is on, and says if that failed.
pub fn sync_fs(dir: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let d = File::open(dir)?;
        if unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&d)) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = dir;
    Ok(())
}

/// Tells whether all written since it was opened reached the card. [`atomic_write`] syncs too, but
/// says nothing of a failure, and the system reports each only once to a file opened before it.
pub struct FsWatch {
    #[cfg(target_os = "linux")]
    dir: File,
}

impl FsWatch {
    pub fn open(dir: &Path) -> std::io::Result<FsWatch> {
        #[cfg(not(target_os = "linux"))]
        let _ = dir;
        Ok(FsWatch {
            #[cfg(target_os = "linux")]
            dir: File::open(dir)?,
        })
    }

    pub fn written(&self) -> std::io::Result<()> {
        #[cfg(target_os = "linux")]
        if unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&self.dir)) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

fn write_then_rename(
    tmp: &Path,
    path: &Path,
    bytes: &[u8],
    still: impl FnOnce() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut f = File::create(tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    still()?;
    std::fs::rename(tmp, path)
}

const NAME_MAX: usize = 255;

fn temp_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tail = format!(".{}.{seq}.tmp", std::process::id());
    let mut room = NAME_MAX.saturating_sub(tail.len() + 1).min(name.len());
    while room > 0 && !name.is_char_boundary(room) {
        room -= 1;
    }
    let tmp = format!(".{}{tail}", &name[..room]);
    match path.parent() {
        Some(dir) => dir.join(tmp),
        None => PathBuf::from(tmp),
    }
}

pub fn sweep_temps(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => sweep_temps(&path),
            Ok(t) if t.is_file() && left_by_another_run(&entry.file_name().to_string_lossy()) => {
                if let Err(e) = std::fs::remove_file(&path) {
                    eprintln!("slot: temp sweep: {}: {e}", path.display());
                }
            }
            _ => {}
        }
    }
}

fn left_by_another_run(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".tmp")) else {
        return false;
    };
    let mut parts = rest.rsplitn(3, '.');
    let (Some(seq), Some(pid), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(seq) && digits(pid) && pid != std::process::id().to_string()
}
