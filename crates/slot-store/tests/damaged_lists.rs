//! Lists a PC or a damaged card left hard to read: nothing else in them may be lost.
mod common;

use std::fs;
use std::path::Path;

use common::tmp_root;
use slot_store::{read_slot_state, write_slot_state, Platform, SlotState};

fn stems(list: &[slot_store::Recent]) -> Vec<&str> {
    list.iter().map(|r| r.stem.as_str()).collect()
}

/// A card whose settings are written, with these bytes for the three lists.
fn card(bytes: &[u8]) -> tempfile::TempDir {
    let d = tmp_root();
    let clocked = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &clocked).unwrap();
    for name in ["recents.txt", "favorites.txt", "finished.txt"] {
        fs::write(d.path().join("Config").join(name), bytes).unwrap();
    }
    d
}

#[test]
fn a_line_that_is_not_utf8_costs_no_other_line() {
    // As Notepad saves it in ANSI: 0xE9 alone is the é of Pokémon.
    let d = card(b"gba/Emerald\r\ngb/Pok\xE9mon Rouge\r\ngbc/Zelda \xC3\xA9t\xC3\xA9\r\n");
    let all = ["Emerald", "Pokémon Rouge", "Zelda été"];
    let mut s = read_slot_state(d.path());
    for list in [&s.recents, &s.favorites, &s.finished] {
        assert_eq!(stems(list), all);
    }
    s.toggle_favorite(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    assert_eq!(stems(&back.favorites).len(), 4);
    for stem in all.into_iter().chain(["F-Zero"]) {
        assert!(stems(&back.favorites).contains(&stem), "{stem} lost: {:?}", back.favorites);
    }
    assert_eq!(stems(&back.recents), all);
    assert_eq!(stems(&back.finished), all);
}

#[test]
fn a_list_that_could_not_be_read_is_never_written_over() {
    let d = card(b"gba/Emerald\ngb/Tetris\n");
    let (path, aside) = (d.path().join("Config/favorites.txt"), d.path().join("aside"));
    // A read that fails otherwise than for want of the file: a folder is in its place.
    fs::rename(&path, &aside).unwrap();
    fs::create_dir(&path).unwrap();
    let mut s = read_slot_state(d.path());
    assert!(s.clock_set && s.favorites.is_empty());
    fs::remove_dir(&path).unwrap();
    fs::rename(&aside, &path).unwrap();
    // The card reads again, and what is known of the list is that it is empty.
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"gba/Emerald\ngb/Tetris\n");
    // As the game goes on: a heart, then more writes from the same state.
    s.toggle_favorite(Platform::Snes, "F-Zero");
    for _ in 0..2 {
        write_slot_state(d.path(), &s).unwrap();
        let back = read_slot_state(d.path());
        for stem in ["Emerald", "Tetris", "F-Zero"] {
            assert!(stems(&back.favorites).contains(&stem), "{stem} lost: {:?}", back.favorites);
        }
    }
}

#[test]
fn an_unreadable_list_does_not_hold_the_others_back() {
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/recents.txt");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let mut s = read_slot_state(d.path());
    s.played(Platform::Gb, "Tetris");
    s.toggle_favorite(Platform::Gb, "Tetris");
    assert!(write_slot_state(d.path(), &s).is_err(), "a list was not written and nothing says so");
    assert!(path.is_dir());
    assert_eq!(stems(&read_slot_state(d.path()).favorites).len(), 2);
}

/// The file cannot be read while this is held, but another can take its place.
#[cfg(windows)]
fn unreadable(path: &Path) -> Option<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_DELETE: u32 = 4;
    Some(fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_DELETE).open(path).unwrap())
}

/// A link to itself: no read gets through, even as root, and a rename replaces it.
#[cfg(unix)]
fn unreadable(path: &Path) -> Option<fs::File> {
    fs::remove_file(path).unwrap();
    std::os::unix::fs::symlink(path, path).unwrap();
    None
}

#[test]
fn a_list_read_whole_is_written_even_when_its_file_reads_no_more() {
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    let mut s = read_slot_state(d.path());
    let held = unreadable(&path);
    assert!(fs::read(&path).is_err());
    s.toggle_favorite(Platform::Gb, "Tetris");
    let wrote = write_slot_state(d.path(), &s);
    drop(held);
    assert!(wrote.is_ok(), "{wrote:?}");
    assert_eq!(fs::read(&path).unwrap(), b"gba/Emerald\ngb/Tetris\n");
}

