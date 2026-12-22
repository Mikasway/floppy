//! RetroArch's compressed saves: `#RZIPv\x01#`, the chunk size, the whole size, then each chunk
//! behind its own size. One may come from another console or a computer: a damaged or hostile
//! one is an error, never memory or time without end.

use std::io::{Error, ErrorKind, Read, Result};

pub const MAGIC: &[u8] = b"#RZIPv\x01#";

/// No save slot plays comes near once unpacked: a bigger one is not a save.
pub const MAX_SAVE: usize = 16 << 20;

/// RetroArch cuts by 128 KiB, so 128 at most for [`MAX_SAVE`].
const MAX_CHUNKS: usize = 4096;

/// The save in `bytes`, which start with [`MAGIC`].
pub fn unpack(bytes: &[u8]) -> Result<Vec<u8>> {
    let bad = || Error::new(ErrorKind::InvalidData, "bad rzip save");
    let total = bytes.get(12..20).ok_or_else(bad)?;
    let total = u64::from_le_bytes(total.try_into().map_err(|_| bad())?);
    let total = usize::try_from(total).map_err(|_| bad())?;
    if total > MAX_SAVE {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "rzip save too big once unpacked",
        ));
    }
    let mut rest = &bytes[20..];
    let mut out = Vec::new();
    let mut chunks = 0;
    while let Some((len, body)) = rest.split_first_chunk::<4>() {
        let len = u32::from_le_bytes(*len) as usize;
        let chunk = body.get(..len).ok_or_else(bad)?;
        chunks += 1;
        if chunks > MAX_CHUNKS {
            return Err(bad());
        }
        // One byte more than announced is enough to know.
        let left = (total - out.len()) as u64 + 1;
        flate2::read::ZlibDecoder::new(chunk)
            .take(left)
            .read_to_end(&mut out)
            .map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        if out.len() > total {
            return Err(bad());
        }
        rest = &body[len..];
    }
    match out.len() == total {
        true => Ok(out),
        false => Err(bad()),
    }
}
