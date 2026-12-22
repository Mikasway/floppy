//! Saves that come from elsewhere stay within bounds: what one unpacks to, the copies a sync
//! leaves behind, and how long the alarm says that one cannot be read.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::backup_purge::{purge, KEPT};
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist;
use slot::rzip::MAX_SAVE;
use slot::session::Session;
use slot::sync::files;
use slot_input::Action;
use slot_store::{Core, Platform};

const GBA: Platform = Platform::Gba;
const SAV: &str = "Saves/GBA/Emerald.sav";

fn put_file(root: &Path, path: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A compressed save that says it holds `total` bytes, cut every `cut`.
fn rzip(raw: &[u8], cut: usize, total: u64) -> Vec<u8> {
    let mut out = b"#RZIPv\x01#".to_vec();
    out.extend_from_slice(&(cut as u32).to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    for chunk in raw.chunks(cut) {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(chunk).unwrap();
        let z = z.finish().unwrap();
        out.extend_from_slice(&(z.len() as u32).to_le_bytes());
        out.extend_from_slice(&z);
    }
    out
}

fn read(root: &Path) -> std::io::Result<Option<Vec<u8>>> {
    persist::read_sav(root, GBA, "Emerald")
}

#[test]
fn a_compressed_save_as_big_as_they_come_reads() {
    let d = tempfile::tempdir().unwrap();
    let raw = vec![7; MAX_SAVE];
    put_file(d.path(), SAV, &rzip(&raw, 0x2_0000, raw.len() as u64));
    assert!(read(d.path()).unwrap() == Some(raw));
}

#[test]
fn a_compressed_save_that_unpacks_without_end_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let raw = vec![0; MAX_SAVE + 1];
    let bomb = rzip(&raw, raw.len(), raw.len() as u64);
    assert!(bomb.len() < 64 << 10, "not much of a bomb");
    put_file(d.path(), SAV, &bomb);
    assert!(read(d.path()).is_err());
    // One that says it is small.
    put_file(d.path(), SAV, &rzip(&raw, raw.len(), 8192));
    assert!(read(d.path()).is_err());
}

#[test]
fn a_compressed_save_in_countless_pieces_is_refused() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &rzip(&[7; 5000], 1, 5000));
    assert!(read(d.path()).is_err());
}

#[test]
fn a_file_far_bigger_than_a_save_is_not_read() {
    let d = tempfile::tempdir().unwrap();
    let path = put_file(d.path(), SAV, b"");
    let big = std::fs::File::options().write(true).open(path).unwrap();
    big.set_len(files::MAX_FILE + 1).unwrap();
    assert!(read(d.path()).is_err());
}

/// Every file under `Backups/sync`, from there.
fn copies(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match e.path().is_dir() {
                true => walk(&e.path(), out),
                false => out.push(e.path()),
            }
        }
    }
    let top = root.join(files::BACKUPS);
    let mut all = Vec::new();
    walk(&top, &mut all);
    all.sort();
    all.iter()
        .map(|p| {
            let name = p.strip_prefix(&top).unwrap().to_string_lossy();
            (name.replace('\\', "/"), std::fs::read(p).unwrap())
        })
        .collect()
}

fn old_copy(root: &Path, day: u32, bytes: &[u8]) -> String {
    let name = format!("2020-01-{day:02}/{SAV}");
    put_file(root, &format!("{}/{name}", files::BACKUPS), bytes);
    name
}

fn has(root: &Path, name: &str) -> bool {
    root.join(files::BACKUPS).join(name).exists()
}

#[test]
fn a_sync_keeps_the_newest_copies_of_a_save() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    for v in 0..30 {
        files::put(d.path(), SAV, &[v; 64], 0).unwrap();
    }
    let mut left: Vec<u8> = copies(d.path()).iter().map(|(_, b)| b[0]).collect();
    left.sort();
    let newest: Vec<u8> = (29 - KEPT as u8..29).collect();
    assert_eq!(left, newest);
    assert_eq!(read(d.path()).unwrap(), Some(vec![29; 64]));
}

#[test]
fn old_days_go_with_their_folders_and_other_saves_stay() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    let old: Vec<_> = (1..=12)
        .map(|n| old_copy(d.path(), n, &[n as u8; 64]))
        .collect();
    // The names a save's copy could be taken for.
    let others = [
        "Saves/GBA/Emerald.sav.123",
        "Saves/GBA/Emerald.sav2",
        "Saves/GBA/Emerald.srm",
        "Saves/GB/Emerald.sav",
    ];
    for other in others {
        put_file(
            d.path(),
            &format!("{}/2020-01-02/{other}", files::BACKUPS),
            b"x",
        );
    }
    files::put(d.path(), SAV, &[101; 64], 0).unwrap();
    for (i, name) in old.iter().enumerate() {
        assert_eq!(has(d.path(), name), i >= 12 - (KEPT - 1), "{name}");
    }
    for other in others {
        assert!(
            has(d.path(), &format!("2020-01-02/{other}")),
            "{other} went too"
        );
    }
    assert!(!has(d.path(), "2020-01-01"), "an empty day stayed");
}