#[test]
fn the_last_favorite_goes_even_when_its_file_reads_no_more() {
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    let mut s = read_slot_state(d.path());
    let held = unreadable(&path);
    s.toggle_favorite(Platform::Gba, "Emerald");
    let wrote = write_slot_state(d.path(), &s);
    drop(held);
    assert!(wrote.is_ok(), "{wrote:?}");
    assert_eq!(fs::read(&path).unwrap(), b"");
}

/// What was read while the three lists could not be.
fn read_short(d: &tempfile::TempDir) -> SlotState {
    let config = d.path().join("Config");
    let names = ["recents.txt", "favorites.txt", "finished.txt"];
    for name in names {
        fs::rename(config.join(name), config.join(format!("{name}.aside"))).unwrap();
        fs::create_dir(config.join(name)).unwrap();
    }
    let s = read_slot_state(d.path());
    for name in names {
        fs::remove_dir(config.join(name)).unwrap();
        fs::rename(config.join(format!("{name}.aside")), config.join(name)).unwrap();
    }
    s
}

#[test]
fn a_good_read_elsewhere_does_not_make_a_short_state_whole() {
    let d = card(b"gba/Emerald\ngb/Tetris\n");
    let mut s = read_short(&d);
    // The web page reads the card for itself: the state above learns nothing from it.
    assert_eq!(read_slot_state(d.path()).favorites.len(), 2);
    s.toggle_favorite(Platform::Snes, "F-Zero");
    s.toggle_finished(Platform::Snes, "F-Zero");
    s.played(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    for list in [&back.recents, &back.favorites, &back.finished] {
        for stem in ["Emerald", "Tetris", "F-Zero"] {
            assert!(stems(list).contains(&stem), "{stem} lost: {list:?}");
        }
    }
}

/// A short state that put F-Zero in both lists, on a card that has two more games in each.
fn marked_short() -> (tempfile::TempDir, SlotState) {
    let d = card(b"gba/Emerald\ngb/Tetris\n");
    let mut s = read_short(&d);
    s.toggle_favorite(Platform::Snes, "F-Zero");
    s.toggle_finished(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    (d, s)
}

fn both(d: &tempfile::TempDir) -> [String; 2] {
    ["favorites.txt", "finished.txt"]
        .map(|n| fs::read_to_string(d.path().join("Config").join(n)).unwrap())
}

const TWO: &str = "gba/Emerald\ngb/Tetris\n";

#[test]
fn a_game_taken_off_elsewhere_does_not_come_back_from_a_short_state() {
    // At a reload, then at a write that no reload came before.
    for reload in [true, false] {
        let (d, mut s) = marked_short();
        for name in ["favorites.txt", "finished.txt"] {
            fs::write(d.path().join("Config").join(name), TWO).unwrap();
        }
        if reload {
            assert_eq!(s.write_refused_lists(d.path()), [true; 3]);
        } else {
            s.volume = 3;
            write_slot_state(d.path(), &s).unwrap();
        }
        assert_eq!(both(&d), [TWO; 2], "reload: {reload}");
    }
}

#[test]
fn a_game_put_then_taken_off_a_short_state_is_off_the_card() {
    let (d, mut s) = marked_short();
    s.toggle_favorite(Platform::Snes, "F-Zero");
    s.toggle_finished(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(both(&d), [TWO; 2]);
}

#[test]
fn a_short_state_never_writes_over_a_list_that_reads_no_more() {
    for (at, name) in ["favorites.txt", "finished.txt"].into_iter().enumerate() {
        let (d, mut s) = marked_short();
        let whole = both(&d);
        let config = d.path().join("Config");
        s.toggle_favorite(Platform::Gba, "Fusion");
        s.toggle_finished(Platform::Snes, "F-Zero");
        fs::rename(config.join(name), config.join("aside")).unwrap();
        fs::create_dir(config.join(name)).unwrap();
        assert!(write_slot_state(d.path(), &s).is_err(), "{name}");
        fs::remove_dir(config.join(name)).unwrap();
        fs::rename(config.join("aside"), config.join(name)).unwrap();
        assert_eq!(both(&d)[at], whole[at], "{name}");
    }
}

#[test]
fn a_game_taken_off_a_list_read_whole_again_stays_off() {
    let d = card(b"gba/Emerald\ngb/Tetris\n");
    read_short(&d);
    let mut s = read_slot_state(d.path());
    s.toggle_favorite(Platform::Gba, "Emerald");
    s.toggle_finished(Platform::Gba, "Emerald");
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    assert_eq!(stems(&back.favorites), ["Tetris"]);
    assert_eq!(stems(&back.finished), ["Tetris"]);
}

#[test]
fn the_signs_of_windows_ansi_come_back() {
    // ’ and œ, as Notepad saves them in ANSI, and the byte Windows gives no sign.
    let d = card(b"gba/L\x92\x9Cuf \x80\ngb/A\x81\n");
    assert_eq!(stems(&read_slot_state(d.path()).favorites), ["L’œuf €", "A\u{81}"]);
}

#[test]
fn a_byte_order_mark_costs_no_first_line() {
    let d = card(b"\xEF\xBB\xBFgba/Emerald\r\ngb/Tetris\r\n");
    let mut s = read_slot_state(d.path());
    assert_eq!(stems(&s.favorites), ["Emerald", "Tetris"]);
    s.toggle_favorite(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    assert_eq!(back.favorites.len(), 3);
    assert!(stems(&back.favorites).contains(&"Emerald"));
}

/// What is at `path` is not read, holds no other list back, and is still there after the writes.
fn is_left_alone(root: &Path, path: &Path) {
    let mut s = read_slot_state(root);
    assert!(s.clock_set && s.favorites.is_empty(), "read: {} games", s.favorites.len());
    assert_eq!(stems(&s.finished), ["Emerald"]);
    let before = fs::symlink_metadata(path).unwrap();
    // Nothing to add to it: nothing to say either.
    write_slot_state(root, &s).unwrap();
    s.toggle_favorite(Platform::Gb, "Tetris");
    assert!(write_slot_state(root, &s).is_err(), "a list was not written and nothing says so");
    let after = fs::symlink_metadata(path).unwrap();
    assert_eq!((after.file_type(), after.len()), (before.file_type(), before.len()));
}

#[test]
fn a_list_past_its_bound_is_neither_read_nor_written_over() {
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    let mut huge = b"gba/Emerald\ngb/".to_vec();
    huge.resize(4 * 1024 * 1024 + 1, b'a');
    fs::write(&path, &huge).unwrap();
    is_left_alone(d.path(), &path);
    assert!(fs::read(&path).unwrap() == huge);
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_list_is_neither_followed_nor_replaced() {
    let d = card(b"gba/Emerald\n");
    let (path, aside) = (d.path().join("Config/favorites.txt"), d.path().join("aside"));
    fs::rename(&path, &aside).unwrap();
    std::os::unix::fs::symlink(&aside, &path).unwrap();
    is_left_alone(d.path(), &path);
    assert_eq!(fs::read(&aside).unwrap(), b"gba/Emerald\n");
}

#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_a_list_holds_nothing_up() {
    use std::os::unix::ffi::OsStrExt;
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    fs::remove_file(&path).unwrap();
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let root = d.path().to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        is_left_alone(&root, &path);
        let _ = tx.send(());
    });
    let done = rx.recv_timeout(std::time::Duration::from_secs(5));
    assert_ne!(done, Err(std::sync::mpsc::RecvTimeoutError::Timeout), "held by the pipe");
    reader.join().unwrap();
}

#[test]
fn a_game_listed_twice_keeps_its_first_place() {
    let d = card(b"gba/Emerald\ngb/Tetris\nGBA/Emerald\ngb/Emerald\ngb/Tetris\ngba/Doom\n");
    let games = |s: &SlotState| -> Vec<_> {
        s.finished.iter().map(|r| (r.platform, r.stem.clone())).collect()
    };
    let once = [
        (Platform::Gba, "Emerald".to_string()),
        (Platform::Gb, "Tetris".to_string()),
        (Platform::Gb, "Emerald".to_string()),
        (Platform::Gba, "Doom".to_string()),
    ];
    assert_eq!(games(&read_slot_state(d.path())), once);
    // Merged into what was marked while the list could not be read: that comes first.
    let mut s = read_short(&d);
    s.toggle_finished(Platform::Gb, "Tetris");
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(
        fs::read(d.path().join("Config/finished.txt")).unwrap(),
        b"gb/Tetris\ngba/Emerald\ngb/Emerald\ngba/Doom\n"
    );
}

#[test]
fn a_recents_file_past_its_bound_starts_over() {
    let huge = b"gba/Emerald\n".repeat(5 * 1024 * 1024 / 12);
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/recents.txt");
    fs::write(&path, &huge).unwrap();
    // Ten games at most: nothing in there is worth an alarm at every write.
    let mut s = read_slot_state(d.path());
    assert!(s.recents.is_empty() && !s.unread.recents);
    assert_eq!(stems(&s.favorites), ["Emerald"]);
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"");
    s.played(Platform::Gb, "Tetris");
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"gb/Tetris\n");
    // Out of reach at first, too big since.
    let mut s = read_short(&d);
    fs::write(&path, &huge).unwrap();
    s.played(Platform::Snes, "F-Zero");
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"snes/F-Zero\n");
}

