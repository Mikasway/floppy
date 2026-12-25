//! Favorites and Finished while the player is at the shelf: what is noted as agreed is what both
//! consoles had, and the shelf does not write its lists over what a sync brought.

use slot::sync::conf::SyncConf;
use slot::sync::proto;
use slot::sync::session::{self, Failure, Outcome};
use slot_store::{read_slot_state, write_slot_state, Platform, SlotState};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, SystemTime};

const FAVORITES: &str = "Config/favorites.txt";
const FINISHED: &str = "Config/finished.txt";
const SAVE: &str = "Saves/GB/Tetris.sav";
const X: &str = "gba/Emerald\n";
const XY: &str = "gba/Emerald\ngb/Tetris\n";

struct Console {
    card: tempfile::TempDir,
    conf: SyncConf,
}

impl Console {
    fn root(&self) -> &Path {
        self.card.path()
    }

    fn write(&self, path: &str, text: &str) {
        write(self.root(), path, text);
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root().join(path)).unwrap_or_default()
    }

    fn games(&self, list: &str) -> BTreeSet<String> {
        self.read(list).lines().map(String::from).collect()
    }
}

fn write(root: &Path, path: &str, text: &str) {
    let to = root.join(path);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, text).unwrap();
}

fn set(lines: &str) -> BTreeSet<String> {
    lines.lines().map(String::from).collect()
}

/// Two consoles of a group, `lists` on both cards.
fn pair(lists: &str) -> (Console, Console) {
    let group = Some(proto::random::<32>());
    let console = |id: &str| Console {
        card: tempfile::tempdir().unwrap(),
        conf: SyncConf {
            id: id.to_string(),
            group,
            peers: Vec::new(),
        },
    };
    let (a, b) = (console("aaaa0001"), console("bbbb0002"));
    for c in [&a, &b] {
        c.write(FAVORITES, lists);
        c.write(FINISHED, lists);
    }
    (a, b)
}

fn connected() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (to, listener.accept().unwrap().0)
}

fn sync(caller: &Console, called: &Console) -> Result<Outcome, Failure> {
    let (to, from) = connected();
    std::thread::scope(|s| {
        s.spawn(|| session::answer(from, called.root(), &called.conf, false));
        session::call(to, caller.root(), &caller.conf, &called.conf.id)
    })
}

/// Stands between two consoles: what one says goes to the other, and `at` hears each line of the
/// caller before it is passed on. No clock: the called one has not read the line yet.
fn sync_heard(
    caller: &Console,
    called: &Console,
    mut at: impl FnMut(&str) + Send,
) -> Result<Outcome, Failure> {
    let ((to, near), (far, from)) = (connected(), connected());
    std::thread::scope(|s| {
        s.spawn(|| session::answer(from, called.root(), &called.conf, false));
        let (mut back, mut back_to) = (far.try_clone().unwrap(), near.try_clone().unwrap());
        s.spawn(move || {
            let _ = std::io::copy(&mut back, &mut back_to);
        });
        s.spawn(move || {
            let (mut r, mut w) = (BufReader::new(near), far);
            let mut line = String::new();
            while r.read_line(&mut line).is_ok_and(|n| n > 0) {
                at(line.trim_end());
                let size = match line.split(' ').collect::<Vec<_>>()[..] {
                    ["PUT", _, size, ..] => size.parse().unwrap(),
                    _ => 0,
                };
                let mut bytes = vec![0; size];
                r.read_exact(&mut bytes).unwrap();
                let _ = w
                    .write_all(line.as_bytes())
                    .and_then(|()| w.write_all(&bytes));
                line.clear();
            }
            let _ = w.shutdown(std::net::Shutdown::Both);
        });
        session::call(to, caller.root(), &caller.conf, &called.conf.id)
    })
}

/// The player marks a game on `card` when the caller first says a line starting with `when`.
fn marked_when<'a>(card: &'a Path, when: &'static str) -> impl FnMut(&str) + Send + 'a {
    let mut marked = false;
    move |line| {
        if line.starts_with(when) && !std::mem::replace(&mut marked, true) {
            for list in [FAVORITES, FINISHED] {
                let text = std::fs::read_to_string(card.join(list)).unwrap();
                write(card, list, &format!("{text}gba/Late\n"));
            }
        }
    }
}

