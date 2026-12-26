//! The files of a booklet's pages are the player's: what is read of them, what is refused before
//! a pixel is decoded, and the thread that reads them.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slot::booklet::{read_page, Page, Reader, Trouble, PAGE_BYTES_MAX};
use slot_ui::BOOKLET_SIDE;

const RED: [u8; 4] = [220, 30, 40, 255];

fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
    out
}

fn webp(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(rgba, w, h, image_webp::ColorType::Rgba8)
        .unwrap();
    out
}

/// An Exif that says only how the camera was held.
fn exif(turned: u16) -> Vec<u8> {
    let mut body = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    body.extend(turned.to_be_bytes());
    body.extend([0; 6]);
    body
}

/// A grey baseline JPEG of `w` by `h`, all of one mid grey: every block is the same few bits.
fn jpeg(w: u16, h: u16, turned: Option<u16>) -> Vec<u8> {
    jpeg_of(1, w, h, turned)
}

/// The same of 1 or 3 `parts`: a grey, or a light and two colours.
fn jpeg_of(parts: u8, w: u16, h: u16, turned: Option<u16>) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    if let Some(turned) = turned {
        let mut body = b"Exif\0\0".to_vec();
        body.extend(exif(turned));
        out.extend([0xFF, 0xE1]);
        out.extend((body.len() as u16 + 2).to_be_bytes());
        out.extend(body);
    }
    out.extend([0xFF, 0xDB, 0, 67, 0]);
    out.extend([1; 64]);
    out.extend([0xFF, 0xC0, 0, 8 + 3 * parts, 8]);
    out.extend(h.to_be_bytes());
    out.extend(w.to_be_bytes());
    out.push(parts);
    out.extend((1..=parts).flat_map(|n| [n, 0x11, 0]));
    // One code each: no change of level, then the end of the block.
    for class in [0x00, 0x10] {
        out.extend([0xFF, 0xC4, 0, 20, class, 1]);
        out.extend([0; 15]);
        out.push(0);
    }
    out.extend([0xFF, 0xDA, 0, 6 + 2 * parts, parts]);
    out.extend((1..=parts).flat_map(|n| [n, 0]));
    out.extend([0, 63, 0]);
    let blocks = usize::from(w.div_ceil(8)) * usize::from(h.div_ceil(8)) * usize::from(parts);
    // Two bits a block, both 0; the last byte is filled with 1s.
    out.extend(vec![0; blocks / 4]);
    if blocks % 4 > 0 {
        out.push(0xFF >> (blocks % 4 * 2));
    }
    out.extend([0xFF, 0xD9]);
    out
}