#[test]
fn a_recent_no_file_can_be_named_after_is_dropped() {
    const BOUND: usize = 4 * 1024 * 1024;
    // The longest name FAT takes, 255 UTF-16 units of three bytes each: that one is kept.
    let longest = "\u{30dd}".repeat(255);
    let mut ansi = b"gb/".to_vec();
    ansi.resize(BOUND * 5 / 8, 0xE9);
    let mut full = b"gb/".to_vec();
    full.resize(BOUND - longest.len() - 5, b'a');
    for line in [ansi, full] {
        let bytes = [format!("gba/{longest}\n").as_bytes(), &line[..]].concat();
        let d = card(b"gba/Emerald\n");
        let path = d.path().join("Config/recents.txt");
        fs::write(&path, &bytes).unwrap();
        let mut s = read_slot_state(d.path());
        assert!(!s.unread.recents);
        s.played(Platform::Gb, "Tetris");
        write_slot_state(d.path(), &s).unwrap();
        assert!(stems(&read_slot_state(d.path()).recents) == ["Tetris", longest.as_str()]);
        // Out of reach at first: the same line comes in by the merge.
        let mut s = read_short(&d);
        fs::write(&path, &bytes).unwrap();
        s.played(Platform::Snes, "F-Zero");
        write_slot_state(d.path(), &s).unwrap();
        assert!(stems(&read_slot_state(d.path()).recents) == ["F-Zero", longest.as_str()]);
    }
}

