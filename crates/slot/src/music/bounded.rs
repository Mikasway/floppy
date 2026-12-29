//! The file as symphonia is let to see it: without the tags slot reads itself, and only as long as
//! a sound comes of it. symphonia 0.6.1 bounds neither the tags nor the covers it keeps.

use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use symphonia::core::io::MediaSource;

pub struct Bounded<R> {
    from: R,
    /// What stands in place of the file's own beginning, which goes on from `start`.
    head: Vec<u8>,
    start: u64,
    /// And what is added to its end.
    tail: Vec<u8>,
    len: u64,
    at: u64,
    allowed: Arc<Allowed>,
}

/// What may still be read before a sound, and whether anyone still listens.
pub struct Allowed {
    each: u64,
    left: AtomicU64,
    stop: Arc<AtomicBool>,
}

impl Allowed {
    pub fn new(each: u64, stop: Arc<AtomicBool>) -> Arc<Allowed> {
        Arc::new(Allowed { each, left: AtomicU64::new(each), stop })
    }

    /// A sound came: as much again.
    pub fn renew(&self) {
        self.left.store(self.each, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn spend(&self, got: usize) -> Result<usize> {
        let left = self.left.load(Ordering::Relaxed).checked_sub(got as u64);
        match left {
            Some(left) if !self.stopped() => {
                self.left.store(left, Ordering::Relaxed);
                Ok(got)
            }
            _ => Err(Error::new(ErrorKind::InvalidData, "too much read before a sound")),
        }
    }
}

impl<R: Read + Seek> Bounded<R> {
    /// `file_len` bytes of `from`, `head` in place of those before `start`, then `tail`.
    pub fn new(mut from: R, file_len: u64, head: Vec<u8>, start: u64, tail: Vec<u8>, allowed: Arc<Allowed>) -> Result<Bounded<R>> {
        from.seek(SeekFrom::Start(start))?;
        let len = head.len() as u64 + file_len.saturating_sub(start) + tail.len() as u64;
        Ok(Bounded { from, head, start, tail, len, at: 0, allowed })
    }
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let tail = self.len - self.tail.len() as u64;
        let got = match self.at {
            at if at < self.head.len() as u64 => (&self.head[at as usize..]).read(buf)?,
            at if at < tail => self.from.by_ref().take(tail - at).read(buf)?,
            at => self.tail.get((at - tail) as usize..).unwrap_or_default().read(buf)?,
        };
        self.at += got as u64;
        self.allowed.spend(got)
    }
}

impl<R: Seek> Seek for Bounded<R> {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.len.checked_add_signed(by),
        };
        let at = at.ok_or(ErrorKind::InvalidInput)?;
        let past = at.saturating_sub(self.head.len() as u64);
        self.from.seek(SeekFrom::Start(self.start.saturating_add(past)))?;
        self.at = at;
        Ok(at)
    }
}

impl<R: Read + Seek + Send + Sync> MediaSource for Bounded<R> {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn file(each: u64, stop: &Arc<AtomicBool>) -> (Bounded<Cursor<Vec<u8>>>, Arc<Allowed>) {
        let allowed = Allowed::new(each, stop.clone());
        let bytes = (0..100).collect::<Vec<u8>>();
        (Bounded::new(Cursor::new(bytes), 100, b"head".to_vec(), 90, b"tail".to_vec(), allowed.clone()).unwrap(), allowed)
    }

    #[test]
    fn the_head_stands_before_the_rest_of_the_file() {
        let (mut f, _) = file(1_000, &Arc::default());
        assert_eq!(f.byte_len(), Some(18));
        let mut all = Vec::new();
        f.read_to_end(&mut all).unwrap();
        assert_eq!(all, [b"head".as_slice(), &(90..100).collect::<Vec<u8>>(), b"tail"].concat());
        for (to, at, left) in [(SeekFrom::Start(2), 2, 16), (SeekFrom::End(-3), 15, 3), (SeekFrom::Start(4), 4, 14), (SeekFrom::End(-6), 12, 6), (SeekFrom::Start(50), 50, 0)] {
            assert_eq!(f.seek(to).unwrap(), at);
            let mut rest = Vec::new();
            f.read_to_end(&mut rest).unwrap();
            assert_eq!(rest, all[all.len() - left..], "{to:?}");
        }
    }

    #[test]
    fn it_stops_with_no_sound_and_with_no_one_to_listen() {
        let stop = Arc::default();
        let (mut f, allowed) = file(10, &stop);
        let mut piece = [0; 4];
        f.read_exact(&mut piece).unwrap();
        f.read_exact(&mut piece).unwrap();
        assert!(f.read(&mut piece).is_err());
        allowed.renew();
        f.seek(SeekFrom::Start(0)).unwrap();
        f.read_exact(&mut piece).unwrap();
        stop.store(true, Ordering::Relaxed);
        assert!(f.read(&mut piece).is_err());
    }
}
