//! The first pages of an `.ogg`: what its Vorbis sound is made of, its title and its artist.
//! symphonia 0.6.1 keeps every comment, a cover too, and never comes back from a file of two
//! tracks: it is given a start made again, with one track and no comment.

use std::io::{Cursor, Error, ErrorKind, Read, Result, Seek, SeekFrom};

use super::flac_head::comments;
use super::tags::About;

/// Before the sound: a cover is in there, a third larger than its own file.
const HEAD_MAX: u64 = 24 << 20;
const PAGE_HEAD: usize = 27;
const FIRST: u8 = 2;

pub struct OggHead {
    /// The start of an `.ogg` of one track that says nothing of itself.
    pub head: Vec<u8>,
    /// Where the sound starts in the file.
    pub sound: u64,
    pub about: About,
}

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("ogg: {what}"))
}

/// Reads the start of the `.ogg` that starts at `start`.
pub fn read(from: &mut (impl Read + Seek), start: u64) -> Result<OggHead> {
    let (mut at, mut head, mut packet, mut about) = (start, Vec::new(), Vec::new(), None);
    while at - start < HEAD_MAX {
        let mut page = vec![0; PAGE_HEAD];
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut page)?;
        if &page[..4] != b"OggS" {
            return Err(bad("no page"));
        }
        let sizes = PAGE_HEAD + usize::from(page[26]);
        page.resize(sizes, 0);
        from.read_exact(&mut page[PAGE_HEAD..])?;
        let whole = sizes + page[PAGE_HEAD..].iter().map(|size| usize::from(*size)).sum::<usize>();
        page.resize(whole, 0);
        from.read_exact(&mut page[sizes..])?;
        at += whole as u64;
        if head.is_empty() {
            match page[5] & FIRST != 0 {
                true if page[sizes..].starts_with(b"\x01vorbis") => head = page,
                true => {}
                false => return Err(bad("no Vorbis sound")),
            }
            continue;
        }
        if page[14..18] != head[14..18] {
            continue;
        }
        let mut body = &page[sizes..];
        for size in &page[PAGE_HEAD..sizes] {
            let (piece, rest) = body.split_at(usize::from(*size));
            packet.extend(piece);
            body = rest;
            if *size == 255 {
                continue;
            }
            let Some(about) = about else {
                if !packet.starts_with(b"\x03vorbis") {
                    return Err(bad("no comments"));
                }
                let size = packet.len() as u64 - 7;
                about = Some(comments(&mut Cursor::new(&packet), 7, size).unwrap_or_default());
                packet.clear();
                continue;
            };
            let track = [head[14], head[15], head[16], head[17]];
            head.extend(pages(track, &[b"\x03vorbis\0\0\0\0\0\0\0\0\x01", &packet]));
            return Ok(OggHead { head, sound: at, about });
        }
    }
    Err(bad("too much before the sound"))
}

/// Pages that hold `packets`, from the second of the track on.
fn pages(track: [u8; 4], packets: &[&[u8]]) -> Vec<u8> {
    let sizes: Vec<u8> = packets.iter().flat_map(|p| [vec![255; p.len() / 255], vec![(p.len() % 255) as u8]].concat()).collect();
    let bytes = packets.concat();
    let (mut out, mut bytes, mut goes_on) = (Vec::new(), &bytes[..], false);
    for (i, sizes) in sizes.chunks(255).enumerate() {
        let (body, rest) = bytes.split_at(sizes.iter().map(|size| usize::from(*size)).sum());
        bytes = rest;
        // The time at the end of the last packet that ends here, if one does.
        let time = if sizes.iter().any(|size| *size < 255) { 0i64 } else { -1 };
        let mut page = [b"OggS\0", [u8::from(goes_on)].as_slice(), &time.to_le_bytes(), &track, &(i as u32 + 1).to_le_bytes(), &[0; 4], &[sizes.len() as u8], sizes, body].concat();
        let sum = sum(&page);
        page[22..26].copy_from_slice(&sum.to_le_bytes());
        out.extend(page);
        goes_on = sizes.last() == Some(&255);
    }
    out
}

fn sum(page: &[u8]) -> u32 {
    page.iter().fold(0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte) << 24, |sum, _| sum << 1 ^ if sum >> 31 == 1 { 0x04c1_1db7 } else { 0 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(track: u8, what: &[u8]) -> Vec<u8> {
        let mut page = pages([track; 4], &[what]);
        page[5] = FIRST;
        page
    }

    fn of(file: &[u8]) -> Result<OggHead> {
        read(&mut Cursor::new(file), 0)
    }

    #[test]
    fn the_comments_and_the_other_track_are_left_out() {
        let text = |t: &str| [&(t.len() as u32).to_le_bytes(), t.as_bytes()].concat();
        let cover = format!("COVER={}", "x".repeat(5_000_000));
        let said = [b"\x03vorbis\0\0\0\0\x03\0\0\0".to_vec(), text("ARTIST=Who"), text(&cover), text("title=Été")].concat();
        let made = vec![5; 70_000];
        let one = first(1, b"\x01vorbis how");
        let file = [first(2, b"fishead"), one.clone(), pages([2; 4], &[b"other"]), pages([1; 4], &[&said, &made]), b"sound".to_vec()].concat();
        let head = of(&file).unwrap();
        assert_eq!(&file[head.sound as usize..], b"sound");
        assert_eq!((head.about.title.as_deref(), head.about.artist.as_deref()), (Some("Été"), Some("Who")));
        assert_eq!(head.head, [one.clone(), pages([1; 4], &[b"\x03vorbis\0\0\0\0\0\0\0\0\x01", &made])].concat());
        // It reads its own work.
        assert_eq!(of(&head.head).unwrap().head, head.head);
    }

    #[test]
    fn a_page_is_summed_as_in_a_real_file() {
        let real = include_bytes!("../../tests/fixtures/music/tone.ogg");
        let end = PAGE_HEAD + usize::from(real[26]) + 30;
        let mut page = real[..end].to_vec();
        page[22..26].fill(0);
        assert_eq!(sum(&page).to_le_bytes(), real[22..26]);
    }

    #[test]
    fn a_lying_start_ends() {
        let one = first(1, b"\x01vorbis how");
        assert!(of(b"").is_err());
        assert!(of(&pages([1; 4], &[b"\x01vorbis"])).is_err(), "not a first page");
        assert!(of(&[one.clone(), pages([1; 4], &[b"no comments", b""])].concat()).is_err());
        assert!(of(&[one.clone(), pages([1; 4], &[b"\x03vorbis"])].concat()).is_err(), "cut");
        let endless = pages([1; 4], &[&vec![0; HEAD_MAX as usize + 70_000]]);
        assert!(of(&[one, endless].concat()).is_err());
    }
}