#[test]
fn a_list_is_never_written_past_what_is_read_back() {
    const BOUND: usize = 4 * 1024 * 1024;
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    let mut full = b"gba/Emerald\ngb/".to_vec();
    full.resize(BOUND - 1, b'a');
    full.push(b'\n');
    fs::write(&path, &full).unwrap();
    let mut s = read_slot_state(d.path());
    assert_eq!(s.favorites.len(), 2);
    write_slot_state(d.path(), &s).unwrap();
    s.toggle_favorite(Platform::Gb, "Tetris");
    assert!(write_slot_state(d.path(), &s).is_err(), "written past the bound");
    assert!(fs::read(&path).unwrap() == full);
    // In ANSI under the bound, in UTF-8 over it: each é takes a second byte.
    let mut ansi = b"gb/".to_vec();
    ansi.resize(BOUND * 5 / 8, 0xE9);
    fs::write(&path, &ansi).unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(s.favorites.len(), 1);
    assert!(write_slot_state(d.path(), &s).is_err(), "written past the bound");
    assert!(fs::read(&path).unwrap() == ansi);
}

/// An open for reading lets go a writer that waits at the pipe: here none comes.
#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_a_list_is_not_even_opened() {
    use std::os::unix::{ffi::OsStrExt, fs::OpenOptionsExt};
    use std::time::Duration;
    let d = card(b"gba/Emerald\n");
    let path = d.path().join("Config/favorites.txt");
    fs::remove_file(&path).unwrap();
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let (tx, rx) = std::sync::mpsc::channel();
    let to = path.clone();
    let writer = std::thread::spawn(move || {
        let pipe = fs::OpenOptions::new().write(true).open(to);
        let _ = tx.send(());
        drop(pipe);
    });
    // Time for the writer to be waiting.
    std::thread::sleep(Duration::from_millis(300));
    assert!(read_slot_state(d.path()).unread.favorites);
    let let_go = rx.recv_timeout(Duration::from_millis(300)).is_ok();
    let _reader = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&path)
        .unwrap();
    writer.join().unwrap();
    assert!(!let_go, "the pipe was opened");
}
