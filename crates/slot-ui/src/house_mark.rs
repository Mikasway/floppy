//! Whether a label picture is one Floppy made (a logo on its ground, or a printed title): such a
//! PNG carries the `slot-label` text chunk `house_label` writes, right after its header. It is
//! drawn for its cart's well and fills it, where a real label's scan is shown whole
//! (`label_whole`).

use std::io::Read;
use std::path::Path;

/// The bytes of a label read to find the mark: the signature, the header and the mark's chunk
/// fit in well under this; a scan's own chunks before its pixels (a colour profile) may not,
/// and a scan carries no mark anyway.
const READ: u64 = 4096;

/// The mark's keyword, and the NUL that ends a keyword.
const MARK: &[u8] = b"slot-label\0";

/// Whether the file at `path` is a label Floppy made. Reads at most `READ` bytes; the open does
/// not wait (a FIFO in place of a label).
pub fn is_house_label(path: &Path) -> bool {
    let Ok(file) = crate::plain_file::open(path) else {
        return false;
    };
    let mut head = Vec::new();
    if file.take(READ).read_to_end(&mut head).is_err() {
        return false;
    }
    marked(&head)
}

/// Whether the start of a PNG holds the mark before its pixels.
fn marked(png: &[u8]) -> bool {
    if png.len() < 8 || png[..8] != *b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    let mut at = 8usize;
    while let Some(head) = png.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        if kind == b"IDAT" || kind == b"IEND" {
            return false;
        }
        let Some(data) = at.checked_add(8).and_then(|s| png.get(s..s.checked_add(len)?)) else {
            return false;
        };
        if kind == b"tEXt" && data.starts_with(MARK) {
            return true;
        }
        let Some(next) = at.checked_add(12).and_then(|n| n.checked_add(len)) else {
            return false;
        };
        at = next;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(text: Option<(&str, &str)>) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 4, 2);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            if let Some((key, value)) = text {
                enc.add_text_chunk(key.into(), value.into()).unwrap();
            }
            enc.write_header()
                .unwrap()
                .write_image_data(&[0u8; 24])
                .unwrap();
        }
        out
    }

    #[test]
    fn a_made_label_is_marked() {
        let made = crate::house_label::text_png(&[9u8; 4 * 3 * 4], 4, 3, [1, 2, 3]);
        assert!(marked(&made));
        assert!(marked(&png(Some(("slot-label", "logo 112233")))));
    }

    #[test]
    fn a_scan_is_not() {
        assert!(!marked(&png(None)));
        assert!(!marked(&png(Some(("Comment", "slot-label")))));
        assert!(!marked(&png(Some(("slot-labels", "x")))));
        assert!(!marked(b"not a png"));
    }

    #[test]
    fn a_cut_or_broken_file_is_not() {
        let made = png(Some(("slot-label", "logo 112233")));
        assert!(!marked(&made[..40]));
        let mut huge = made.clone();
        huge[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(!marked(&huge));
    }

    #[test]
    fn the_file_is_read_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let (made, scan) = (dir.path().join("made.png"), dir.path().join("scan.png"));
        std::fs::write(&made, png(Some(("slot-label", "text 112233")))).unwrap();
        std::fs::write(&scan, png(None)).unwrap();
        assert!(is_house_label(&made));
        assert!(!is_house_label(&scan));
        assert!(!is_house_label(&dir.path().join("none.png")));
    }

    #[test]
    fn a_mark_past_the_bytes_read_is_not_seen() {
        // A private chunk as long as the whole read pushes the mark out of reach.
        let plain = png(None);
        let mut long = plain[..33].to_vec();
        let filler = vec![0u8; READ as usize];
        long.extend_from_slice(&(filler.len() as u32).to_be_bytes());
        long.extend_from_slice(b"prVt");
        long.extend_from_slice(&filler);
        long.extend_from_slice(&[0; 4]);
        let mark = png(Some(("slot-label", "logo 112233")));
        long.extend_from_slice(&mark[33..]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.png");
        std::fs::write(&path, &long).unwrap();
        assert!(!is_house_label(&path));
    }
}
