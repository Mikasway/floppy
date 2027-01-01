//! A .cso: a PSP disc cut in blocks, each one raw Deflate or left as it is. Version 1, the one
//! PSP tools write; its later cousins (version 2, .zso) use LZ4 and are refused.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const HEADER: u64 = 24;
/// Tools write 2 KiB blocks, 16 KiB at times.
const MAX_BLOCK: u32 = 1024 * 1024;
const PLAIN: u32 = 1 << 31;

pub(crate) struct CsoImage {
    file: File,
    size: u64,
    block: u32,
    shift: u8,
    held: Option<u64>,
    data: Vec<u8>,
}

impl CsoImage {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|_| "Cannot open disc")?;
        let mut head = [0u8; HEADER as usize];
        file.read_exact(&mut head).map_err(|_| "Damaged .cso")?;
        let size = u64::from_le_bytes(head[8..16].try_into().unwrap());
        let block = u32::from_le_bytes(head[16..20].try_into().unwrap());
        if &head[..4] != b"CISO" || head[20] > 1 {
            return Err("Unsupported .cso".into());
        }
        if !block.is_power_of_two() || !(2048..=MAX_BLOCK).contains(&block) || head[21] > 31 {
            return Err("Damaged .cso".into());
        }
        Ok(Self { file, size, block, shift: head[21], held: None, data: Vec::new() })
    }

    /// Fills `out` from byte `at` of the image. How many bytes there were: fewer at its end.
    pub fn read_at(&mut self, mut at: u64, out: &mut [u8]) -> Result<usize, String> {
        let mut done = 0;
        while done < out.len() && at < self.size {
            self.hold(at / u64::from(self.block))?;
            let from = (at % u64::from(self.block)) as usize;
            let n = (self.data.len() - from).min(out.len() - done);
            out[done..done + n].copy_from_slice(&self.data[from..from + n]);
            done += n;
            at += n as u64;
        }
        Ok(done)
    }

    /// Unpacks block `index`, whole or not at all: one cut short is never half a hash.
    fn hold(&mut self, index: u64) -> Result<(), String> {
        if self.held == Some(index) {
            return Ok(());
        }
        self.held = None;
        let mut pair = [0u8; 8];
        self.read_exact(HEADER + index * 4, &mut pair)?;
        let here = u32::from_le_bytes(pair[..4].try_into().unwrap());
        let next = u32::from_le_bytes(pair[4..].try_into().unwrap());
        let offset = |entry: u32| u64::from(entry & !PLAIN) << self.shift;
        let (from, to) = (offset(here), offset(next));
        let want = u64::from(self.block).min(self.size - index * u64::from(self.block)) as usize;
        // A block that Deflate could not shrink is kept plain, so a packed one is never much larger.
        let packed = to.checked_sub(from).filter(|n| *n <= 2 * u64::from(self.block) + (1 << self.shift));
        self.data.clear();
        if here & PLAIN != 0 {
            self.data.resize(want, 0);
            let mut data = std::mem::take(&mut self.data);
            self.read_exact(from, &mut data)?;
            self.data = data;
        } else {
            let mut bytes = vec![0; packed.ok_or("Damaged .cso")? as usize];
            self.read_exact(from, &mut bytes)?;
            flate2::read::DeflateDecoder::new(&bytes[..])
                .take(want as u64)
                .read_to_end(&mut self.data)
                .map_err(|_| "Damaged .cso")?;
        }
        if self.data.len() != want {
            return Err("Damaged .cso".into());
        }
        self.held = Some(index);
        Ok(())
    }

    fn read_exact(&mut self, at: u64, out: &mut [u8]) -> Result<(), String> {
        self.file
            .seek(SeekFrom::Start(at))
            .and_then(|_| self.file.read_exact(out))
            .map_err(|_| "Damaged .cso".into())
    }
}
