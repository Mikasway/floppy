//! The ID3 tags of a music file: where the sound starts after them, its title and its artist. slot
//! reads them itself, one frame after the other: symphonia 0.6.1 follows chapters inside chapters
//! until the stack gives way, and keeps every cover. Covers are stepped over here, never read.

use std::io::{Cursor, ErrorKind, Read, Result, Seek, SeekFrom};

use super::tags::{clean, About};

/// Tags one after the other, and frames in one: more is no music file.
const TAGS_MAX: usize = 8;
const FRAMES_MAX: usize = 1_000;
/// Read of a text, and of a tag whose bytes were changed throughout.
const TEXT_MAX: u64 = 2_048;
const CHANGED_MAX: u64 = 64 << 10;

/// Where the file goes on after the tags at its start, and what they say.
pub fn read_head(from: &mut (impl Read + Seek)) -> Result<(u64, About)> {
    let (mut start, mut about) = (0, About::default());
    for _ in 0..TAGS_MAX {
        from.seek(SeekFrom::Start(start))?;
        let mut head = [0; 10];
        match from.read_exact(&mut head) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
            read => read?,
        }
        if &head[..3] != b"ID3" || !(2..=4).contains(&head[3]) || head[6..].iter().any(|b| *b > 0x7f) {
            break;
        }
        let (version, flags, size) = (head[3], head[5], seven(&head[6..]));
        // A tag that is damaged inside still has its size.
        let told = match flags & 0x80 != 0 && version < 4 {
            true => {
                let mut bytes = Vec::new();
                from.by_ref().take(size.min(CHANGED_MAX)).read_to_end(&mut bytes)?;
                let bytes = restored(&bytes);
                let size = bytes.len() as u64;
                read_frames(&mut Cursor::new(bytes), size, version, flags)
            }
            false => read_frames(from, size, version, flags),
        };
        match told {
            Ok(told) => about.fill(told),
            Err(e) if matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::InvalidInput) => {}
            Err(e) => return Err(e),
        }
        start += 10 + size + if version == 4 && flags & 0x10 != 0 { 10 } else { 0 };
    }
    Ok((start, about))
}

/// The short tag that an `.mp3` can have at its end.
pub fn read_tail(from: &mut (impl Read + Seek), len: u64) -> Result<About> {
    let mut tag = [0; 128];
    if len < 128 {
        return Ok(About::default());
    }
    from.seek(SeekFrom::Start(len - 128))?;
    from.read_exact(&mut tag)?;
    if &tag[..3] != b"TAG" {
        return Ok(About::default());
    }
    Ok(About { title: text(0, &tag[3..33]), artist: text(0, &tag[33..63]), ms: None })
}

fn big(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, b| n << 8 | u64::from(*b))
}

/// Seven bits to a byte.
fn seven(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, b| n << 7 | u64::from(b & 0x7f))
}

/// Without the zeros put after each 0xff.
fn restored(bytes: &[u8]) -> Vec<u8> {
    let mut last = 0;
    let kept = bytes.iter().filter(|b| {
        let added = last == 0xff && **b == 0;
        last = **b;
        !added
    });
    kept.copied().collect()
}

/// The frames of a tag of `size` bytes, from where `from` stands.
fn read_frames(from: &mut (impl Read + Seek), size: u64, version: u8, flags: u8) -> Result<About> {
    let mut at = from.stream_position()?;
    let end = at + size;
    if flags & 0x40 != 0 && version > 2 {
        let mut more = [0; 4];
        from.read_exact(&mut more)?;
        at += if version == 4 { seven(&more) } else { 4 + big(&more) };
    }
    let mut about = About::default();
    let wide = if version == 2 { 6 } else { 10 };
    for _ in 0..FRAMES_MAX {
        let mut head = [0; 10];
        if at + wide > end || (about.title.is_some() && about.artist.is_some()) {
            break;
        }
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut head[..wide as usize])?;
        let (id, size) = match version {
            2 => (&head[..3], big(&head[3..6])),
            3 => (&head[..4], big(&head[4..8])),
            _ => (&head[..4], seven(&head[4..8])),
        };
        // What fills the end of the tag, or a damaged one.
        if !id.iter().all(u8::is_ascii_alphanumeric) || at + wide + size > end {
            break;
        }
        at += wide + size;
        let into = match id {
            b"TT2" | b"TIT2" => &mut about.title,
            b"TP1" | b"TPE1" => &mut about.artist,
            _ => continue,
        };
        // Compressed, encrypted or in a group: left out. In the last version, bytes can be changed
        // in the frame alone, and its size said again.
        let odd = if version == 3 { head[9] & 0xe0 } else { head[9] & 0x4c };
        if version > 2 && odd != 0 {
            continue;
        }
        let mut bytes = Vec::new();
        from.by_ref().take(size.min(TEXT_MAX)).read_to_end(&mut bytes)?;
        if version == 4 && head[9] & 1 != 0 {
            bytes.drain(..bytes.len().min(4));
        }
        if version == 4 && head[9] & 2 != 0 {
            bytes = restored(&bytes);
        }
        if let Some((kind, bytes)) = bytes.split_first() {
            *into = text(*kind, bytes);
        }
    }
    Ok(about)
}

