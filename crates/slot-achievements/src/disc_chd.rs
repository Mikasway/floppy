//! The only reader of .chd files: a disc image's bytes, one compressed block (hunk) at a time.
//! What the file says of itself is bounded before the `chd` crate allocates anything for it.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use chd::map::{CompressionTypeV5, MapEntry};
use chd::Chd;

const HEADER: usize = 124;
/// chdman's own hunks are 19 KiB for a CD and 4 KiB for a DVD.
const MAX_HUNK: u32 = 1024 * 1024;
/// A UMD in 2 KiB hunks has under 900,000: 12 MB of map at most.
const MAX_HUNKS: u64 = 1024 * 1024;
/// chdman points a repeated hunk straight at the one that has the data.
const MAX_LINKS: usize = 16;

pub(crate) struct ChdImage {
    chd: Chd<File>,
    /// Bytes from one sector to the next: 2448 for a CD (2352 and its subcode), 2048 for a DVD.
    unit: u32,
    hunk: Vec<u8>,
    held: Option<u32>,
    packed: Vec<u8>,
}

impl ChdImage {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|_| "Cannot open disc")?;
        let unit = check(&mut file)?;
        let chd = guarded(|| Chd::open(file, None))?;
        if chd.header().has_parent() {
            return Err("This .chd needs another one".into());
        }
        let hunk = vec![0; chd.header().hunk_size() as usize];
        Ok(Self {
            chd,
            unit,
            hunk,
            held: None,
            packed: Vec::new(),
        })
    }

    pub fn unit(&self) -> u32 {
        self.unit
    }

    /// Fills `out` from byte `at` of the image. How many bytes there were: fewer at its end.
    pub fn read_at(&mut self, mut at: u64, out: &mut [u8]) -> Result<usize, String> {
        let end = self.chd.header().logical_bytes();
        let size = self.hunk.len() as u64;
        let mut done = 0;
        while done < out.len() && at < end {
            let hunk = u32::try_from(at / size).map_err(|_| "Damaged .chd")?;
            self.hold(hunk)?;
            let from = (at % size) as usize;
            let left = (end - at).min(size - from as u64) as usize;
            let n = left.min(out.len() - done);
            out[done..done + n].copy_from_slice(&self.hunk[from..from + n]);
            done += n;
            at += n as u64;
        }
        Ok(done)
    }

    fn hold(&mut self, hunk: u32) -> Result<(), String> {
        if self.held == Some(hunk) {
            return Ok(());
        }
        self.held = None;
        let source = self.source(hunk)?;
        let (chd, packed, out) = (&mut self.chd, &mut self.packed, &mut self.hunk);
        let read = guarded(|| chd.hunk(source)?.read_hunk_in(packed, out))?;
        if read != self.hunk.len() {
            return Err("Truncated .chd".into());
        }
        self.held = Some(hunk);
        Ok(())
    }

    /// The hunk whose data `hunk` is: a repeated one points to an earlier one. The crate follows
    /// these links by recursion, which one pointing to itself would never end.
    fn source(&self, mut hunk: u32) -> Result<u32, String> {
        for _ in 0..=MAX_LINKS {
            let Some(MapEntry::V5Compressed(entry)) = self.chd.map().get_entry(hunk as usize)
            else {
                return Ok(hunk);
            };
            if !matches!(entry.hunk_type(), Ok(CompressionTypeV5::CompressionSelf)) {
                // The crate allocates this size; packed data is never larger than the hunk.
                return match entry.block_size() as usize <= self.hunk.len() {
                    true => Ok(hunk),
                    false => Err("Damaged .chd map".into()),
                };
            }
            hunk = u32::try_from(entry.block_offset())
                .ok()
                .filter(|earlier| *earlier < hunk)
                .ok_or("Damaged .chd map")?;
        }
        Err("Damaged .chd map".into())
    }
}

/// The crate indexes what it reads without always checking it: a panic there is a damaged file.
fn guarded<T>(read: impl FnOnce() -> chd::Result<T>) -> Result<T, String> {
    match catch_unwind(AssertUnwindSafe(read)) {
        Ok(result) => result.map_err(|e| format!("Damaged .chd: {e}")),
        Err(_) => Err("Damaged .chd".into()),
    }
}

/// Refuses a header the crate would allocate too much for. Returns the size of a unit.
fn check(file: &mut File) -> Result<u32, String> {
    let length = file.metadata().map_err(|_| "Cannot read disc")?.len();
    let mut head = [0u8; HEADER];
    file.read_exact(&mut head).map_err(|_| "Truncated .chd")?;
    let u32_at = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_be_bytes(head[at..at + 8].try_into().unwrap());
    if &head[..8] != b"MComprHD" {
        return Err("Not a .chd".into());
    }
    // Version 5 is chdman's since 2012.
    if u32_at(8) as usize != HEADER || u32_at(12) != 5 {
        return Err("Unsupported .chd version".into());
    }
    let (compressed, logical, map) = (u32_at(16) != 0, u64_at(32), u64_at(40));
    let (hunk, unit) = (u32_at(56), u32_at(60));
    if !(2048..=4096).contains(&unit) || hunk > MAX_HUNK || hunk < unit || hunk % unit != 0 {
        return Err("Unsupported .chd".into());
    }
    let hunks = logical.div_ceil(u64::from(hunk));
    let map_bytes = if compressed {
        file.seek(SeekFrom::Start(map))
            .map_err(|_| "Damaged .chd")?;
        let mut size = [0u8; 4];
        file.read_exact(&mut size).map_err(|_| "Truncated .chd")?;
        u64::from(u32::from_be_bytes(size))
    } else {
        hunks * 4
    };
    // An entry is at most 12 bytes once unpacked.
    if hunks > MAX_HUNKS
        || map_bytes > MAX_HUNKS * 12
        || map.checked_add(map_bytes).is_none_or(|end| end > length)
    {
        return Err("Damaged .chd".into());
    }
    file.rewind().map_err(|_| "Cannot read disc")?;
    Ok(unit)
}
