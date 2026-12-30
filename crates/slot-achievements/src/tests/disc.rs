//! Discs identified from every format, and the damaged ones refused.
use super::made_disc::{cooked, raw, HASH, SECTORS};
use super::*;

const CHD: &[u8] = include_bytes!("fixtures/made.chd");
const CUE: &str = "FILE \"made.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\n";

fn hash_of(path: &Path) -> Result<String, String> {
    library::content_hash(path, 12)
}

fn put(dir: &Path, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn every_format_of_a_disc_has_the_hash_rcheevos_gives_it() {
    let d = tempfile::tempdir().unwrap();
    let mut files = vec![
        put(d.path(), "made.bin", raw()),
        put(d.path(), "made.cue", CUE),
        put(d.path(), "made.iso", cooked()),
        put(d.path(), "made.CHD", CHD),
        put(d.path(), "zlib.chd", include_bytes!("fixtures/zlib.chd")),
        put(d.path(), "zstd.chd", include_bytes!("fixtures/zstd.chd")),
    ];
    // The first disc of a list, whatever the others are.
    for (list, disc) in [("cue.m3u", "made.cue"), ("chd.m3u", "made.CHD|Disc 1")] {
        let text = format!("\u{feff}# two discs\r\n\r\n{disc}\r\nmissing.chd\r\n");
        files.push(put(d.path(), list, text));
    }
    for file in files {
        assert_eq!(hash_of(&file).as_deref(), Ok(HASH), "{}", file.display());
    }
}

#[test]
fn an_uncompressed_chd_is_read_too() {
    // Its map is one block number for each hunk, right after the header.
    let hunk = 8 * 2448;
    let mut data = Vec::new();
    for sector in raw().chunks(2352) {
        data.extend(sector);
        data.extend([0; 96]);
    }
    let mut chd = b"MComprHD".to_vec();
    chd.extend([124u32, 5, 0, 0, 0, 0].map(u32::to_be_bytes).concat());
    chd.extend([data.len() as u64, 124, 0].map(u64::to_be_bytes).concat());
    chd.extend([hunk as u32, 2448].map(u32::to_be_bytes).concat());
    chd.resize(124, 0);
    chd.extend((1..=data.len().div_ceil(hunk) as u32).flat_map(u32::to_be_bytes));
    chd.resize(hunk, 0);
    chd.extend(&data);
    let d = tempfile::tempdir().unwrap();
    assert_eq!(
        hash_of(&put(d.path(), "plain.chd", &chd)).as_deref(),
        Ok(HASH)
    );
    chd.truncate(chd.len() - 2448 * 20);
    assert!(hash_of(&put(d.path(), "cut.chd", &chd)).is_err());
}

/// A .chd whose map is ours: `None` is a packed hunk of `size` bytes, `Some` a link to a hunk.
fn chd_with_map(size: u32, hunks: &[Option<u32>]) -> Vec<u8> {
    let mut entries = Vec::new();
    // The two types used, 0 and 5, get one-bit codes: 0 and 1.
    let mut bits: String = [1, 1, 1, 0, 1, 1, 1, 1, 0, 7]
        .map(|n| format!("{n:04b}"))
        .concat();
    bits.extend(hunks.iter().map(|h| if h.is_some() { '1' } else { '0' }));
    for hunk in hunks {
        let (kind, length, offset) = match hunk {
            Some(to) => (5, 0, *to),
            None => (0, size, 0),
        };
        bits += &match hunk {
            Some(to) => format!("{to:032b}"),
            None => format!("{size:032b}{:016b}", 0),
        };
        entries.push(kind);
        entries.extend(&length.to_be_bytes()[1..]);
        entries.extend([0, 0]);
        entries.extend(offset.to_be_bytes());
        entries.extend([0, 0]);
    }
    let crc = entries.iter().fold(0xffffu16, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |c, _| {
            (c << 1) ^ (if c & 0x8000 != 0 { 0x1021 } else { 0 })
        })
    });
    let map: Vec<u8> = bits
        .as_bytes()
        .chunks(8)
        .map(|b| {
            b.iter()
                .enumerate()
                .fold(0, |v, (i, c)| v | (c - b'0') << (7 - i))
        })
        .collect();
    let mut chd = b"MComprHD".to_vec();
    chd.extend([124u32, 5].map(u32::to_be_bytes).concat());
    chd.extend(b"cdlzcdzlcdfl\0\0\0\0");
    chd.extend(
        [hunks.len() as u64 * 2448, 124, 0]
            .map(u64::to_be_bytes)
            .concat(),
    );
    chd.extend([2448u32, 2448].map(u32::to_be_bytes).concat());
    chd.resize(124, 0);
    chd.extend((map.len() as u32).to_be_bytes());
    chd.extend([0; 6]);
    chd.extend(crc.to_be_bytes());
    chd.extend([32, 32, 0, 0]);
    chd.extend(map);
    chd
}

