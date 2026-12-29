//! The one sound track of an `.m4a`, its title and its artist. symphonia 0.6.1 copies the name of a
//! tag for each of its values and each fragment for each track, so a small file can take
//! gigabytes: it is given a file made again around the sound, with one track and nothing else.

use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};

use super::tags::{clean, About};

/// Atoms looked at in one place.
const ATOMS_MAX: usize = 1_000;
/// The tables of a track: about twenty hours of sound.
const TRACK_MAX: u64 = 12 << 20;
const TEXT_MAX: u64 = 1_024;
/// The shortest start a file can have, so no sound is lost under this one.
pub const HEAD: u64 = 24;

pub struct Mp4Moov {
    /// In place of the first [`HEAD`] bytes: all that follows of the file is sound.
    pub head: Vec<u8>,
    /// Goes after the file: how to read that sound, which keeps its place.
    pub tail: Vec<u8>,
    pub about: About,
}

struct Atom {
    kind: [u8; 4],
    at: u64,
    end: u64,
}

fn bad(what: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("mp4: {what}"))
}

fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32 + 8).to_be_bytes(), kind.as_slice(), body].concat()
}

/// Reads what the `.m4a` that takes `start..len` says of its sound.
pub fn read(from: &mut (impl Read + Seek), start: u64, len: u64) -> Result<Mp4Moov> {
    let moov = find(from, start, len, b"moov")?.ok_or_else(|| bad("no moov"))?;
    let sound = u32::try_from((len - start).saturating_sub(HEAD - 8)).map_err(|_| bad("too long"))?;
    let mut track = None;
    for trak in atoms(from, moov.at, moov.end)?.into_iter().filter(|a| &a.kind == b"trak") {
        if is_sound(from, &trak)? {
            track = Some(trak);
            break;
        }
    }
    let track = track.ok_or_else(|| bad("no sound"))?;
    if track.end - track.at > TRACK_MAX {
        return Err(bad("tables out of all measure"));
    }
    let mut body = Vec::new();
    from.seek(SeekFrom::Start(track.at))?;
    from.by_ref().take(track.end - track.at).read_to_end(&mut body)?;
    // Version 0, a thousandth of a second, and no length: that of the track is the one asked for.
    let mut whole = [0; 100];
    whole[12..16].copy_from_slice(&1_000u32.to_be_bytes());
    let head = [atom(b"ftyp", b"M4A \0\0\0\0"), sound.to_be_bytes().to_vec(), b"mdat".to_vec()].concat();
    let tail = atom(b"moov", &[atom(b"mvhd", &whole), atom(b"trak", &body)].concat());
    // Damaged tags don't stop the sound.
    Ok(Mp4Moov { head, tail, about: tags(from, &moov).unwrap_or_default() })
}

/// The atoms that follow each other in `at..end`, up to one that lies.
fn atoms(from: &mut (impl Read + Seek), mut at: u64, end: u64) -> Result<Vec<Atom>> {
    let mut found = Vec::new();
    while found.len() < ATOMS_MAX && end.saturating_sub(at) >= 8 {
        let mut head = [0; 16];
        from.seek(SeekFrom::Start(at))?;
        from.read_exact(&mut head[..8])?;
        let mut body = 8;
        let size = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => end - at,
            1 if end - at >= 16 => {
                from.read_exact(&mut head[8..])?;
                body = 16;
                head[8..].iter().fold(0, |n, b| n << 8 | u64::from(*b))
            }
            size => u64::from(size),
        };
        if size < body || size > end - at {
            break;
        }
        found.push(Atom { kind: [head[4], head[5], head[6], head[7]], at: at + body, end: at + size });
        at += size;
    }
    Ok(found)
}

fn find(from: &mut (impl Read + Seek), at: u64, end: u64, kind: &[u8; 4]) -> Result<Option<Atom>> {
    Ok(atoms(from, at, end)?.into_iter().find(|a| &a.kind == kind))
}