/// A console with no clock is years behind the copies.
#[test]
fn the_copy_just_made_stays_whatever_its_date() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    for n in 1..=12 {
        let name = format!("{}/2990-01-{n:02}/{SAV}", files::BACKUPS);
        put_file(d.path(), &name, &[n; 64]);
    }
    files::put(d.path(), SAV, &[101; 64], 0).unwrap();
    let all = copies(d.path());
    assert_eq!(all.len(), KEPT);
    assert!(all.iter().any(|(_, b)| b[0] == 100), "it went at once");
}

#[test]
fn the_last_copy_that_holds_a_save_stays() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[0; 64]);
    let good = old_copy(d.path(), 2, &[5; 64]);
    let older = old_copy(d.path(), 1, &[4; 64]);
    for v in 0..15 {
        files::put(d.path(), SAV, &[[0; 64], [0xff; 64]][v % 2], 0).unwrap();
    }
    assert!(has(d.path(), &good), "the only save left among blanks went");
    assert!(!has(d.path(), &older));
    assert_eq!(copies(d.path()).len(), KEPT + 1);
}

/// Whatever took it away, its copies are all there is.
#[test]
fn no_copy_goes_while_the_card_has_no_save() {
    for sav in [None, Some(b"")] {
        let d = tempfile::tempdir().unwrap();
        if let Some(sav) = sav {
            put_file(d.path(), SAV, sav);
        }
        for n in 1..=12 {
            old_copy(d.path(), n, &[n as u8; 64]);
        }
        purge(d.path(), files::BACKUPS, SAV, Path::new(""));
        assert_eq!(copies(d.path()).len(), 12);
    }
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "{what}: {:?}", s.app().phase());
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn playing(s: &Session) -> bool {
    matches!(s.app().phase(), Phase::Playing { .. })
}

fn shelf(s: &Session) -> bool {
    matches!(s.app().phase(), Phase::Shelf)
}

/// Lets `ms` go by, the save thread done each time.
fn wait(s: &mut Session, at: &mut u64, ms: u64) {
    for _ in 0..3 {
        *at += ms / 3 + 1;
        s.app_mut().tick_ms(*at);
        s.app_mut().finish_writes();
    }
    *at += 1;
    s.app_mut().tick_ms(*at);
}

#[test]
fn a_save_that_cannot_be_read_stays_on_the_alarm_until_it_can() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    common::clocked(d.path());
    put_file(d.path(), SAV, b"#RZIPv\x01#cut");
    let mut s = Session::boot_sheltered(d.path().to_owned(), Box::new(StubSink::new()), None);
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played", playing);
    let mut at = 1_000_000;
    wait(&mut s, &mut at, 1_000);
    assert!(s.app().card_alarm());
    let named = Some(("Emerald.sav".to_owned(), "copy unreadable"));
    assert_eq!(s.app().failing_save(), named, "it names no file");
    // Whole again, but this game runs without it and saves nothing.
    put_file(d.path(), SAV, &[5; 8192]);
    wait(&mut s, &mut at, 60_000);
    assert!(s.app().card_alarm(), "it went away while nothing is saved");
    assert_eq!(read(d.path()).unwrap(), Some(vec![5; 8192]));
    put_file(d.path(), SAV, b"#RZIPv\x01#cut");
    s.app_mut().apply(Action::Eject);
    until(&mut s, "never left", shelf);
    wait(&mut s, &mut at, 60_000);
    assert!(s.app().card_alarm(), "it went away with the save still cut");
    put_file(d.path(), SAV, &[5; 8192]);
    wait(&mut s, &mut at, 60_000);
    assert!(!s.app().card_alarm(), "it stayed with the save whole again");
}

fn cut() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "cut")
}

#[test]
fn one_unread_file_never_hides_another() {
    let d = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    put_file(d.path(), SAV, b"#RZIPv\x01#cut");
    held.read_sav(d.path(), GBA, "Emerald", Err(&cut()), &card);
    held.read_sav(d.path(), GBA, "Ruby", Err(&cut()), &card);
    held.read_sav(d.path(), GBA, "Zzz", Ok(()), &card);
    // Ruby's is no longer there.
    held.read_again(&card);
    assert!(held.unread() && card.failing());
    assert_eq!(held.failing().unwrap().0, "Emerald.sav");
    // A card pulled out says nothing.
    std::fs::rename(d.path().join("Saves"), d.path().join("away")).unwrap();
    held.read_again(&card);
    assert!(held.unread() && card.failing());
    std::fs::rename(d.path().join("away"), d.path().join("Saves")).unwrap();
    // A new save takes its place.
    let job = Job {
        root: d.path().to_owned(),
        platform: GBA,
        core: Core::Mgba,
        stem: "Emerald".to_owned(),
        sav: Some(vec![6; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    assert!(held.write(job, &card).ok);
    assert!(!held.unread() && !card.failing());
}
