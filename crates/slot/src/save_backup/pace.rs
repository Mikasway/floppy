//! Copies made while somebody waits: past the time given, reading and writing stop with an error,
//! and what was half made is taken away as after any other. Without [`within`], nothing changes.

use std::cell::Cell;
use std::fs::File;
use std::io::{ErrorKind, Read, Result, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// What may wait to be written: the system takes in megabytes at once, and only says how slow the
/// card is when made to write them.
const UNWRITTEN: u64 = 2 << 20;

thread_local! {
    static END: Cell<Option<Instant>> = const { Cell::new(None) };
    static WAITING: Cell<u64> = const { Cell::new(0) };
}

/// Runs `work`, whose copies and comparisons on this thread stop at `end`.
pub fn within<T>(end: Instant, work: impl FnOnce() -> T) -> T {
    struct Over;
    impl Drop for Over {
        fn drop(&mut self) {
            END.set(None);
        }
    }
    END.set(Some(end));
    WAITING.set(0);
    let _over = Over;
    work()
}

/// Runs `work` to its end, whatever the time.
pub(super) fn to_the_end<T>(work: impl FnOnce() -> T) -> T {
    let end = END.replace(None);
    let out = work();
    END.set(end);
    out
}

/// An error once the time is over.
pub(super) fn check() -> Result<()> {
    match END.get().is_some_and(|end| Instant::now() >= end) {
        true => Err(ErrorKind::TimedOut.into()),
        false => Ok(()),
    }
}

/// Copies the bytes of `from` into a new file `to`.
pub(super) fn copy(from: &Path, to: &Path) -> Result<()> {
    let (mut from, mut file) = (File::open(from)?, File::create(to)?);
    if END.get().is_none() {
        return std::io::copy(&mut from, &mut file).map(|_| ());
    }
    let mut bytes = vec![0; 64 * 1024];
    loop {
        check()?;
        let n = from.read(&mut bytes)?;
        if n == 0 {
            return Ok(());
        }
        file.write_all(&bytes[..n])?;
        // Counted from one file to the next: a port may have hundreds of small ones.
        WAITING.set(WAITING.get() + n as u64);
        if WAITING.get() >= UNWRITTEN {
            WAITING.set(0);
            slot_store::sync_fs(to.parent().unwrap_or(to))?;
        }
    }
}

/// Takes the time off a wait for `free`, asked again and again.
pub(super) fn wait_for<T>(mut free: impl FnMut() -> Option<T>) -> Result<T> {
    loop {
        if let Some(got) = free() {
            return Ok(got);
        }
        check()?;
        std::thread::sleep(Duration::from_millis(5));
    }
}