/// Up to `most` bytes of an atom, from `skip` on.
fn bytes(from: &mut (impl Read + Seek), atom: &Atom, skip: u64, most: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.seek(SeekFrom::Start(atom.at + skip))?;
    from.by_ref().take((atom.end - atom.at).saturating_sub(skip).min(most)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn is_sound(from: &mut (impl Read + Seek), trak: &Atom) -> Result<bool> {
    let Some(mdia) = find(from, trak.at, trak.end, b"mdia")? else {
        return Ok(false);
    };
    let Some(hdlr) = find(from, mdia.at, mdia.end, b"hdlr")? else {
        return Ok(false);
    };
    Ok(bytes(from, &hdlr, 8, 4)? == b"soun")
}

fn tags(from: &mut (impl Read + Seek), moov: &Atom) -> Result<About> {
    let mut about = About::default();
    let Some(udta) = find(from, moov.at, moov.end, b"udta")? else {
        return Ok(about);
    };
    let Some(meta) = find(from, udta.at, udta.end, b"meta")? else {
        return Ok(about);
    };
    // QuickTime leaves out the version.
    let version = if bytes(from, &meta, 4, 4)? == b"hdlr" { 0 } else { 4 };
    let Some(list) = find(from, meta.at + version, meta.end, b"ilst")? else {
        return Ok(about);
    };
    for tag in atoms(from, list.at, list.end)? {
        let into = match &tag.kind {
            b"\xa9nam" => &mut about.title,
            b"\xa9ART" => &mut about.artist,
            _ => continue,
        };
        if into.is_none() {
            if let Some(data) = find(from, tag.at, tag.end, b"data")? {
                // What kind of text, and of where, comes first: it is always UTF-8 here.
                *into = clean(&String::from_utf8_lossy(&bytes(from, &data, 8, TEXT_MAX)?));
            }
        }
    }
    Ok(about)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn trak(kind: &[u8; 4], more: &[u8]) -> Vec<u8> {
        let hdlr = atom(b"hdlr", &[&[0; 8], kind.as_slice()].concat());
        atom(b"trak", &[atom(b"mdia", &hdlr), more.to_vec()].concat())
    }

    fn tag(kind: &[u8; 4], text: &str) -> Vec<u8> {
        atom(kind, &atom(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0], text.as_bytes()].concat()))
    }

    fn file(moov: &[Vec<u8>]) -> Vec<u8> {
        [atom(b"ftyp", &[0; 8]), atom(b"mdat", b"sound"), atom(b"moov", &moov.concat())].concat()
    }

    fn of(file: &[u8]) -> Result<Mp4Moov> {
        read(&mut Cursor::new(file), 0, file.len() as u64)
    }

    #[test]
    fn only_the_first_sound_track_is_left() {
        let list = atom(b"ilst", &[tag(b"\xa9ART", "Who"), tag(b"\xa9nam", "Été"), tag(b"\xa9ART", "Else")].concat());
        for version in [vec![0; 4], atom(b"hdlr", &[0; 24])] {
            let udta = atom(b"udta", &atom(b"meta", &[version, list.clone()].concat()));
            let bytes = file(&[atom(b"mvex", b""), trak(b"text", b""), trak(b"soun", b"1"), udta, trak(b"soun", b"2")]);
            let made = of(&bytes).unwrap();
            assert_eq!(made.head.len() as u64, HEAD);
            let all = [&made.head, &bytes[HEAD as usize..], &made.tail].concat();
            let kinds = |atoms: Vec<Atom>| atoms.iter().map(|a| a.kind).collect::<Vec<_>>();
            let mut whole = Cursor::new(&all);
            assert_eq!(kinds(atoms(&mut whole, 0, all.len() as u64).unwrap()), [*b"ftyp", *b"mdat", *b"moov"]);
            let moov = find(&mut whole, 0, all.len() as u64, b"moov").unwrap().unwrap();
            assert_eq!(kinds(atoms(&mut whole, moov.at, moov.end).unwrap()), [*b"mvhd", *b"trak"]);
            assert!(made.tail.ends_with(&trak(b"soun", b"1")));
            assert_eq!((made.about.title.as_deref(), made.about.artist.as_deref()), (Some("Été"), Some("Who")));
        }
    }

    #[test]
    fn lying_atoms_end() {
        assert!(of(b"").is_err());
        assert!(of(&file(&[trak(b"text", b"")])).is_err(), "no sound");
        assert!(of(&file(&[trak(b"soun", &vec![0; TRACK_MAX as usize])])).is_err(), "tables");
        assert!(of(&[atom(b"free", b"").repeat(ATOMS_MAX), file(&[trak(b"soun", b"")])].concat()).is_err());
        let mut lies = file(&[trak(b"soun", b"")]);
        let last = lies.len() as u32;
        lies.extend([0, 0, 0, 1].iter().chain(b"wide").chain(&[0xff; 8]));
        assert!(of(&lies).is_ok(), "what comes after {last} does not count");
        for size in [0u32, 1, 7, 8, u32::MAX] {
            lies[16..20].copy_from_slice(&size.to_be_bytes());
            assert!(of(&lies).is_err(), "{size}");
        }
    }
}
