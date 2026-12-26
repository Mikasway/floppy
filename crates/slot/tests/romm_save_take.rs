//! The server's save put in the place of the one here, and all that stops it.

use std::path::{Path, PathBuf};

use slot::romm::save_take::{keep_theirs, mine, take};
use slot::save_choice::{Aside, Choice};
use slot_store::{Core, Platform, StateRing};
use tempfile::{tempdir, TempDir};

const GBA: Platform = Platform::Gba;
const SAV: &str = "Saves/GBA/Emerald.sav";
const SRM: &str = "Saves/GBA/Emerald.srm";
const AT: u64 = 1_767_225_600;
const RUN: &dyn Fn() -> bool = &|| false;

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn card(path: &str) -> TempDir {
    let d = tempdir().unwrap();
    put(d.path(), path, b"mine");
    d
}

fn read(d: &TempDir, path: &str) -> Option<Vec<u8>> {
    std::fs::read(d.path().join(path)).ok()
}

fn files(dir: PathBuf) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.flat_map(|e| match e.path() {
        dir if dir.is_dir() => files(dir),
        file => vec![file],
    })
    .collect()
}

fn copies(d: &TempDir) -> Vec<Vec<u8>> {
    let all = files(d.path().join("Backups/sync"));
    all.into_iter().map(|f| std::fs::read(f).unwrap()).collect()
}

fn took(d: &TempDir, halted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    let seen = mine(d.path(), GBA, "Emerald").unwrap();
    take(
        d.path(),
        GBA,
        "Emerald",
        seen.as_ref(),
        b"theirs",
        AT,
        halted,
    )
}

#[test]
fn the_save_here_is_copied_and_the_other_put_in_its_place() {
    let d = card(SAV);
    assert!(took(&d, RUN).unwrap());
    assert_eq!(read(&d, SAV).unwrap(), b"theirs");
    assert_eq!(copies(&d), [b"mine"]);
    let seen = mine(d.path(), GBA, "Emerald").unwrap().unwrap();
    assert_eq!(seen.at, AT, "the date it had there");
}

#[test]
fn a_game_with_no_save_gets_one() {
    let d = tempdir().unwrap();
    assert!(took(&d, RUN).unwrap());
    assert_eq!(read(&d, SAV).unwrap(), b"theirs");
    assert!(copies(&d).is_empty());
}

/// The game reads it as long as there is no other: the one that comes hides it.
#[test]
fn a_retroarch_save_is_copied_too() {
    for empty in [false, true] {
        let d = card(SRM);
        if empty {
            put(d.path(), SAV, b"");
        }
        let seen = mine(d.path(), GBA, "Emerald").unwrap().unwrap();
        assert_eq!(seen.sav, b"mine");
        assert!(took(&d, RUN).unwrap());
        assert_eq!(read(&d, SAV).unwrap(), b"theirs");
        assert_eq!(read(&d, SRM).unwrap(), b"mine");
        assert!(copies(&d).contains(&b"mine".to_vec()));
    }
}

#[test]
fn no_copy_no_change() {
    for path in [SAV, SRM] {
        let d = card(path);
        put(d.path(), "Backups/sync", b"in the way");
        assert!(took(&d, RUN).is_err());
        assert_eq!(read(&d, path).unwrap(), b"mine");
        assert!(path == SAV || read(&d, SAV).is_none());
    }
}

#[test]
fn a_game_put_in_meanwhile_keeps_its_save() {
    let d = card(SAV);
    assert!(!took(&d, &|| true).unwrap());
    assert_eq!(read(&d, SAV).unwrap(), b"mine");
    assert!(copies(&d).is_empty());
}