/// `Late` is on both cards after one more sync, whoever calls, with all of `rest`.
fn late_reaches_both(a: Console, b: Console, a_calls: bool, rest: &str) {
    let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
    sync(caller, called).unwrap();
    for list in [FAVORITES, FINISHED] {
        let all = set(&format!("{rest}gba/Late\n"));
        assert_eq!(a.games(list), all, "{list}, here, a_calls {a_calls}");
        assert_eq!(b.games(list), all, "{list}, there, a_calls {a_calls}");
    }
}

// ------------------------------------------------------------- what is noted as agreed

#[test]
fn a_game_marked_while_the_saves_pass_is_not_agreed_where_it_calls() {
    for a_calls in [true, false] {
        let (a, b) = pair(X);
        a.write(SAVE, "mine");
        sync_heard(&a, &b, marked_when(a.root(), "PUT")).unwrap();
        assert_eq!(b.read(SAVE), "mine");
        late_reaches_both(a, b, a_calls, X);
    }
}

#[test]
fn a_game_marked_while_the_saves_pass_is_not_agreed_where_it_is_called() {
    for a_calls in [true, false] {
        let (a, b) = pair(X);
        a.write(SAVE, "mine");
        sync_heard(&a, &b, marked_when(b.root(), "PUT")).unwrap();
        late_reaches_both(a, b, a_calls, X);
    }
}

#[test]
fn a_game_marked_while_a_list_comes_stays_where_it_calls() {
    let (a, b) = pair(X);
    for list in [FAVORITES, FINISHED] {
        b.write(list, XY);
    }
    sync_heard(&a, &b, marked_when(a.root(), "GET")).unwrap();
    assert!(a.games(FAVORITES).contains("gba/Late"), "written over");
    late_reaches_both(a, b, true, XY);
}

#[test]
fn a_game_marked_while_a_list_comes_stays_where_it_is_called() {
    let (a, b) = pair(X);
    for list in [FAVORITES, FINISHED] {
        a.write(list, XY);
    }
    // Read and given to the caller: a list it sends back does not know of the new mark.
    sync_heard(&a, &b, marked_when(b.root(), "PUT")).unwrap();
    assert!(b.games(FAVORITES).contains("gba/Late"), "written over");
    late_reaches_both(a, b, true, XY);
}

// ------------------------------------------------------------- the shelf, not yet told

/// The shelf of `c`, that read its card and changes nothing.
fn shelf(c: &Console) -> SlotState {
    read_slot_state(c.root())
}

/// `a` and `b` agreed on [`X`], and `b` marked one more since. The shelf of `a` as it was.
fn one_more_there() -> (Console, Console, SlotState) {
    let (a, b) = pair(X);
    sync(&a, &b).unwrap();
    for list in [FAVORITES, FINISHED] {
        b.write(list, XY);
    }
    let shelf = shelf(&a);
    (a, b, shelf)
}

fn both_have(a: &Console, b: &Console, lines: &str) {
    for list in [FAVORITES, FINISHED] {
        assert_eq!(a.games(list), set(lines), "{list}, here");
        assert_eq!(b.games(list), set(lines), "{list}, there");
    }
}

#[test]
fn the_shelf_writing_before_it_reads_again_loses_nothing_that_came() {
    for a_calls in [true, false] {
        let (a, b, shelf) = one_more_there();
        sync(&a, &b).unwrap();
        // Twice: the first write must not make what it kept look taken off.
        write_slot_state(a.root(), &shelf).unwrap();
        write_slot_state(a.root(), &shelf).unwrap();
        match a_calls {
            true => sync(&a, &b).unwrap(),
            false => sync(&b, &a).unwrap(),
        };
        both_have(&a, &b, XY);
    }
}

#[test]
fn a_mark_put_before_the_shelf_reads_again_stays_with_what_came() {
    let (a, b, mut shelf) = one_more_there();
    sync(&a, &b).unwrap();
    shelf.toggle_favorite(Platform::Snes, "Zelda");
    shelf.toggle_finished(Platform::Snes, "Zelda");
    write_slot_state(a.root(), &shelf).unwrap();
    sync(&a, &b).unwrap();
    both_have(&a, &b, &format!("{XY}snes/Zelda\n"));
}