fn file(d: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = d.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn read(bytes: &[u8]) -> Result<Page, Trouble> {
    let d = tempfile::tempdir().unwrap();
    read_page(&file(d.path(), "1.jpg", bytes))
}

fn page(bytes: &[u8]) -> Page {
    read(bytes).unwrap_or_else(|t| panic!("not read: {t:?}"))
}

fn trouble(bytes: &[u8]) -> Trouble {
    let Err(trouble) = read(bytes) else { panic!("the page was read") };
    trouble
}

type Claiming<'a> = &'a dyn Fn(u32, u32) -> Vec<u8>;

#[test]
fn the_three_kinds_are_read_whatever_the_name_says() {
    let px = RED.repeat(6 * 4);
    for bytes in [png(6, 4, &px), webp(6, 4, &px)] {
        let page = page(&bytes);
        assert_eq!((page.w, page.h), (6, 4));
        assert_eq!(page.rgba, px);
    }
    let page = page(&jpeg(20, 12, None));
    assert_eq!((page.w, page.h), (20, 12));
    assert!(page.rgba.chunks(4).all(|p| p == [128, 128, 128, 255]), "{:?}", &page.rgba[..4]);
}

#[test]
fn a_photo_is_turned_the_way_the_camera_was_held() {
    let mut held = Vec::new();
    let mut e = image_webp::WebPEncoder::new(&mut held);
    e.set_exif_metadata(exif(6));
    e.encode(&RED.repeat(20 * 12), 20, 12, image_webp::ColorType::Rgba8).unwrap();
    for bytes in [jpeg(20, 12, Some(6)), held] {
        let page = read(&bytes).ok().unwrap();
        assert_eq!((page.w, page.h), (12, 20));
    }
}

#[test]
fn a_page_with_no_see_through_keeps_its_colours() {
    let mut plain = Vec::new();
    let e = image_webp::WebPEncoder::new(&mut plain);
    e.encode(&[220, 30, 40, 1, 2, 3], 2, 1, image_webp::ColorType::Rgb8).unwrap();
    assert_eq!(read(&plain).ok().unwrap().rgba, [220, 30, 40, 255, 1, 2, 3, 255]);
    let page = page(&jpeg_of(3, 20, 12, None));
    assert_eq!((page.w, page.h), (20, 12));
    assert!(page.rgba.chunks(4).all(|p| p == [128, 128, 128, 255]), "{:?}", &page.rgba[..4]);
}

#[test]
fn what_is_see_through_shows_white_paper() {
    let px = [0, 0, 0, 0, 0, 0, 0, 255];
    for bytes in [png(2, 1, &px), webp(2, 1, &px)] {
        assert_eq!(read(&bytes).ok().unwrap().rgba, [255, 255, 255, 255, 0, 0, 0, 255]);
    }
}

#[test]
fn a_side_past_the_most_kept_is_brought_down_to_it() {
    let (w, h) = (BOOKLET_SIDE + 952, 30);
    let page = read(&png(w, h, &RED.repeat((w * h) as usize))).ok().unwrap();
    assert_eq!((page.w, page.h), (BOOKLET_SIDE, 20));
    let page = read(&jpeg(4096, 5000 - 904, None)).ok().unwrap();
    assert_eq!((page.w, page.h), (BOOKLET_SIDE, BOOKLET_SIDE));
}

/// The bytes on the card, before any of them is read.
#[test]
fn a_file_past_the_most_is_too_big_and_one_at_the_most_is_not() {
    let d = tempfile::tempdir().unwrap();
    let path = file(d.path(), "1.png", &png(1, 1, &RED));
    let grow = |to| std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(to).unwrap();
    grow(PAGE_BYTES_MAX);
    assert!(read_page(&path).is_ok());
    grow(PAGE_BYTES_MAX + 1);
    assert_eq!(read_page(&path).err(), Some(Trouble::TooBig));
}

/// Headers alone, with no pixel after them: only the size they claim can say "too big".
#[test]
fn a_picture_that_claims_too_much_is_refused_on_its_header() {
    let of_png = |w: u32, h: u32| {
        let mut bytes = png(1, 1, &RED);
        bytes[16..20].copy_from_slice(&w.to_be_bytes());
        bytes[20..24].copy_from_slice(&h.to_be_bytes());
        bytes
    };
    let of_jpeg = |w: u32, h: u32| jpeg_claiming(w as u16, h as u16);
    let of_webp = |w: u32, h: u32| {
        let mut bytes = webp(1, 1, &RED);
        // The lossless header: a byte of signature, then 14 bits a side, each less one.
        let at = bytes.windows(4).position(|b| b == b"VP8L").unwrap() + 9;
        let bits = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) & !0x0FFF_FFFF;
        bytes[at..at + 4].copy_from_slice(&(bits | (w - 1) | ((h - 1) << 14)).to_le_bytes());
        bytes
    };
    let kinds: [(&str, Claiming); 3] =
        [("png", &of_png), ("jpeg", &of_jpeg), ("webp", &of_webp)];
    for (kind, claiming) in kinds {
        // One side, the other, then the two together: 4097 x 4096 is one row past the most.
        for (w, h) in [(8193, 1), (1, 8193), (4096, 4097)] {
            assert_eq!(trouble(&claiming(w, h)), Trouble::TooBig, "{kind} {w}x{h}");
        }
        for (w, h) in [(0, 5), (5, 0)] {
            if kind != "webp" {
                assert_eq!(trouble(&claiming(w, h)), Trouble::Damaged, "{kind} {w}x{h}");
            }
        }
        // At the most, it is the pixels that are missing.
        if let Err(why) = read(&claiming(8192, 2)) {
            assert_eq!(why, Trouble::Damaged, "{kind}");
        }
    }
}

fn jpeg_claiming(w: u16, h: u16) -> Vec<u8> {
    let mut bytes = jpeg(8, 8, None);
    let at = bytes.windows(2).position(|b| b == [0xFF, 0xC0]).unwrap() + 5;
    bytes[at..at + 2].copy_from_slice(&h.to_be_bytes());
    bytes[at + 2..at + 4].copy_from_slice(&w.to_be_bytes());
    bytes
}

#[test]
fn a_damaged_file_is_said_so_and_never_panics() {
    let px = RED.repeat(64);
    let whole = [png(8, 8, &px), webp(8, 8, &px), jpeg(16, 16, Some(6))];
    assert_eq!(trouble(b""), Trouble::Damaged);
    assert_eq!(trouble(b"\xFF\xD8"), Trouble::Damaged);
    assert_eq!(trouble(b"RIFF"), Trouble::Damaged);
    assert_eq!(trouble(b"\x89PNG\r\n\x1a\n"), Trouble::Damaged);
    assert_eq!(trouble(b"GIF89a and the rest"), Trouble::Damaged);
    assert_eq!(trouble(&[b'x'; 64]), Trouble::Damaged, "its text is no size");
    for bytes in whole {
        // Cut anywhere, or one byte changed anywhere: read or refused, nothing else.
        for at in 0..bytes.len() {
            let _ = read(&bytes[..at]);
            let mut other = bytes.clone();
            other[at] ^= 0xFF;
            let _ = read(&other);
        }
    }
}