/// Refused by our own bounds, before the crate allocates or follows anything.
#[test]
fn a_hostile_chd_map_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let read = |size, hunks: &[Option<u32>]| {
        let path = put(d.path(), "trap.chd", chd_with_map(size, hunks));
        let mut image = crate::disc_chd::ChdImage::open(&path).unwrap();
        let last = (hunks.len() as u64 - 1) * 2448;
        image.read_at(last, &mut [0; 16]).unwrap_err()
    };
    assert_eq!(read(0xff_ffff, &[None]), "Damaged .chd map");
    let chain: Vec<_> = (0..5000u32).map(|n| n.checked_sub(1)).collect();
    assert_eq!(read(100, &chain), "Damaged .chd map");
    // One link is what chdman writes: it is followed, to data that is not there.
    assert_ne!(read(100, &[None, Some(0)]), "Damaged .chd map");
}

/// Cut anywhere or with any byte changed, a .chd gives an error or the true hash (the byte was
/// in a checksum of the whole that nothing here reads), and never a panic or another hash.
#[test]
fn a_damaged_chd_is_an_error_never_another_hash() {
    const PARTS: usize = 4;
    let wrong = |part: usize| {
        let d = tempfile::tempdir().unwrap();
        let mut wrong = Vec::new();
        for at in (part..CHD.len()).step_by(PARTS) {
            if hash_of(&put(d.path(), "cut.chd", &CHD[..at])).is_ok_and(|h| h != HASH) {
                wrong.push(format!("cut at {at}"));
            }
            // Three changes for each byte of the header for each of the rest.
            let flips = if at < 124 {
                &[0xff, 0x01, 0x80][..]
            } else {
                &[0xff]
            };
            for flip in flips {
                let mut bytes = CHD.to_vec();
                bytes[at] ^= flip;
                if hash_of(&put(d.path(), "bad.chd", &bytes)).is_ok_and(|h| h != HASH) {
                    wrong.push(format!("byte {at} ^ {flip:#x}"));
                }
            }
        }
        wrong
    };
    let wrong = std::thread::scope(|all| {
        let parts = [0, 1, 2, 3].map(|part| all.spawn(move || wrong(part)));
        parts
            .map(|part| part.join().expect("a damaged file made a panic"))
            .concat()
    });
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_damaged_image_is_an_error() {
    let d = tempfile::tempdir().unwrap();
    let whole = raw();
    // The executable is on sectors 24 to 30.
    for sectors in [0, 10, 17, 19, 23, 25, 29] {
        let file = put(d.path(), "cut.bin", &whole[..sectors * 2352]);
        assert!(hash_of(&file).is_err(), "{sectors} sectors");
    }
    assert!(hash_of(&put(d.path(), "zero.iso", vec![0; SECTORS * 2048])).is_err());
    assert!(hash_of(&put(d.path(), "ones.iso", vec![255; SECTORS * 2048])).is_err());
    // Records that run past the end of their sector, and a boot line that never ends.
    let mut loose = cooked();
    loose[18 * 2048..20 * 2048].fill(255);
    assert!(hash_of(&put(d.path(), "loose.iso", &loose)).is_err());
    let mut endless = cooked();
    endless[22 * 2048..23 * 2048].fill(b'A');
    endless[22 * 2048..][..5].copy_from_slice(b"BOOT=");
    assert!(hash_of(&put(d.path(), "endless.iso", &endless)).is_err());
}

#[test]
fn without_a_boot_line_the_executable_is_psx_exe() {
    let mut disc = cooked();
    let at = 19 * 2048 + 32;
    disc[22 * 2048..23 * 2048].fill(0);
    disc[at] = 9;
    disc[at + 1..at + 14].copy_from_slice(b"PSX.EXE;1\0\0\0\0");
    let d = tempfile::tempdir().unwrap();
    let hash = hash_of(&put(d.path(), "old.iso", &disc)).unwrap();
    let exe = &disc[24 * 2048..][..7 * 2048 - 100];
    assert_eq!(hash, md5_hex(&[b"PSX.EXE", exe].concat()));
}

#[test]
fn a_sheet_names_only_files_beside_it() {
    let d = tempfile::tempdir().unwrap();
    let inside = d.path().join("in");
    std::fs::create_dir_all(inside.join("disc")).unwrap();
    put(d.path(), "made.bin", raw());
    let named = |name: &str| CUE.replace("made.bin", name);
    assert!(hash_of(&put(&inside, "up.cue", named("../made.bin"))).is_err());
    let absolute = d.path().join("made.bin");
    assert!(hash_of(&put(&inside, "abs.cue", named(&absolute.to_string_lossy()))).is_err());
    assert!(hash_of(&put(&inside, "gone.cue", CUE)).is_err());
    assert!(hash_of(&put(&inside, "folder.cue", named("disc"))).is_err());
    put(&inside.join("disc"), "made.bin", raw());
    assert_eq!(
        hash_of(&put(&inside, "sub.cue", named("disc/made.bin"))).as_deref(),
        Ok(HASH)
    );
    for (name, text) in [
        ("self.m3u", "self.m3u"),
        ("empty.m3u", "# none\n"),
        ("no.cue", "REM"),
    ] {
        assert!(hash_of(&put(&inside, name, text)).is_err(), "{name}");
    }
}

/// A patch often rewrites the .bin alone: the game followed must not stay the old one.
#[test]
fn a_new_image_under_the_same_sheet_is_identified_again() {
    let d = tempfile::tempdir().unwrap();
    let bin = put(d.path(), "made.bin", raw());
    let cue = put(d.path(), "made.cue", CUE);
    let list = put(d.path(), "made.m3u", "made.cue\n");
    for file in [&cue, &list] {
        assert_eq!(library::hash(d.path(), file, 12).as_deref(), Ok(HASH));
        assert_eq!(library::cached_hash(d.path(), file).as_deref(), Some(HASH));
    }
    let mut patched = raw();
    patched[25 * 2352 + 100] ^= 1;
    patched.extend([0; 2352]);
    std::fs::write(&bin, patched).unwrap();
    for file in [&cue, &list] {
        assert_eq!(library::cached_hash(d.path(), file), None);
        assert_ne!(library::hash(d.path(), file, 12).as_deref(), Ok(HASH));
    }
}

#[test]
fn the_library_prepares_discs_once_and_leaves_pbp_out() {
    let d = tempfile::tempdir().unwrap();
    let games = d.path().join("Games/PS1");
    std::fs::create_dir_all(&games).unwrap();
    let disc = put(&games, "Made.chd", CHD);
    put(&games, "Other.pbp", b"\0PBP");
    assert_eq!(
        library::pending(d.path(), d.path(), 1000),
        [(disc.clone(), 12)]
    );
    let hash = library::hash(d.path(), &disc, 12).unwrap();
    put(d.path(), &format!("{hash}.json"), "");
    library::checked(d.path(), &disc, 1000);
    assert!(library::pending(d.path(), d.path(), 1001).is_empty());
}


/// A synthetic GD-ROM. The table is on track 3 and the executable can live on another track.
fn dreamcast_track(first: u32, exe: u32) -> Vec<u8> {
    use super::made_disc::record;
    let mut disc = vec![0; 24 * 2048];
    let mut put = |sector: usize, offset: usize, bytes: &[u8]| {
        disc[sector * 2048 + offset..][..bytes.len()].copy_from_slice(bytes);
    };
    put(0, 0, b"SEGA SEGAKATANA ");
    put(0, 96, b"1ST_READ.BIN    ");
    put(16, 0, b"\x01CD001\x01");
    put(16, 128, &2048u16.to_le_bytes());
    put(16, 156, &record(b"\0", first + 18, 2048));
    put(18, 0, &record(b"1ST_READ.BIN;1", exe, 4));
    disc
}

#[test]
fn dreamcast_hashes_the_ip_header_and_the_boot_file_across_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let track = dreamcast_track(45000, 45100);
    let mut expected = track[..256].to_vec();
    expected.extend(b"boot");
    let expected = crate::md5_hex(&expected);
    put(dir.path(), "track03 with spaces.bin", track);
    let exe = put(dir.path(), "track04.bin", [b"boot".as_slice(), &vec![0; 2044]].concat());
    let gdi = put(dir.path(), "game.gdi", concat!(
        "4\n1 0 0 2352 audio1.raw 0\n2 200 0 2352 audio2.raw 0\n",
        "3 45000 4 2048 \"track03 with spaces.bin\" 0\n4 45100 4 2048 track04.bin 0\n",
    ));
    let m3u = put(dir.path(), "game.m3u", "game.gdi\nmissing.gdi\n");
    for path in [&gdi, &m3u] {
        assert_eq!(library::content_hash(path, 40).unwrap(), expected);
    }
    assert!(crate::disc::behind(&m3u).contains(&exe));
    std::fs::write(&exe, b"boo").unwrap();
    assert!(library::content_hash(&gdi, 40).is_err());
    let bad = put(dir.path(), "bad.gdi", "1\n1 0 4 2048 ../track.bin 0\n");
    assert!(library::content_hash(&bad, 40).is_err());
}

