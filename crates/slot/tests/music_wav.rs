//! The `.wav` reader, on good files and on those a card can hold: cut, lying, not one at all.

#[path = "common/wav.rs"]
mod made;

use std::io::Cursor;

use made::{wav, DATA, DATA_SIZE};
use slot::music::wav::Wav;

fn all(file: Vec<u8>) -> Option<(u32, Vec<i16>)> {
    let mut wav = Wav::open(Cursor::new(file)).ok()?;
    let (mut sound, mut piece) = (Vec::new(), Vec::new());
    loop {
        wav.read(100, &mut piece).ok()?;
        if piece.is_empty() {
            return Some((wav.rate(), sound));
        }
        sound.extend(&piece);
    }
}

#[test]
fn every_format_comes_out_as_the_same_stereo() {
    for (kind, bits) in [(1, 8), (1, 16), (1, 24), (1, 32), (3, 32)] {
        for channels in [1, 2, 6] {
            let (rate, sound) = all(wav(kind, bits, channels, 44_100, 250)).expect("a good file");
            assert_eq!((rate, sound.len()), (44_100, 500), "{kind} {bits} {channels}");
            assert!(sound.iter().all(|s| (16_383..=16_384).contains(s)), "{kind} {bits} {channels}: {}", sound[0]);
        }
    }
}

#[test]
fn left_and_right_stay_on_their_side() {
    let mut file = wav(1, 16, 2, 8_000, 3);
    for frame in file[DATA..].chunks_exact_mut(4) {
        frame.copy_from_slice(&[1, 0, 2, 0]);
    }
    assert_eq!(all(file).unwrap().1, [1, 2, 1, 2, 1, 2]);
}

#[test]
fn a_file_cut_or_lying_about_its_size_plays_what_it_holds() {
    let whole = wav(1, 16, 2, 44_100, 1_000);
    let cut = whole[..DATA + 401].to_vec();
    assert_eq!(all(cut).unwrap().1.len(), 200, "the half frame at its end is left out");
    for said in [0u32, u32::MAX] {
        let mut file = whole.clone();
        file[DATA_SIZE..DATA_SIZE + 4].copy_from_slice(&said.to_le_bytes());
        assert_eq!(all(file).unwrap().1.len(), 2_000, "{said}");
    }
}

#[test]
fn what_is_no_music_is_refused() {
    let good = wav(1, 16, 2, 44_100, 10);
    let with = |at: usize, bytes: &[u8]| {
        let mut file = good.clone();
        file[at..at + bytes.len()].copy_from_slice(bytes);
        file
    };
    for (what, file) in [
        ("empty", Vec::new()),
        ("an mp3", b"ID3\x04\0\0\0\0\0\0\0\0\0\0\0\0".to_vec()),
        ("only its head", good[..DATA].to_vec()),
        ("cut in its head", good[..30].to_vec()),
        ("no channel", with(22, &[0, 0])),
        ("too many channels", with(22, &[9, 0])),
        ("no rate", with(24, &[0; 4])),
        ("12 bits", with(34, &[12, 0])),
        ("a compressed one", with(20, &[2, 0])),
        ("frames of no size", with(32, &[0, 0])),
        ("a chunk with no end", with(16, &[0xff; 4])),
    ] {
        assert!(all(file).is_none(), "{what}");
    }
}

#[test]
fn chunks_before_the_sound_are_passed_over() {
    let good = wav(1, 16, 1, 8_000, 5);
    let mut file = good[..12].to_vec();
    // An odd one is followed by a byte of nothing.
    file.extend(b"LIST\x03\0\0\0abc\0");
    file.extend(&good[12..]);
    assert_eq!(all(file).unwrap().1.len(), 10);
}

#[test]
fn it_goes_to_a_time_and_stops_at_the_end() {
    let mut wav = Wav::open(Cursor::new(wav(1, 16, 1, 8_000, 8_000))).unwrap();
    assert_eq!(wav.ms(), 1_000);
    let mut piece = Vec::new();
    for (ms, left) in [(750, 2_000), (u64::MAX, 0), (0, 8_000)] {
        wav.seek(ms).unwrap();
        wav.read(100_000, &mut piece).unwrap();
        assert_eq!(piece.len() / 2, left, "{ms}");
    }
}
