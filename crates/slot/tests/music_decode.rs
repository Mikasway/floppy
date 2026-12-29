//! The reader of `.mp3`, `.flac`, `.ogg` and `.m4a`, on good files and on those a card can hold:
//! cut, damaged, lying. The four sounds were made for these tests: 440 Hz, loud on the left alone.

use std::io::Cursor;
use std::panic::catch_unwind;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slot::music::decode::Coded;
use slot::music::source::{about, Source};
use slot::music::tags::clean;

/// Each with its frames.
const KINDS: [(&str, usize); 4] = [("mp3", 66_150), ("flac", 22_050), ("ogg", 66_150), ("m4a", 66_150)];

fn path(kind: &str) -> PathBuf {
    PathBuf::from(format!("{}/tests/fixtures/music/tone.{kind}", env!("CARGO_MANIFEST_DIR")))
}

fn file(kind: &str) -> Vec<u8> {
    std::fs::read(path(kind)).unwrap()
}

fn open(file: Vec<u8>, from_ms: u64) -> std::io::Result<Coded> {
    Coded::open(Cursor::new(file), from_ms, Arc::default())
}

fn other(name: &str) -> Vec<u8> {
    std::fs::read(path("").with_file_name(name)).unwrap()
}

fn rest(coded: &mut Coded) -> std::io::Result<Vec<i16>> {
    let (mut sound, mut piece) = (Vec::new(), Vec::new());
    loop {
        coded.read(882, &mut piece)?;
        assert!(piece.len() <= 2 * 882, "the ring has room for one piece, no more");
        if piece.is_empty() {
            return Ok(sound);
        }
        sound.extend(&piece);
    }
}

fn all(file: Vec<u8>) -> std::io::Result<Vec<i16>> {
    rest(&mut open(file, 0)?)
}

/// An `.m4a` ends on a whole block, an `.mp3` that does not say its length on a whole frame.
fn near(got: usize, frames: usize) -> bool {
    got.abs_diff(frames) <= 3 * 1_024
}

#[test]
fn every_format_comes_out_as_stereo_and_says_what_it_is() {
    for (kind, frames) in KINDS {
        let mut coded = open(file(kind), 0).unwrap();
        assert_eq!(coded.rate(), 44_100, "{kind}");
        let sound = rest(&mut coded).unwrap();
        assert!(near(sound.len() / 2, frames), "{kind}: {} frames", sound.len() / 2);
        let peak = |side: usize| {
            let middle = &sound[sound.len() / 4 * 2..sound.len() / 8 * 6];
            middle.chunks_exact(2).map(|f| f[side].unsigned_abs()).max().unwrap()
        };
        assert!((14_000..19_000).contains(&peak(0)), "{kind}: left {}", peak(0));
        assert!((800..3_000).contains(&peak(1)), "{kind}: right {}", peak(1));
        let said = coded.about();
        assert_eq!((said.title.as_deref(), said.artist.as_deref()), (Some("Été à la mer"), Some("Floppy")), "{kind}");
        let ms = said.ms.expect(kind);
        assert!(ms.abs_diff(frames as u64 * 1000 / 44_100) < 60, "{kind}: {ms} ms");
        assert_eq!(about(&path(kind)), *said, "{kind}");
    }
}

#[test]
fn it_starts_from_a_time_and_has_nothing_past_the_end() {
    for (kind, frames) in KINDS {
        let mut coded = open(file(kind), 300).unwrap();
        let left = rest(&mut coded).unwrap().len() / 2;
        assert!(near(left, frames - 13_230), "{kind}: {left} frames after 300 ms");
        for ms in [60_000, u64::MAX] {
            let sound = open(file(kind), ms).and_then(|mut c| rest(&mut c));
            assert!(sound.map_or(true, |s| s.is_empty()), "{kind}: {ms}");
        }
    }
}

/// Half of it at four times the rate of the other: neither its length nor a place in it can be
/// told from its size.
#[test]
fn an_mp3_whose_rate_varies_is_heard_whole_and_from_the_right_place() {
    let whole = all(other("two-rates.mp3")).unwrap().len() / 2;
    assert!((2 * 44_100..2 * 44_100 + 6_000).contains(&whole), "{whole}");
    for ms in [500, 1_000, 1_500, 1_900] {
        let left = rest(&mut open(other("two-rates.mp3"), ms).unwrap()).unwrap().len() / 2;
        assert!(near(left, whole - ms as usize * 441 / 10), "{ms}: {left} of {whole}");
    }
}

/// The first says its length, not that another follows.
#[test]
fn mp3s_put_one_after_the_other_are_heard_to_the_end() {
    let sound = all([file("mp3"), file("mp3")].concat()).unwrap();
    assert!(sound.len() / 2 > 2 * 66_150, "{}", sound.len() / 2);
}

/// symphonia alone never comes back from the first, and gives up on the second.
#[test]
fn a_file_of_several_tracks_goes_to_a_time() {
    for name in ["two-tracks.ogg", "two-tracks.m4a"] {
        let left = rest(&mut open(other(name), 500).unwrap()).unwrap().len() / 2;
        assert!(near(left, 22_050), "{name}: {left}");
    }
}

#[test]
fn it_stops_looking_once_no_one_listens() {
    let stop = Arc::new(AtomicBool::new(true));
    assert!(Coded::open(Cursor::new(file("mp3")), 0, stop).is_err());
}