#[test]
fn dreamcast_single_track_chd_keeps_the_same_game_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut disc = dreamcast_track(0, 20);
    disc[20 * 2048..][..4].copy_from_slice(b"boot");
    let mut expected = disc[..256].to_vec();
    expected.extend(b"boot");
    let expected = crate::md5_hex(&expected);
    let hunk = 8 * 2448;
    let mut data = Vec::new();
    for sector in disc.chunks_exact(2048) {
        data.extend(sector);
        data.extend([0; 400]);
    }
    let metadata_at = hunk + data.len();
    let mut chd = b"MComprHD".to_vec();
    chd.extend([124u32, 5, 0, 0, 0, 0].map(u32::to_be_bytes).concat());
    chd.extend([data.len() as u64, 124, metadata_at as u64].map(u64::to_be_bytes).concat());
    chd.extend([hunk as u32, 2448].map(u32::to_be_bytes).concat());
    chd.resize(124, 0);
    chd.extend((1..=data.len().div_ceil(hunk) as u32).flat_map(u32::to_be_bytes));
    chd.resize(hunk, 0);
    chd.extend(&data);
    let metadata = b"TRACK:1 TYPE:MODE1 SUBTYPE:NONE FRAMES:24\0";
    chd.extend(b"CHTR");
    chd.extend((metadata.len() as u32).to_be_bytes());
    chd.extend(0u64.to_be_bytes());
    chd.extend(metadata);
    let path = put(dir.path(), "game.chd", &chd);
    assert_eq!(library::content_hash(&path, 40).unwrap(), expected);
    chd[metadata_at + 8..metadata_at + 16].copy_from_slice(&(metadata_at as u64).to_be_bytes());
    std::fs::write(&path, &chd).unwrap();
    assert!(library::content_hash(&path, 40).is_err());
}