#[test]
fn a_mark_taken_off_before_the_shelf_reads_again_goes_on_both() {
    let (a, b, mut shelf) = one_more_there();
    sync(&a, &b).unwrap();
    shelf.toggle_favorite(Platform::Gba, "Emerald");
    shelf.toggle_finished(Platform::Gba, "Emerald");
    write_slot_state(a.root(), &shelf).unwrap();
    sync(&a, &b).unwrap();
    both_have(&a, &b, "gb/Tetris\n");
}

#[test]
fn a_mark_taken_off_there_does_not_come_back_from_the_shelf() {
    let (a, b) = pair(XY);
    sync(&a, &b).unwrap();
    let shelf = shelf(&a);
    for list in [FAVORITES, FINISHED] {
        b.write(list, X);
    }
    sync(&a, &b).unwrap();
    write_slot_state(a.root(), &shelf).unwrap();
    sync(&a, &b).unwrap();
    both_have(&a, &b, X);
}

/// The called console noted the sync, the caller could not: it ends there, and the shelf writes
/// before it reads again.
#[test]
fn a_sync_noted_only_where_it_is_called_loses_nothing_to_the_shelf() {
    let (a, b, shelf) = one_more_there();
    let noted = a.root().join("Config/sync/bbbb0002/base.txt");
    assert!(noted.is_file(), "the base is not where this test blocks it");
    std::fs::remove_file(&noted).unwrap();
    std::fs::create_dir_all(noted.join("in the way")).unwrap();
    assert!(sync(&a, &b).is_err());
    assert_eq!(a.games(FAVORITES), set(XY));
    write_slot_state(a.root(), &shelf).unwrap();
    sync(&b, &a).unwrap_err();
    both_have(&a, &b, XY);
}

// --------------------------------------------------------- what the player does still goes

#[test]
fn a_mark_taken_off_goes_on_both_whoever_calls() {
    for a_calls in [true, false] {
        let (a, b) = pair(XY);
        sync(&a, &b).unwrap();
        let mut shelf = shelf(&a);
        shelf.toggle_favorite(Platform::Gb, "Tetris");
        shelf.toggle_finished(Platform::Gb, "Tetris");
        write_slot_state(a.root(), &shelf).unwrap();
        match a_calls {
            true => sync(&a, &b).unwrap(),
            false => sync(&b, &a).unwrap(),
        };
        both_have(&a, &b, X);
    }
}

#[test]
fn a_mark_put_goes_on_both_whoever_calls() {
    for a_calls in [true, false] {
        let (a, b) = pair(X);
        sync(&a, &b).unwrap();
        let mut shelf = shelf(&a);
        shelf.toggle_favorite(Platform::Gb, "Tetris");
        shelf.toggle_finished(Platform::Gb, "Tetris");
        write_slot_state(a.root(), &shelf).unwrap();
        match a_calls {
            true => sync(&a, &b).unwrap(),
            false => sync(&b, &a).unwrap(),
        };
        both_have(&a, &b, XY);
    }
}

#[test]
fn a_sync_with_nothing_changed_writes_no_list() {
    let (a, b, shelf) = one_more_there();
    sync(&a, &b).unwrap();
    write_slot_state(a.root(), &shelf).unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let lists = || {
        [&a, &b]
            .into_iter()
            .flat_map(|c| [FAVORITES, FINISHED].map(|l| c.root().join(l)))
    };
    for list in lists() {
        let f = std::fs::File::options().write(true).open(list).unwrap();
        f.set_modified(old).unwrap();
    }
    for (caller, called) in [(&a, &b), (&b, &a)] {
        let out = sync(caller, called).unwrap();
        assert_eq!((out.pulled, out.pushed, out.lists), (0, 0, false));
    }
    write_slot_state(a.root(), &shelf).unwrap();
    for list in lists() {
        assert_eq!(
            std::fs::metadata(&list).unwrap().modified().unwrap(),
            old,
            "{list:?}"
        );
    }
}