#[test]
fn a_folder_or_a_missing_file_is_damaged() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(read_page(d.path()).err(), Some(Trouble::Damaged));
    assert_eq!(read_page(&d.path().join("gone.png")).err(), Some(Trouble::Damaged));
}

fn wait(reader: &Reader, page: &Path, room: (u32, u32)) -> Result<Page, Trouble> {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(read) = reader.poll(page, room) {
            return read;
        }
        assert!(Instant::now() < end, "the page never came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_page_comes_to_the_size_of_its_room_and_a_bad_one_stops_nothing() {
    let d = tempfile::tempdir().unwrap();
    let good = file(d.path(), "1.png", &png(40, 20, &RED.repeat(800)));
    let bad = file(d.path(), "2.png", b"nothing");
    let last = file(d.path(), "3.png", &png(4, 4, &RED.repeat(16)));
    let reader = Reader::spawn();
    reader.ask(good.clone(), Some(bad.clone()), (10, 10));
    let page = wait(&reader, &good, (10, 10)).ok().unwrap();
    assert_eq!((page.w, page.h), (10, 5));
    reader.ask(bad.clone(), Some(last.clone()), (10, 10));
    assert_eq!(wait(&reader, &bad, (10, 10)).err(), Some(Trouble::Damaged));
    reader.ask(last.clone(), None, (10, 10));
    let page = wait(&reader, &last, (10, 10)).ok().unwrap();
    assert_eq!((page.w, page.h), (4, 4), "a small page is not made larger");
}

/// The next page is read before it is asked for: its file may go, it is still there.
#[test]
fn one_page_is_read_ahead() {
    let d = tempfile::tempdir().unwrap();
    let pages = ["1.png", "2.png"].map(|n| file(d.path(), n, &png(4, 4, &RED.repeat(16))));
    let reader = Reader::spawn();
    reader.ask(pages[0].clone(), Some(pages[1].clone()), (4, 4));
    assert!(wait(&reader, &pages[0], (4, 4)).is_ok());
    // Asked for again, it comes once the thread is done with the one ahead.
    reader.ask(pages[0].clone(), Some(pages[1].clone()), (4, 4));
    assert!(wait(&reader, &pages[0], (4, 4)).is_ok());
    std::fs::remove_file(&pages[1]).unwrap();
    reader.ask(pages[1].clone(), None, (4, 4));
    assert!(wait(&reader, &pages[1], (4, 4)).is_ok(), "the next page was not read ahead");
}

/// Leafed through fast, a page answers for itself only: what was read for the ones before is dropped.
#[test]
fn a_page_or_a_size_no_longer_wanted_is_not_shown() {
    let d = tempfile::tempdir().unwrap();
    let one = file(d.path(), "1.png", &png(8, 8, &RED.repeat(64)));
    let two = file(d.path(), "2.png", &png(6, 6, &RED.repeat(36)));
    let reader = Reader::spawn();
    let asks = [(&one, (8, 8)), (&one, (4, 4)), (&two, (4, 4)), (&two, (2, 2))];
    for (page, room) in asks {
        reader.ask(page.clone(), None, room);
        // Long enough for its answer to be there, unread.
        std::thread::sleep(Duration::from_millis(300));
    }
    let page = wait(&reader, &two, (2, 2)).ok().unwrap();
    assert_eq!((page.w, page.h), (2, 2));
    reader.ask(one.clone(), None, (8, 8));
    std::thread::sleep(Duration::from_millis(300));
    reader.ask(two.clone(), None, (8, 8));
    let page = wait(&reader, &two, (8, 8)).ok().unwrap();
    assert_eq!((page.w, page.h), (6, 6), "the page before");
}

/// Two pages are held at most, 16 MB each: one left behind is read again.
#[test]
fn a_page_left_behind_is_let_go() {
    let d = tempfile::tempdir().unwrap();
    let pages = ["1.png", "2.png"].map(|n| file(d.path(), n, &png(4, 4, &RED.repeat(16))));
    let reader = Reader::spawn();
    for page in &pages {
        reader.ask(page.clone(), None, (4, 4));
        assert!(wait(&reader, page, (4, 4)).is_ok());
    }
    std::fs::remove_file(&pages[0]).unwrap();
    reader.ask(pages[0].clone(), None, (4, 4));
    assert!(wait(&reader, &pages[0], (4, 4)).is_err(), "still held");
}
