//! Saves that come from elsewhere stay within bounds: what one unpacks to, the copies a sync
//! leaves behind, and how long the alarm says that one cannot be read.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::{App, Phase};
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
    // One that says it is small, cut far from there: left before it gets to the cut.
    let mut lies = rzip(&raw, raw.len(), 8192);
    let keep = lies.len() - 1000;
    lies.truncate(keep);
    let len = (keep - 24) as u32;
    lies[20..24].copy_from_slice(&len.to_le_bytes());
    put_file(d.path(), SAV, &lies);
    assert_eq!(read(d.path()).unwrap_err().to_string(), "bad rzip save");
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
    // And the first of the day.
    let newest: Vec<u8> = (29 - KEPT as u8..29).chain([100]).collect();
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
    assert_eq!(all.len(), KEPT + 1, "the newest, and the first of ten days");
    assert!(all.iter().any(|(_, b)| b[0] == 100), "it went at once");
}

/// The clock went back once the card had its fill of copies.
#[test]
fn copies_made_with_the_clock_behind_are_not_the_oldest() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    for n in 1..=12 {
        let name = format!("{}/2990-01-{n:02}/{SAV}", files::BACKUPS);
        put_file(d.path(), &name, &[n; 64]);
    }
    for v in 101..105 {
        files::put(d.path(), SAV, &[v; 64], 0).unwrap();
    }
    let mut left: Vec<u8> = copies(d.path()).iter().map(|(_, b)| b[0]).collect();
    left.sort();
    assert_eq!(left, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 100, 101, 102, 103]);
}

#[test]
fn a_compressed_copy_of_nothing_does_not_count_as_a_save() {
    let d = tempfile::tempdir().unwrap();
    let blank = rzip(&[0; 8192], 0x2_0000, 8192);
    put_file(d.path(), SAV, &blank);
    let good = old_copy(d.path(), 1, &[5; 64]);
    for day in 2..=13 {
        old_copy(d.path(), day, &blank);
    }
    for _ in 0..15 {
        files::put(d.path(), SAV, &blank, 0).unwrap();
    }
    assert!(has(d.path(), &good));
}

#[test]
fn a_damaged_compressed_save_is_called_unreadable() {
    let d = tempfile::tempdir().unwrap();
    let mut cut = rzip(&[7; 8192], 0x2_0000, 8192);
    cut[24..].fill(0x55);
    put_file(d.path(), SAV, &cut);
    let e = read(d.path()).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn the_last_copy_that_holds_a_save_stays() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[0; 64]);
    let good = old_copy(d.path(), 2, &[5; 64]);
    let older = old_copy(d.path(), 1, &[4; 64]);
    for day in 3..=13 {
        old_copy(d.path(), day, &[0; 64]);
    }
    for v in 0..15 {
        files::put(d.path(), SAV, &[[0; 64], [0xff; 64]][v % 2], 0).unwrap();
    }
    assert!(has(d.path(), &good), "the only save left among blanks went");
    assert!(!has(d.path(), &older));
    assert_eq!(copies(d.path()).len(), 2 * KEPT + 1);
}

/// A console gone wrong, or worse: it must not push the good save out in one sitting.
#[test]
fn a_flood_of_bad_saves_leaves_the_good_one() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    for v in 0..40 {
        files::put(d.path(), SAV, &[v; 64], 0).unwrap();
    }
    let all = copies(d.path());
    assert!(all.iter().any(|(_, b)| *b == [100; 64]));
    assert!(all.len() <= 2 * KEPT);
}

/// What the card has now cannot be read: its copies are all there is.
#[test]
fn no_copy_goes_while_the_cards_save_cannot_be_read() {
    let d = tempfile::tempdir().unwrap();
    for n in 1..=20 {
        old_copy(d.path(), n, &[n as u8; 64]);
    }
    files::put(d.path(), SAV, b"#RZIPv\x01#cut", 0).unwrap();
    files::put(d.path(), SAV, b"#RZIPv\x01#cut!", 0).unwrap();
    assert_eq!(copies(d.path()).len(), 21);
}

