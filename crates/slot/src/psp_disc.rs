//! The number of a PSP game, `ULES00001`, that its save folders start with. It is in the
//! `PARAM.SFO` of its image: a plain `.iso`, a `.cso` or a `.pbp`, told apart by what they hold.
//! A `.chd` does not say: nothing here unpacks one.
//!
//! The image is a file of the player's, whole or not. Every place it gives is checked, no more
//! than a few hundred KB are read, and one that makes no sense has no number.

use std::fs::File;
use std::io::{ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;

use crate::save_choice::sfo;

const SECTOR: u64 = 2048;
/// No folder on the way to the file is near that big.
const MAX_DIR: u64 = 64 * 1024;
/// The blocks of a `.cso` are of one sector as a rule, and never near that.
const MAX_BLOCK: u64 = 1 << 20;

/// `None` when the image does not say. An error is the card's.
pub fn id(image: &Path) -> Result<Option<String>> {
    let mut file = File::open(image)?;
    let found = read_id(&mut file);
    match found {
        // Cut short: what it says is past its end.
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(None),
        found => found,
    }
}

fn read_id(file: &mut (impl Read + Seek)) -> Result<Option<String>> {
    let head = read_at(file, 0, 24)?;
    let sfo = match &head[..4] {
        b"\0PBP" => {
            let (from, to) = (long(&head, 8), long(&head, 12));
            let len = to.saturating_sub(from).min(sfo::MAX);
            Some(read_at(file, from, len)?)
        }
        b"CISO" => match Packed::new(file, &head) {
            Some(mut disc) => in_disc(&mut |at, len| disc.read(at, len))?,
            None => None,
        },
        b"MCom" => None,
        _ => in_disc(&mut |at, len| read_at(file, at, len).map(Some))?,
    };
    Ok(sfo.and_then(|sfo| id_in(&sfo)))
}

/// The number a `PARAM.SFO` says.
pub(crate) fn id_in(sfo: &[u8]) -> Option<String> {
    sfo::text(sfo, "DISC_ID").filter(|id| id.len() == 9 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn read_at(file: &mut (impl Read + Seek), at: u64, len: u64) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut out = Vec::new();
    file.take(len).read_to_end(&mut out)?;
    match out.len() as u64 == len {
        true => Ok(out),
        false => Err(ErrorKind::UnexpectedEof.into()),
    }
}

/// `len` bytes of the disc, `None` when the image cannot give them.
type Reader<'a> = dyn FnMut(u64, u64) -> Result<Option<Vec<u8>>> + 'a;

/// `PSP_GAME/PARAM.SFO` of an ISO 9660 disc.
fn in_disc(read: &mut Reader) -> Result<Option<Vec<u8>>> {
    let Some(volume) = read(16 * SECTOR, SECTOR)? else {
        return Ok(None);
    };
    if &volume[1..6] != b"CD001" {
        return Ok(None);
    }
    let mut at = extent(&volume[156..190]);
    for (name, most) in [(&b"PSP_GAME"[..], MAX_DIR), (b"PARAM.SFO", sfo::MAX)] {
        let Some(dir) = read(at.0, at.1.min(MAX_DIR))? else {
            return Ok(None);
        };
        let Some(found) = entry(&dir, name) else {
            return Ok(None);
        };
        at = (found.0, found.1.min(most));
    }
    read(at.0, at.1)
}

/// Where a directory record says its file is, and how long.
fn extent(record: &[u8]) -> (u64, u64) {
    (long(record, 2) * SECTOR, long(record, 10))
}

fn entry(dir: &[u8], name: &[u8]) -> Option<(u64, u64)> {
    // A record never goes over the end of a sector: the rest of it is empty.
    dir.chunks(SECTOR as usize).find_map(|mut sector| {
        while let Some(record) = sector.first().and_then(|len| sector.get(..usize::from(*len))) {
            let said = record.get(33..)?.get(..usize::from(record[32]))?;
            let said = said.split(|b| *b == b';').next()?;
            if said.eq_ignore_ascii_case(name) {
                return Some(extent(record));
            }
            sector = &sector[record.len()..];
        }
        None
    })
}

fn long(bytes: &[u8], at: usize) -> u64 {
    let b = &bytes[at..at + 4];
    u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A disc packed block by block, each on its own.
struct Packed<'a, F> {
    file: &'a mut F,
    block: u64,
    size: u64,
    align: u32,
}

impl<'a, F: Read + Seek> Packed<'a, F> {
    fn new(file: &'a mut F, head: &[u8]) -> Option<Self> {
        let size = long(head, 8) | long(head, 12) << 32;
        let (block, version, align) = (long(head, 16), head[20], u32::from(head[21]));
        let known = (SECTOR..=MAX_BLOCK).contains(&block) && version < 2 && align < 32;
        known.then_some(Packed { file, block, size, align })
    }

    fn read(&mut self, at: u64, len: u64) -> Result<Option<Vec<u8>>> {
        if at.checked_add(len).is_none_or(|end| end > self.size) {
            return Ok(None);
        }
        let mut out = Vec::new();
        let first = at / self.block;
        let skip = (at % self.block) as usize;
        for n in first..=(at + len.max(1) - 1) / self.block {
            match self.unpack(n)? {
                Some(block) => out.extend(block),
                None => return Ok(None),
            }
        }
        Ok(out.get(skip..skip + len as usize).map(<[u8]>::to_vec))
    }

    /// Block `n`: the high bit of its place says it is not packed, the next place where it ends.
    fn unpack(&mut self, n: u64) -> Result<Option<Vec<u8>>> {
        const PLAIN: u64 = 1 << 31;
        let places = read_at(self.file, 24 + n * 4, 8)?;
        let place = |at| (long(&places, at) & !PLAIN) << self.align;
        let (from, to) = (place(0), place(4));
        let want = self.block.min(self.size - n * self.block);
        if long(&places, 0) & PLAIN != 0 {
            return read_at(self.file, from, want).map(Some);
        }
        // Padded to where the next may start.
        let most = self.block * 2 + (1 << self.align);
        let Some(len) = to.checked_sub(from).filter(|len| *len <= most) else {
            return Ok(None);
        };
        let packed = read_at(self.file, from, len)?;
        let mut out = Vec::new();
        let unpacked = flate2::read::DeflateDecoder::new(&packed[..]).take(want).read_to_end(&mut out);
        Ok((unpacked.is_ok() && out.len() as u64 == want).then_some(out))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// The smallest disc with a `PARAM.SFO`: its two folders and the file, a sector each.
    pub(crate) fn iso(sfo: &[u8]) -> Vec<u8> {
        let record = |name: &[u8], sector: u32, len: usize| {
            let size = 33 + name.len() + (name.len() + 1) % 2;
            let mut out = vec![0; size];
            out[0] = size as u8;
            out[2..6].copy_from_slice(&sector.to_le_bytes());
            out[10..14].copy_from_slice(&(len as u32).to_le_bytes());
            out[32] = name.len() as u8;
            out[33..33 + name.len()].copy_from_slice(name);
            out
        };
        let sector = |body: Vec<u8>| {
            let mut body = body;
            body.resize(body.len().next_multiple_of(2048).max(2048), 0);
            body
        };
        let mut volume = b"\x01CD001\x01".to_vec();
        volume.resize(156, 0);
        volume.extend(record(b"\0", 17, 2048));
        let root = [record(b"\0", 17, 2048), record(b"UMD_DATA.BIN;1", 30, 48), record(b"PSP_GAME", 18, 2048)];
        let game = [record(b"\0", 18, 2048), record(b"PARAM.SFO;1", 19, sfo.len())];
        [vec![0; 16 * 2048], sector(volume), sector(root.concat()), sector(game.concat()), sector(sfo.to_vec())].concat()
    }

    /// Packs every other block, as real ones have both.
    fn cso(disc: &[u8], block: usize) -> Vec<u8> {
        let mut out = b"CISO\x18\0\0\0".to_vec();
        out.extend((disc.len() as u64).to_le_bytes());
        out.extend((block as u32).to_le_bytes());
        out.extend([1, 0, 0, 0]);
        let blocks: Vec<&[u8]> = disc.chunks(block).collect();
        let (mut at, mut body) = (out.len() + 4 * (blocks.len() + 1), Vec::new());
        for (n, block) in blocks.iter().enumerate() {
            let plain = n % 2 == 1;
            out.extend((at as u32 | u32::from(plain) << 31).to_le_bytes());
            let packed = match plain {
                true => block.to_vec(),
                false => {
                    let mut to = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
                    to.write_all(block).unwrap();
                    to.finish().unwrap()
                }
            };
            at += packed.len();
            body.extend(packed);
        }
        out.extend((at as u32).to_le_bytes());
        [out, body].concat()
    }

    fn pbp(sfo: &[u8]) -> Vec<u8> {
        let mut out = b"\0PBP\0\0\x01\0".to_vec();
        for at in [40, 40 + sfo.len() as u32, 0, 0, 0, 0, 0, 0] {
            out.extend(at.to_le_bytes());
        }
        [&out, sfo, b"icon"].concat()
    }

    fn game() -> Vec<u8> {
        sfo::tests::sfo(&[("DISC_ID", b"ULES00001\0"), ("TITLE", b"Lumines\0")])
    }

    fn told(image: &[u8]) -> Option<String> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), image).unwrap();
        id(file.path()).unwrap()
    }

    #[test]
    fn each_kind_of_image_says_its_number() {
        let disc = iso(&game());
        for image in [disc.clone(), cso(&disc, 2048), cso(&disc, 16384), pbp(&game())] {
            assert_eq!(told(&image).as_deref(), Some("ULES00001"));
        }
    }

    #[test]
    fn what_does_not_say_has_none() {
        let odd = sfo::tests::sfo(&[("DISC_ID", b"../../x\0\0")]);
        for image in [
            &b""[..],
            b"MComprHD\0\0\0\x7c\0\0\0\x05\0\0\0\0\0\0\0\0\0\0\0\0",
            &[0; 0x9000],
            &iso(&odd),
            &pbp(&sfo::tests::sfo(&[("TITLE", b"Lumines\0")])),
        ] {
            assert_eq!(told(image), None);
        }
    }

    /// Wherever it is cut and whatever is wrong in it, it ends, and says that number or none.
    #[test]
    fn a_damaged_image_stops_nothing() {
        let said = |image: &[u8]| {
            let id = read_id(&mut std::io::Cursor::new(image)).unwrap_or(None);
            assert!(id.is_none_or(|id| id.len() == 9));
        };
        let disc = iso(&game());
        for image in [&disc, &cso(&disc, 2048), &pbp(&game())] {
            for end in (0..image.len()).step_by(if image.len() > 9000 { 97 } else { 1 }) {
                said(&image[..end]);
            }
            // Where a disc or an index says anything: all but the empty start.
            let first = if image[0] == 0 && image[1] == 0 { 16 * 2048 } else { 0 };
            for at in first..image.len() {
                for wrong in [0, 0x7f, 0xff] {
                    let mut image = image.to_vec();
                    image[at] = wrong;
                    said(&image);
                }
            }
        }
    }
}