/// Whatever is done to a file, it ends, in good time and without taking slot with it.
fn survives(kind: &str, what: &str, file: Vec<u8>, from_ms: u64) {
    let start = Instant::now();
    let _ = catch_unwind(|| open(file, from_ms).and_then(|mut c| rest(&mut c)));
    assert!(start.elapsed() < Duration::from_secs(10), "{kind}, {what}: {:?}", start.elapsed());
}

const HEAD: usize = 200;
const REST: usize = 60;

/// Every byte of its head, then one in so many.
fn places(len: usize) -> impl Iterator<Item = usize> {
    (0..HEAD).chain((HEAD..len).step_by(len / REST))
}

fn cut_and_damaged(kind: &str) {
    let good = file(kind);
    for at in places(good.len()) {
        survives(kind, &format!("cut at {at}"), good[..at].to_vec(), 0);
        for with in [0x00, 0xff, good[at] ^ 0x10] {
            let mut file = good.clone();
            file[at] = with;
            survives(kind, &format!("{with:#x} at {at}"), file, if with == 0 { 300 } else { 0 });
        }
    }
    let most = all(good[..good.len() / 4 * 3].to_vec()).map(|s| s.len()).unwrap_or(0);
    if kind != "m4a" {
        assert!(most > 0, "{kind}: a cut one plays as far as it goes");
    }
}

#[test]
fn a_cut_or_damaged_mp3_ends() {
    cut_and_damaged("mp3");
}

#[test]
fn a_cut_or_damaged_flac_ends() {
    cut_and_damaged("flac");
}

#[test]
fn a_cut_or_damaged_ogg_ends() {
    cut_and_damaged("ogg");
}

#[test]
fn a_cut_or_damaged_m4a_ends() {
    cut_and_damaged("m4a");
}

fn sized(id: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32 + 8).to_be_bytes(), id.as_slice(), bytes].concat()
}

/// What symphonia would keep of tags, many times their size, is bounded; a cover is not kept.
#[test]
fn what_holds_too_much_before_a_sound_is_refused() {
    let size = 60usize << 20;
    for (what, byte) in [("nothing", 0), ("noise", 0xff)] {
        assert!(all(vec![byte; size]).is_err(), "{what}");
    }
    assert!(all(Vec::new()).is_err());
    assert!(all(b"ID3".to_vec()).is_err());
    // A cover of 60 MB before an `.mp3` is stepped over.
    let mut covered = b"ID3\x03\0\0".to_vec();
    covered.extend([21, 14, 7, 0].map(|s| (size >> s & 0x7f) as u8));
    covered.resize(10 + size, 0);
    covered.extend(file("mp3"));
    assert_eq!(all(covered).unwrap(), all(file("mp3")).unwrap());
}

/// An `.m4a` of about 1 MB that symphonia alone takes gigabytes for: a long name said again for
/// each value of a tag, and every fragment counted for every track.
#[test]
fn an_m4a_can_not_swell() {
    let good = file("m4a");
    let at = good.windows(4).position(|w| w == b"moov").unwrap() - 4;
    let size = u32::from_be_bytes(good[at..at + 4].try_into().unwrap()) as usize;
    let moov = |more: &[u8]| sized(b"moov", &[&good[at + 8..at + size], more].concat());
    let made = |moov: Vec<u8>, last: &[u8]| {
        // Its place is left as it was, for the sound to keep its own.
        let mut file = good.clone();
        file[at + 4..at + 8].copy_from_slice(b"free");
        [file, moov, last.to_vec()].concat()
    };
    let values = sized(b"data", &[0; 9]).repeat(1_000);
    let tag = [sized(b"mean", &[0; 5]), sized(b"name", &vec![b'a'; 1 << 20]), values].concat();
    let list = sized(b"ilst", &sized(b"----", &tag));
    let tagged = sized(b"udta", &sized(b"meta", &[&[0; 4], list.as_slice()].concat()));
    let fragments = sized(b"moof", &sized(b"mfhd", &[0; 8])).repeat(20_000);
    let fragmented = [sized(b"trak", &[]).repeat(900), sized(b"mvex", &sized(b"trex", &[0; 24]).repeat(900))].concat();
    let sound = all(good.clone()).unwrap();
    assert_eq!(all(made(moov(&tagged), b"")).unwrap(), sound);
    assert_eq!(all(made(moov(&fragmented), &fragments)).unwrap(), sound);
}

#[test]
fn a_file_is_read_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    assert!(matches!(Source::open(&put("a.MP3", &file("mp3")), 0, Arc::default()), Ok(Source::Coded(_))));
    assert!(Source::open(&put("a.wav", &file("mp3")), 0, Arc::default()).is_err());
    assert_eq!(about(&put("b.ogg", b"no sound")), Default::default());
    assert_eq!(about(&dir.path().join("none.flac")), Default::default());
}

#[test]
fn a_title_is_one_line_that_can_be_drawn() {
    assert_eq!(clean(" Two\nlines\0 ").as_deref(), Some("Two lines"));
    assert_eq!(clean("E\u{301}te\u{301}").as_deref(), Some("Été"));
    assert_eq!(clean("a\u{202e}b\u{200b}").as_deref(), Some("ab"));
    assert_eq!(clean(" \n\0"), None);
    assert_eq!(clean(&"x".repeat(1 << 20)).unwrap().len(), 200);
}
