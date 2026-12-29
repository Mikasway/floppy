//! The blocks before the sound of a `.flac`: the one that says how it is made, the title and the
//! artist. The others, covers first, are stepped over: symphonia is given a file without them.

use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};

use super::tags::{clean, About};

const BLOCKS_MAX: usize = 1_000;
const COMMENTS_MAX: u32 = 1_000;
const COMMENT_READ: u64 = 1_024;
const MADE: u8 = 0;
const COMMENTS: u8 = 4;

pub struct FlacHead {
    /// The start of a `.flac` that has only the block it can't do without.
    pub head: Vec<u8>,
    /// Where the sound starts in the file.
    pub sound: u64,
    pub about: About,
}

/// Reads the blocks of the `.flac` that starts at `start`.
pub fn read(from: &mut (impl Read + Seek), start: u64) -> Result<FlacHead> {
    let (mut at, mut made, mut about) = (start + 4, None, About::default());
    for _ in 0..BLOCKS_MAX {
        let mut head = [0; 4];
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut head)?;
        let size = u64::from(u32::from_be_bytes([0, head[1], head[2], head[3]]));
        match head[0] & 0x7f {
            MADE if size == 34 && made.is_none() => {
                let mut block = b"fLaC\x80\0\0\x22".to_vec();
                block.resize(8 + 34, 0);
                from.read_exact(&mut block[8..])?;
                made = Some(block);
            }
            COMMENTS => about.fill(comments(from, at + 4, size)?),
            _ => {}
        }
        at += 4 + size;
        if head[0] & 0x80 != 0 {
            let head = made.ok_or_else(|| Error::new(ErrorKind::InvalidData, "flac: not said how it is made"))?;
            return Ok(FlacHead { head, sound: at, about });
        }
    }
    Err(Error::new(ErrorKind::InvalidData, "flac: no sound"))
}

/// Comments of a damaged block are those before the damage.
pub(super) fn comments(from: &mut (impl Read + Seek), start: u64, size: u64) -> Result<About> {
    let (mut at, end, mut about) = (start, start + size, About::default());
    let mut number = |at: u64| -> Result<Option<u32>> {
        let mut n = [0; 4];
        if at + 4 > end {
            return Ok(None);
        }
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut n)?;
        Ok(Some(u32::from_le_bytes(n)))
    };
    let Some(maker) = number(at)? else {
        return Ok(about);
    };
    at += 4 + u64::from(maker);
    let Some(count) = number(at)? else {
        return Ok(about);
    };
    at += 4;
    for _ in 0..count.min(COMMENTS_MAX) {
        let mut size = [0; 4];
        if at + 4 > end || (about.title.is_some() && about.artist.is_some()) {
            break;
        }
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut size)?;
        let size = u64::from(u32::from_le_bytes(size));
        at += 4 + size;
        if at > end {
            break;
        }
        let mut comment = Vec::new();
        from.by_ref().take(size.min(COMMENT_READ)).read_to_end(&mut comment)?;
        let comment = String::from_utf8_lossy(&comment);
        let Some((name, text)) = comment.split_once('=') else {
            continue;
        };
        let into = match name {
            name if name.eq_ignore_ascii_case("title") => &mut about.title,
            name if name.eq_ignore_ascii_case("artist") => &mut about.artist,
            _ => continue,
        };
        if into.is_none() {
            *into = clean(text);
        }
    }
    Ok(about)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn block(kind: u8, bytes: &[u8]) -> Vec<u8> {
        [&[kind], &(bytes.len() as u32).to_be_bytes()[1..], bytes].concat()
    }

    fn said(comments: &[&str], count: u32) -> Vec<u8> {
        let mut bytes = b"\x04\0\0\0slot".to_vec();
        bytes.extend(count.to_le_bytes());
        for comment in comments {
            bytes.extend((comment.len() as u32).to_le_bytes());
            bytes.extend(comment.as_bytes());
        }
        bytes
    }

    #[test]
    fn the_cover_is_left_out_and_the_first_artist_kept() {
        let comments = said(&["x", "Artist=Who", "TITLE=Été", "ARTIST=Else"], 4);
        let blocks = [block(0, &[5; 34]), block(6, &[9; 5_000]), block(0x84, &comments)].concat();
        let file = [b"skipfLaC".as_slice(), &blocks, b"sound"].concat();
        let head = read(&mut Cursor::new(&file), 4).unwrap();
        assert_eq!(head.head, [b"fLaC\x80\0\0\x22".as_slice(), &[5; 34]].concat());
        assert_eq!(&file[head.sound as usize..], b"sound");
        assert_eq!((head.about.title.as_deref(), head.about.artist.as_deref()), (Some("Été"), Some("Who")));
    }

    #[test]
    fn lying_blocks_end() {
        let read = |blocks: Vec<u8>| read(&mut Cursor::new([b"fLaC".as_slice(), &blocks].concat()), 0);
        assert!(read(block(0x84, &said(&[], 0))).is_err(), "not said how it is made");
        assert!(read(block(0, &[5; 34])).is_err(), "cut");
        assert!(read(block(1, &[]).repeat(BLOCKS_MAX + 1)).is_err());
        for comments in [vec![0xff; 8], said(&["="; 5_000], u32::MAX), said(&["TITLE=a"], 0)] {
            let head = read([block(0, &[5; 34]), block(0x84, &comments)].concat()).unwrap();
            assert_eq!(head.about, About::default());
        }
    }
}