/// A name another console chose, made to look like a copy of the day.
#[test]
fn a_save_named_like_a_copy_takes_none_away() {
    let d = tempfile::tempdir().unwrap();
    let secs = 1_578_000_000;
    let day = files::day(secs);
    let trap = format!("Saves/GBA/Emerald.sav.{secs}");
    let good = format!("{day}/{SAV}.{secs}");
    put_file(d.path(), &format!("{}/{good}", files::BACKUPS), &[5; 64]);
    put_file(d.path(), &trap, b"x");
    for v in 0..40 {
        files::put(d.path(), &trap, &[v; 64], 0).unwrap();
    }
    assert!(has(d.path(), &good));
}

#[test]
fn a_folder_that_is_no_day_is_left_alone() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    let mine = format!("2019-kept/{SAV}");
    put_file(d.path(), &format!("{}/{mine}", files::BACKUPS), &[5; 64]);
    for n in 1..=25 {
        old_copy(d.path(), n, &[n as u8; 64]);
    }
    files::put(d.path(), SAV, &[1; 64], 0).unwrap();
    assert!(has(d.path(), &mine));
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
        purge(d.path(), files::BACKUPS, SAV);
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

/// Lets time go by until the card was read again at least once from the start.
fn read_again(a: &mut App, at: &mut u64) {
    // One under way may have begun before what the test just did, and only puts the next off.
    a.finish_reading();
    *at = a.now().max(*at) + 31_000;
    a.tick_ms(*at);
    a.finish_reading();
    *at += 1;
    a.tick_ms(*at);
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
    s.app_mut().tick_ms(at);
    assert!(s.app().card_alarm());
    let named = Some(("Emerald.sav".to_owned(), "copy unreadable"));
    assert_eq!(s.app().failing_save(), named, "it names no file");
    // Whole again, but this game runs without it and saves nothing.
    put_file(d.path(), SAV, &[5; 8192]);
    read_again(s.app_mut(), &mut at);
    assert!(s.app().card_alarm(), "it went away while nothing is saved");
    assert_eq!(read(d.path()).unwrap(), Some(vec![5; 8192]));
    put_file(d.path(), SAV, b"#RZIPv\x01#cut");
    s.app_mut().apply(Action::Eject);
    until(&mut s, "never left", shelf);
    read_again(s.app_mut(), &mut at);
    assert!(s.app().card_alarm(), "it went away with the save still cut");
    put_file(d.path(), SAV, &[5; 8192]);
    read_again(s.app_mut(), &mut at);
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
    held.read_again(None, &card);
    assert!(held.unread() && card.failing());
    assert_eq!(held.failing().unwrap().0, "Emerald.sav");
    // A card pulled out says nothing.
    std::fs::rename(d.path().join("Saves"), d.path().join("away")).unwrap();
    held.read_again(None, &card);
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

#[test]
fn a_resume_state_that_cannot_be_read_is_named_after_the_saves() {
    let d = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let named = || -> Vec<String> { held.all_failing().into_iter().map(|n| n.0).collect() };
    held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Err(&cut()), &card);
    assert!(card.failing());
    assert_eq!(named(), ["Emerald.state"]);
    held.read_sav(d.path(), GBA, "Ruby", Err(&cut()), &card);
    assert_eq!(named(), ["Ruby.sav", "Emerald.state"]);
}

/// The game that runs has nothing to do with it.
#[test]
fn a_save_mended_during_another_game_leaves_the_alarm() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    put_file(d.path(), "Saves/GBA/Ruby.sav", &[5; 64]);
    a.held_saves()
        .read_sav(d.path(), GBA, "Ruby", Err(&cut()), a.card_writes());
    assert!(a.card_writes().failing(), "nothing was wrong");
    let mut at = 10;
    a.tick_ms(at);
    read_again(&mut a, &mut at);
    assert!(!a.card_alarm(), "it stayed for the whole game");
}

/// The name of the day's first copy, given to a save of its own: it must not take its place.
#[test]
fn a_save_named_like_the_first_copy_does_not_stand_for_it() {
    let d = tempfile::tempdir().unwrap();
    put_file(d.path(), SAV, &[100; 64]);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let trap = format!("{SAV}.{}", files::day_start(&files::day(now)).unwrap());
    files::put(d.path(), &trap, b"x", 0).unwrap();
    files::put(d.path(), &trap, b"y", 0).unwrap();
    for v in 0..40 {
        files::put(d.path(), SAV, &[v; 64], 0).unwrap();
    }
    assert!(copies(d.path()).iter().any(|(_, b)| *b == [100; 64]));
}