#[test]
fn a_save_that_changed_meanwhile_stays() {
    let d = card(SAV);
    let old = mine(d.path(), GBA, "Emerald").unwrap();
    put(d.path(), SAV, b"played since");
    let put_in = |seen| take(d.path(), GBA, "Emerald", seen, b"theirs", AT, RUN).unwrap();
    assert!(!put_in(old.as_ref()));
    assert!(!put_in(None), "one came where there was none");
    assert_eq!(read(&d, SAV).unwrap(), b"played since");
    std::fs::remove_file(d.path().join(SAV)).unwrap();
    assert!(!put_in(old.as_ref()), "it went");
    assert_eq!(read(&d, SAV), None);
    assert!(copies(&d).is_empty());
}

#[test]
fn a_save_that_does_not_read_any_more_stays() {
    let d = card(SAV);
    let old = mine(d.path(), GBA, "Emerald").unwrap();
    std::fs::remove_file(d.path().join(SAV)).unwrap();
    std::fs::create_dir(d.path().join(SAV)).unwrap();
    assert!(take(d.path(), GBA, "Emerald", old.as_ref(), b"theirs", AT, RUN).is_err());
    assert!(d.path().join(SAV).is_dir());
}

/// It would put the save it holds back over the one that came.
#[test]
fn the_resume_state_of_the_old_save_is_set_aside() {
    let d = card(SAV);
    let ring = || StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    ring().write_resume(b"state").unwrap();
    assert!(took(&d, RUN).unwrap());
    assert_eq!(ring().read_resume().unwrap(), None);
}

/// It waits for the hold a write has: a game that starts waits for the same.
#[test]
fn it_waits_for_who_writes_a_save() {
    let d = card(SAV);
    std::thread::scope(|s| {
        let held = slot::save_backup::exclusive();
        let going = s.spawn(|| took(&d, RUN).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(read(&d, SAV).unwrap(), b"mine");
        // What the game wrote before it let go.
        put(d.path(), SAV, b"played since");
        drop(held);
        assert!(!going.join().unwrap());
    });
    assert_eq!(read(&d, SAV).unwrap(), b"played since");
}

#[test]
fn the_save_that_lost_is_kept_once() {
    let d = card(SAV);
    keep_theirs(d.path(), GBA, "Emerald", b"theirs").unwrap();
    keep_theirs(d.path(), GBA, "Emerald", b"theirs").unwrap();
    assert_eq!(copies(&d), [b"theirs"]);
    assert_eq!(read(&d, SAV).unwrap(), b"mine");
    for i in 0..30u8 {
        keep_theirs(d.path(), GBA, "Emerald", &[i, 1, 2]).unwrap();
    }
    assert!(copies(&d).len() <= 11, "{}", copies(&d).len());
    let d = card(SAV);
    put(d.path(), "Backups/sync", b"in the way");
    assert!(keep_theirs(d.path(), GBA, "Emerald", b"theirs").is_err());
}

/// A sync replaced the save of this console, and the player has yet to say which one to go on
/// with: what is in place is one of the two.
#[test]
fn a_save_the_player_is_asked_about_stays() {
    use slot::save_choice::store;
    for asked in [SAV, SRM] {
        let d = card(SAV);
        let copy = format!("Backups/sync/2026-01-02/{asked}");
        put(d.path(), &copy, b"before");
        let waiting = Choice {
            game: asked.to_string(),
            from: "bbbb0002".to_string(),
            files: vec![Aside {
                path: asked.to_string(),
                copy,
            }],
            ..Choice::default()
        };
        store::save(d.path(), &[waiting]).unwrap();
        assert_eq!(store::load(d.path()).len(), 1);
        assert!(!took(&d, RUN).unwrap(), "{asked}");
        assert_eq!(read(&d, SAV).unwrap(), b"mine");
        assert_eq!(copies(&d), [b"before"]);
        // Answered.
        store::forget(d.path(), asked).unwrap();
        assert!(took(&d, RUN).unwrap());
        assert_eq!(read(&d, SAV).unwrap(), b"theirs");
    }
    // Whether one waits cannot be told.
    let d = card(SAV);
    std::fs::create_dir_all(d.path().join(store::FILE)).unwrap();
    assert!(took(&d, RUN).is_err());
    assert_eq!(read(&d, SAV).unwrap(), b"mine");
}