/// The first text of a frame.
fn text(kind: u8, bytes: &[u8]) -> Option<String> {
    let wide = |big: bool, bytes: &[u8]| -> String {
        let units = bytes.chunks_exact(2).map(|b| if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) });
        char::decode_utf16(units.take_while(|u| *u != 0)).map(|c| c.unwrap_or('\u{fffd}')).collect()
    };
    let first = bytes.split(|b| *b == 0).next().unwrap_or_default();
    let text = match (kind, bytes) {
        (0, _) => first.iter().map(|b| char::from(*b)).collect(),
        (1, [0xfe, 0xff, rest @ ..]) => wide(true, rest),
        (1, [0xff, 0xfe, rest @ ..]) => wide(false, rest),
        (1, rest) => wide(false, rest),
        (2, rest) => wide(true, rest),
        (3, _) => String::from_utf8_lossy(first).into_owned(),
        _ => return None,
    };
    clean(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(version: u8, flags: u8, frames: &[u8]) -> Vec<u8> {
        let n = frames.len();
        let mut tag = vec![b'I', b'D', b'3', version, 0, flags];
        tag.extend([21, 14, 7, 0].map(|s| (n >> s & 0x7f) as u8));
        tag.extend(frames);
        tag
    }

    fn frame(id: &str, flags: u8, bytes: &[u8]) -> Vec<u8> {
        let mut frame = id.as_bytes().to_vec();
        frame.extend((bytes.len() as u32).to_be_bytes());
        frame.extend([0, flags]);
        frame.extend(bytes);
        frame
    }

    fn head(file: &[u8]) -> (u64, Option<String>, Option<String>) {
        let (start, about) = read_head(&mut Cursor::new(file)).unwrap();
        (start, about.title, about.artist)
    }

    fn some(text: &str) -> Option<String> {
        Some(text.into())
    }

    #[test]
    fn each_way_to_write_a_text_is_read() {
        let texts: [&[u8]; 5] = [b"\0\xc9t\xe9\0more", b"\x01\xff\xfe\xc9\0t\0\xe9\0", b"\x01\xfe\xff\0\xc9\0t\0\xe9", b"\x02\0\xc9\0t\0\xe9", "\x03Été".as_bytes()];
        for text in texts {
            let frames = [frame("APIC", 0, &[7; 100]), frame("TIT2", 0, text), frame("TPE1", 0, b"\0Who")].concat();
            let file = tag(3, 0, &frames);
            assert_eq!(head(&file), (file.len() as u64, some("Été"), some("Who")), "{text:?}");
        }
        let file = tag(2, 0, b"TT2\0\0\x04\0OldTP1\0\0\x04\0Who");
        assert_eq!(head(&file), (file.len() as u64, some("Old"), some("Who")));
    }

    #[test]
    fn changed_bytes_and_odd_frames_are_understood() {
        let changed = [frame("TIT2", 0, b"\x01\xff\xfe\xc9\0"), frame("TPE1", 0, b"\0Who")].concat();
        let changed: Vec<u8> = changed.iter().flat_map(|b| if *b == 0xff { vec![0xff, 0] } else { vec![*b] }).collect();
        assert_eq!(head(&tag(3, 0x80, &changed)).1, some("É"));
        let said_again = frame("TIT2", 3, b"\0\0\0\x05\x01\xff\0\xfe\xc9\0");
        assert_eq!(head(&tag(4, 0, &said_again)).1, some("É"));
        assert_eq!(head(&tag(3, 0, &frame("TIT2", 0x80, b"\0zip"))).1, None);
        let more = [&[0, 0, 0, 6, 0, 0, 0, 0, 0, 0], frame("TIT2", 0, b"\0After").as_slice()].concat();
        assert_eq!(head(&tag(3, 0x40, &more)).1, some("After"));
    }

    #[test]
    fn several_tags_are_passed_and_the_first_text_stays() {
        let one = tag(3, 0, &frame("TIT2", 0, b"\0One"));
        let two = tag(4, 0, &[frame("TIT2", 0, b"\0Two"), frame("TPE1", 0, b"\0Who")].concat());
        assert_eq!(head(&[one, two.clone(), b"sound".to_vec()].concat()).1, some("One"));
        assert_eq!(head(&[two, vec![0; 50]].concat()).0, 10 + 14 + 14);
        assert_eq!(head(b"sound that is long enough").0, 0);
        assert_eq!(head(b"ID3"), (0, None, None));
    }

    /// A chapter in a chapter, a chain of tables, and one text made of millions: nothing of it is kept.
    #[test]
    fn what_would_take_the_stack_or_the_memory_is_stepped_over() {
        let mut chapter = Vec::new();
        for _ in 0..2_000 {
            chapter = frame("CHAP", 0, &[b"a\0".as_slice(), &[0; 16], &chapter].concat());
        }
        let chain: Vec<u8> = (0..100_000).flat_map(|i| frame("CTOC", 0, format!("{i}\0\x03\x01{}\0", i + 1).as_bytes())).collect();
        let texts = frame("TPE1", 0, &vec![0; 8 << 20]);
        for frames in [chapter, chain, texts] {
            let file = tag(3, 0, &frames);
            let start = std::time::Instant::now();
            assert_eq!(head(&file), (file.len() as u64, None, None));
            assert!(start.elapsed().as_secs() < 2);
        }
    }

    #[test]
    fn the_short_tag_at_the_end_is_read() {
        let mut file = vec![1; 300];
        let mut tag = [0; 128];
        tag[..6].copy_from_slice(b"TAGOne");
        tag[33..36].copy_from_slice(b"Who");
        file.extend(tag);
        let read = |file: &[u8]| read_tail(&mut Cursor::new(file), file.len() as u64).unwrap();
        assert_eq!((read(&file).title, read(&file).artist), (some("One"), some("Who")));
        assert_eq!(read(&file[..300]), About::default());
        assert_eq!(read(b"TAG"), About::default());
    }
}
