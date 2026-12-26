//! The title in the `PARAM.SFO` a PSP game leaves in its save folder. The file may come from
//! another console: every place it gives is checked, and nothing past [`MAX`] is read.

use std::io::Read;
use std::path::Path;

pub(crate) const MAX: u64 = 64 * 1024;
const HEADER: usize = 20;
const ENTRY: usize = 16;

/// The name of the game, as its save says it.
pub fn title_in(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(MAX).read_to_end(&mut bytes).ok()?;
    title(&bytes)
}

fn title(sfo: &[u8]) -> Option<String> {
    text(sfo, "TITLE")
}

/// What `sfo` says of `name`.
pub(crate) fn text(sfo: &[u8], name: &str) -> Option<String> {
    if sfo.get(..4)? != b"\0PSF" {
        return None;
    }
    let (keys, data, count) = (long(sfo, 8)?, long(sfo, 12)?, long(sfo, 16)?);
    let entries = sfo.get(HEADER..)?.chunks_exact(ENTRY).take(count);
    for entry in entries {
        let key = sfo.get(keys.checked_add(short(entry, 0)?)?..)?;
        if key.strip_prefix(name.as_bytes()).is_none_or(|end| !end.starts_with(b"\0")) {
            continue;
        }
        let from = data.checked_add(long(entry, 12)?)?;
        let said = sfo.get(from..from.checked_add(long(entry, 4)?)?)?;
        let said = said.split(|b| *b == 0).next()?;
        let said = String::from_utf8_lossy(said).trim().to_string();
        return (!said.is_empty()).then_some(said);
    }
    None
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let b = bytes.get(at..at + 2)?;
    Some(usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let b = bytes.get(at..at + 4)?;
    usize::try_from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sfo(pairs: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut entries, mut keys, mut data) = (Vec::new(), Vec::new(), Vec::new());
        for (key, value) in pairs {
            entries.extend((keys.len() as u16).to_le_bytes());
            entries.extend(0x0204u16.to_le_bytes());
            for n in [value.len(), value.len(), data.len()] {
                entries.extend((n as u32).to_le_bytes());
            }
            keys.extend(key.bytes().chain([0]));
            data.extend(*value);
        }
        let keys_at = HEADER + entries.len();
        let mut out = b"\0PSF\x01\x01\0\0".to_vec();
        for n in [keys_at, keys_at + keys.len(), pairs.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        [out, entries, keys, data].concat()
    }

    #[test]
    fn the_title_is_read_whatever_is_beside_it() {
        let whole = sfo(&[
            ("SAVEDATA_TITLE", b"Slot 1\0"),
            ("TITLE", b"Lumines\0\0\0"),
            ("TITLE_0", b"other\0"),
        ]);
        assert_eq!(title(&whole).as_deref(), Some("Lumines"));
        assert_eq!(title(&sfo(&[("SAVEDATA_TITLE", b"Slot 1\0")])), None);
        assert_eq!(title(&sfo(&[("TITLE", b"\0\0")])), None);
    }

    #[test]
    fn a_broken_file_says_nothing_and_stops_nothing() {
        let whole = sfo(&[("TITLE", b"Lumines\0")]);
        for end in 0..whole.len() {
            assert_eq!(title(&whole[..end]), None, "cut at {end}");
        }
        for at in 4..whole.len() {
            let mut wrong = whole.clone();
            wrong[at] = 0xff;
            title(&wrong);
        }
        let far = [&whole[..8], &[0xff; 200][..]].concat();
        assert_eq!(title(&far), None);
        assert_eq!(title(b"not one at all, but long enough"), None);
    }
}
