//! Syncing the merged lists (favorites, finished) when one is there and cannot be read, or when
//! what the other console sends is no list: no line is lost, nothing is written over.

use slot::sync::conf::SyncConf;
use slot::sync::files;
use slot::sync::proto;
use slot::sync::session::{self, Failure};
use slot_store::LIST_MAX;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;

const FAVORITES: &str = "Config/favorites.txt";
const FINISHED: &str = "Config/finished.txt";
const AGREED: &str = "gba/Emerald\ngb/Tetris\n";
const SAVE: &str = "Saves/GB/Tetris.sav";

fn write(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
}

fn read(root: &Path, path: &str) -> Option<Vec<u8>> {
    std::fs::read(root.join(path)).ok()
}

fn games(root: &Path) -> BTreeSet<String> {
    let text = String::from_utf8(read(root, FAVORITES).unwrap_or_default()).unwrap();
    text.lines().map(String::from).collect()
}

struct Console {
    card: tempfile::TempDir,
    conf: SyncConf,
}

impl Console {
    fn root(&self) -> &Path {
        self.card.path()
    }
}

fn console(group: [u8; 32], id: &str) -> Console {
    Console {
        card: tempfile::tempdir().unwrap(),
        conf: SyncConf {
            id: id.to_string(),
            group: Some(group),
            peers: Vec::new(),
        },
    }
}

fn pair() -> (Console, Console) {
    let group = proto::random::<32>();
    (console(group, "aaaa0001"), console(group, "bbbb0002"))
}

type Answered = std::thread::JoinHandle<Result<session::Outcome, Failure>>;

/// `called` waits for one call.
fn waiting(called: &Console) -> (TcpStream, Answered) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (root, conf) = (called.root().to_path_buf(), called.conf.clone());
    let answered = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        session::answer(s, &root, &conf, false)
    });
    (to, answered)
}

/// One sync between `a` and `b`, `a` calling or being called.
fn sync(a: &Console, b: &Console, a_calls: bool) -> Result<session::Outcome, Failure> {
    let (caller, called) = if a_calls { (a, b) } else { (b, a) };
    let (to, answered) = waiting(called);
    let out = session::call(to, caller.root(), &caller.conf, &called.conf.id);
    let _ = answered.join().unwrap();
    out
}

/// The other end of a session, spoken by hand.
struct Hand {
    r: BufReader<TcpStream>,
    w: TcpStream,
}

impl Hand {
    fn new(stream: TcpStream) -> Hand {
        Hand {
            w: stream.try_clone().unwrap(),
            r: BufReader::new(stream),
        }
    }

    fn line(&mut self) -> String {
        let mut l = String::new();
        let _ = self.r.read_line(&mut l);
        l.trim_end().to_string()
    }

    fn say(&mut self, line: &str) {
        let _ = writeln!(self.w, "{line}");
    }

    /// Calls as `caller`, up to the first request.
    fn calling(stream: TcpStream, caller: &Console) -> Hand {
        let mut hand = Hand::new(stream);
        let mine = proto::random::<16>();
        hand.say(&format!(
            "{} SYNC {} {}",
            proto::MAGIC,
            caller.conf.id,
            proto::hex(&mine)
        ));
        let hello = hand.line();
        let theirs = nonce(hello.split(' ').nth(2).unwrap());
        let key = caller.conf.group.unwrap();
        hand.say(&proto::hex(&proto::proof(&key, "c", &mine, &theirs)));
        assert_eq!(hand.line(), "GO");
        hand
    }

    /// Answers as `called`, up to the first request.
    fn called(stream: TcpStream, conf: &SyncConf) -> Hand {
        let mut hand = Hand::new(stream);
        let hello = hand.line();
        let theirs = nonce(hello.split(' ').nth(3).unwrap());
        let mine = proto::random::<16>();
        let proof = proto::proof(&conf.group.unwrap(), "s", &theirs, &mine);
        hand.say(&format!(
            "OK {} {} {}",
            conf.id,
            proto::hex(&mine),
            proto::hex(&proof)
        ));
        hand.line();
        hand.say("GO");
        hand
    }
}

fn nonce(hex: &str) -> [u8; 16] {
    proto::unhex(hex).unwrap().try_into().unwrap()
}

/// `a` calls a console that lists `listed`, answers a GET with `data`, and notes what is asked.
fn call_a_hand(
    a: &Console,
    b: &Console,
    listed: String,
    data: Vec<u8>,
) -> (Result<session::Outcome, Failure>, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let conf = b.conf.clone();
    let answered = std::thread::spawn(move || {
        let (s, _) = listener.accept().unwrap();
        let mut hand = Hand::called(s, &conf);
        let mut asked = Vec::new();
        loop {
            let line = hand.line();
            match line.split(' ').next().unwrap() {
                "LIST" => hand.say(&format!("{listed}\nEND")),
                "GET" => {
                    let _ = hand.w.write_all(&data);
                }
                // As an older console does.
                "FORGET" => hand.say("NO"),
                "BASE" => hand.say("OK"),
                "CHOICES" => {
                    hand.say("NO");
                    continue;
                }
                _ => return asked,
            }
            asked.push(line);
            if asked.last().unwrap().starts_with("GET") {
                // Nothing more comes: whoever waits for it learns so.
                let _ = hand.w.flush();
                if !data.ends_with(b"\n") {
                    let _ = hand.w.shutdown(Shutdown::Write);
                }
            }
        }
    });
    let out = session::call(to, a.root(), &a.conf, &b.conf.id);
    (out, answered.join().unwrap())
}

// ------------------------------------------------------------------------------ not read

fn a_folder(list: &Path) {
    std::fs::remove_file(list).unwrap();
    std::fs::create_dir(list).unwrap();
}

fn past_its_bound(list: &Path) {
    let f = std::fs::File::options().write(true).open(list).unwrap();
    f.set_len(LIST_MAX + 1).unwrap();
}

#[cfg(unix)]
fn a_link(list: &Path) {
    let kept = list.with_extension("kept");
    std::fs::rename(list, &kept).unwrap();
    std::os::unix::fs::symlink(&kept, list).unwrap();
}

const DAMAGES: &[fn(&Path)] = &[
    a_folder,
    past_its_bound,
    #[cfg(unix)]
    a_link,
];

/// What stands at `list`, without following it: folder, link, size.
fn standing(list: &Path) -> (bool, bool, u64) {
    let m = std::fs::symlink_metadata(list).unwrap();
    let size = if m.is_file() { m.len() } else { 0 };
    (m.is_dir(), m.is_symlink(), size)
}

fn take_away(list: &Path) {
    match standing(list).0 {
        true => std::fs::remove_dir(list).unwrap(),
        false => std::fs::remove_file(list).unwrap(),
    }
}

/// Two consoles agree on their favorites, then `a`'s cannot be read for one sync, during which
/// `b` adds a game. The player mends it into `mended` (`None`: takes away what was in the way).
/// Whichever console calls each time, no line either holds is lost at the next sync.
fn nothing_is_lost_once_mended(mended: Option<&str>) {
    for (n, damage) in DAMAGES.iter().enumerate() {
        for broken_calls in [false, true] {
            for mended_calls in [false, true] {
                let said = format!("damage {n}, calls: {broken_calls} then {mended_calls}");
                let (a, b) = pair();
                write(a.root(), FAVORITES, AGREED);
                sync(&a, &b, true).unwrap();
                let list = a.root().join(FAVORITES);
                damage(&list);
                let damaged = standing(&list);
                let grown = format!("{AGREED}gb/Zelda\n");
                write(b.root(), FAVORITES, &grown);
                write(a.root(), "Saves/GBA/Emerald.sav", b"from A");
                write(b.root(), SAVE, b"from B");
                let out = sync(&a, &b, broken_calls);
                assert_eq!(
                    read(b.root(), FAVORITES).unwrap(),
                    grown.as_bytes(),
                    "{said}"
                );
                assert_eq!(standing(&list), damaged, "written over, {said}");
                out.unwrap();
                // The rest of the sync went on.
                assert_eq!(read(b.root(), "Saves/GBA/Emerald.sav").unwrap(), b"from A");
                assert_eq!(read(a.root(), SAVE).unwrap(), b"from B");

                take_away(&list);
                if let Some(text) = mended {
                    write(a.root(), FAVORITES, text);
                }
                let mut whole = games(a.root());
                whole.extend(games(b.root()));
                sync(&a, &b, mended_calls).unwrap();
                assert_eq!(games(a.root()), whole, "once mended, {said}");
                assert_eq!(games(b.root()), whole, "once mended, {said}");

                // Agreed again: a game taken away goes on both, as before.
                write(b.root(), FAVORITES, "gb/Zelda\n");
                sync(&a, &b, mended_calls).unwrap();
                assert_eq!(read(a.root(), FAVORITES).unwrap(), b"gb/Zelda\n", "{said}");
            }
        }
    }
}

#[test]
fn a_list_back_as_it_was_loses_nothing() {
    nothing_is_lost_once_mended(Some(AGREED));
}

#[test]
fn a_list_back_with_one_more_loses_nothing() {
    nothing_is_lost_once_mended(Some("gba/Emerald\ngb/Tetris\ngba/Golden Sun\n"));
}

/// The price: a game taken off the list while it was not read comes back.
#[test]
fn a_list_back_with_one_less_gets_it_again() {
    nothing_is_lost_once_mended(Some("gba/Emerald\n"));
}

#[test]
fn a_list_mended_by_taking_it_away_loses_nothing() {
    nothing_is_lost_once_mended(None);
}

#[test]
fn a_list_taken_away_then_started_again_loses_nothing() {
    nothing_is_lost_once_mended(Some("gba/Golden Sun\n"));
}

/// The sync that leaves `a`'s list out stops before its end (`b` cannot take a save). Then the
/// list is mended, and no line is lost whichever console calls.
fn nothing_is_lost_after_a_sync_cut_short(mended: Option<&str>, mended_calls: bool) {
    let (a, b) = pair();
    write(a.root(), FAVORITES, AGREED);
    sync(&a, &b, true).unwrap();
    let list = a.root().join(FAVORITES);
    a_folder(&list);
    write(a.root(), SAVE, b"from A");
    std::fs::create_dir_all(b.root().join(SAVE)).unwrap();
    let out = sync(&a, &b, true);
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");

    std::fs::remove_dir(b.root().join(SAVE)).unwrap();
    take_away(&list);
    if let Some(text) = mended {
        write(a.root(), FAVORITES, text);
    }
    let mut whole = games(a.root());
    whole.extend(games(b.root()));
    sync(&a, &b, mended_calls).unwrap();
    assert_eq!(games(a.root()), whole, "mended: {mended:?}");
    assert_eq!(games(b.root()), whole, "mended: {mended:?}");
}

#[test]
fn cut_short_then_taken_away_the_other_console_calls() {
    nothing_is_lost_after_a_sync_cut_short(None, false);
}

#[test]
fn cut_short_then_started_again_the_other_console_calls() {
    nothing_is_lost_after_a_sync_cut_short(Some("gba/Golden Sun\n"), false);
}

#[test]
fn cut_short_then_the_same_console_calls() {
    nothing_is_lost_after_a_sync_cut_short(None, true);
    nothing_is_lost_after_a_sync_cut_short(Some("gba/Golden Sun\n"), true);
}

#[test]
fn a_list_neither_console_reads_is_left_on_both() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        write(a.root(), FAVORITES, AGREED);
        sync(&a, &b, true).unwrap();
        for c in [&a, &b] {
            a_folder(&c.root().join(FAVORITES));
        }
        write(a.root(), SAVE, b"from A");
        sync(&a, &b, a_calls).unwrap();
        assert_eq!(read(b.root(), SAVE).unwrap(), b"from A");
        for c in [&a, &b] {
            assert!(standing(&c.root().join(FAVORITES)).0);
            take_away(&c.root().join(FAVORITES));
        }
        write(b.root(), FAVORITES, AGREED);
        sync(&a, &b, a_calls).unwrap();
        assert_eq!(read(a.root(), FAVORITES).unwrap(), AGREED.as_bytes());
        assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
    }
}

/// A list the player did delete still takes its lines away on the other console.
#[test]
fn a_deleted_list_still_goes_on_both() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        write(a.root(), FAVORITES, AGREED);
        sync(&a, &b, true).unwrap();
        assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
        std::fs::remove_file(a.root().join(FAVORITES)).unwrap();
        sync(&a, &b, a_calls).unwrap();
        assert_eq!(read(b.root(), FAVORITES).unwrap(), b"");
    }
}

/// Saved in ANSI on a PC: neither rewritten with broken accents, nor in the way of the saves.
#[test]
fn a_list_that_is_not_utf_8_is_left_as_it_is() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        let ansi = b"gba/Pok\xe9mon\n";
        write(a.root(), FAVORITES, ansi);
        write(b.root(), FAVORITES, AGREED);
        write(a.root(), SAVE, b"from A");
        let out = sync(&a, &b, a_calls);
        assert!(out.is_ok(), "a calls: {a_calls}: {out:?}");
        assert_eq!(read(a.root(), FAVORITES).unwrap(), ansi);
        assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
        assert_eq!(read(b.root(), SAVE).unwrap(), b"from A");
    }
}

/// An older console knows nothing of lists left out: it is told the list is there, then that it
/// cannot have it, and stops. The console it called loses nothing for it once mended.
#[test]
fn an_older_caller_stops_and_nothing_is_lost_here() {
    let (a, b) = pair();
    write(a.root(), FAVORITES, AGREED);
    sync(&a, &b, true).unwrap();
    let list = b.root().join(FAVORITES);
    a_folder(&list);
    let (to, answered) = waiting(&b);
    let mut older = Hand::calling(to, &a);
    older.say("LIST");
    let (path, _) = files::parse_manifest_line(&older.line()).expect("the list was not named");
    assert_eq!(path, FAVORITES);
    assert_eq!(older.line(), "END");
    older.say(&format!("GET {FAVORITES}"));
    assert_eq!(older.line(), "NONE");
    older.say(&format!("PUT 1 5 {FAVORITES}\ngb/X"));
    assert_eq!(older.line(), "NO", "written over");
    older.say("BYE");
    answered.join().unwrap().unwrap();
    assert!(standing(&list).0);

    take_away(&list);
    sync(&a, &b, false).unwrap();
    assert_eq!(read(a.root(), FAVORITES).unwrap(), AGREED.as_bytes());
    assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
}

// ---------------------------------------------------------------------- what comes is no list

#[test]
fn what_is_no_list_is_not_written_over_one() {
    let (a, _) = pair();
    write(a.root(), FAVORITES, AGREED);
    let long = vec![b'a'; LIST_MAX as usize + 1];
    for bytes in [&long[..], b"gba/Pok\xe9mon\n"] {
        assert!(files::put(a.root(), FAVORITES, bytes, 0).is_err());
        assert_eq!(read(a.root(), FAVORITES).unwrap(), AGREED.as_bytes());
    }
    files::put(a.root(), FAVORITES, &long[1..], 0).unwrap();
}

/// Refused on what is announced: nothing of it is waited for.
#[test]
fn a_list_pushed_past_its_bound_is_refused_before_it_comes() {
    let (a, b) = pair();
    write(b.root(), FAVORITES, AGREED);
    let (to, answered) = waiting(&b);
    let mut hand = Hand::calling(to, &a);
    hand.say(&format!("PUT 1 {} {FAVORITES}", LIST_MAX + 1));
    hand.w.shutdown(Shutdown::Write).unwrap();
    assert_eq!(hand.line(), "NO");
    let _ = answered.join().unwrap();
    assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
}

fn listed(sha: char, size: u64, path: &str) -> String {
    format!("{} 1 {size} {path}", sha.to_string().repeat(64))
}

#[test]
fn a_list_sent_past_its_bound_is_refused_before_it_comes() {
    let (a, b) = pair();
    write(a.root(), FAVORITES, AGREED);
    let data = format!("DATA {}\ngb/X", LIST_MAX + 1).into_bytes();
    let (out, _) = call_a_hand(&a, &b, listed('1', 5, FAVORITES), data);
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");
    assert_eq!(read(a.root(), FAVORITES).unwrap(), AGREED.as_bytes());
}

/// `a` holds a list; the other console's is left out, and `a`'s stays as it is.
fn left_out(listed: String, data: &[u8], asks: &[&str]) {
    let (a, b) = pair();
    write(a.root(), FAVORITES, AGREED);
    let (out, asked) = call_a_hand(&a, &b, listed, data.to_vec());
    out.unwrap();
    assert_eq!(asked, asks);
    assert_eq!(read(a.root(), FAVORITES).unwrap(), AGREED.as_bytes());
}

#[test]
fn a_list_too_long_there_is_not_asked_for() {
    let asks = [
        "LIST",
        "FORGET Config/favorites.txt",
        "BASE Config/favorites.txt",
    ];
    left_out(listed('1', LIST_MAX + 1, FAVORITES), b"\n", &asks);
}

#[test]
fn a_list_said_not_read_there_is_not_asked_for() {
    let asks = [
        "LIST",
        "FORGET Config/favorites.txt",
        "BASE Config/favorites.txt",
    ];
    left_out(listed('0', 0, FAVORITES), b"\n", &asks);
}

/// Whatever stops the sync later, the other console has forgotten it too.
#[test]
fn a_list_left_out_is_said_before_anything_is_asked_for() {
    let two = [listed('1', 24, FAVORITES), listed('0', 0, FINISHED)].join("\n");
    let data = format!("DATA {}\n{AGREED}", AGREED.len());
    let asks = [
        "LIST",
        "FORGET Config/finished.txt",
        "GET Config/favorites.txt",
        "BASE Config/finished.txt",
    ];
    left_out(two, data.as_bytes(), &asks);
}

/// `a` calls a console that cannot read any of `lists`, and that goes away when it hears `last`:
/// what was agreed for them is forgotten here already.
fn forgotten_here_though_it_stops(lists: &[&str], last: &str) {
    let (a, b) = pair();
    for list in lists {
        write(a.root(), list, AGREED);
    }
    sync(&a, &b, true).unwrap();
    for list in lists {
        assert!(files::base_lines(a.root(), &b.conf.id, list).is_some());
    }
    let unread: String = lists.iter().map(|l| listed('0', 0, l) + "\n").collect();
    let stop = last.to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let conf = b.conf.clone();
    let answered = std::thread::spawn(move || {
        let mut hand = Hand::called(listener.accept().unwrap().0, &conf);
        loop {
            let line = hand.line();
            match line.split(' ').next().unwrap() {
                verb if verb == stop => return line,
                "LIST" => hand.say(&format!("{unread}END")),
                "FORGET" => hand.say("OK"),
                _ => return line,
            }
        }
    });
    assert!(session::call(to, a.root(), &a.conf, &b.conf.id).is_err());
    assert_eq!(answered.join().unwrap(), format!("{last} {}", lists[0]));
    for list in lists {
        let lines = files::base_lines(a.root(), &b.conf.id, list);
        assert_eq!(lines, None, "{list}");
    }
}

#[test]
fn a_list_left_out_is_forgotten_here_even_if_the_sync_stops() {
    forgotten_here_though_it_stops(&[FAVORITES], "BASE");
}

#[test]
fn both_lists_left_out_are_forgotten_here_before_the_first_is_said() {
    forgotten_here_though_it_stops(&[FAVORITES, FINISHED], "FORGET");
}

/// Only the exact name of a list is forgotten: nothing else goes from what was agreed.
#[test]
fn only_a_list_is_forgotten() {
    let (a, b) = pair();
    write(a.root(), FAVORITES, AGREED);
    write(a.root(), SAVE, b"from A");
    sync(&a, &b, true).unwrap();
    let agreed = files::read_base(b.root(), &a.conf.id);
    assert_eq!(agreed.len(), 2);
    let (to, answered) = waiting(&b);
    let mut hand = Hand::calling(to, &a);
    for not_one in [
        SAVE,
        "Saves/../Config/favorites.txt",
        "../base.txt",
        "Config",
        "config/favorites.txt",
        "Config/FAVORITES.TXT",
        "Config/favorites.txt ",
        "Config/favorites.txt Config/finished.txt",
        "",
    ] {
        hand.say(&format!("FORGET {not_one}"));
        assert_eq!(hand.line(), "NO", "{not_one}");
        let lines = files::base_lines(b.root(), &a.conf.id, FAVORITES);
        assert_eq!(lines.as_deref(), Some(AGREED), "{not_one}");
        assert_eq!(files::read_base(b.root(), &a.conf.id), agreed, "{not_one}");
    }
    hand.say(&format!("FORGET {FAVORITES}"));
    assert_eq!(hand.line(), "OK");
    assert_eq!(files::base_lines(b.root(), &a.conf.id, FAVORITES), None);
    hand.say("BYE");
    answered.join().unwrap().unwrap();
    assert_eq!(read(b.root(), FAVORITES).unwrap(), AGREED.as_bytes());
    assert_eq!(read(b.root(), SAVE).unwrap(), b"from A");
}

#[test]
fn a_list_that_comes_not_utf_8_is_left_out() {
    let asks = [
        "LIST",
        "GET Config/favorites.txt",
        "FORGET Config/favorites.txt",
        "BASE Config/favorites.txt",
    ];
    left_out(
        listed('1', 12, FAVORITES),
        b"DATA 12\ngba/Pok\xe9mon\n",
        &asks,
    );
}

#[test]
fn lists_too_long_once_merged_stay_as_they_are() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        // One line each: together they pass the bound.
        let half = LIST_MAX as usize / 2 + 1;
        let (mine, theirs) = ("a".repeat(half), "b".repeat(half));
        write(a.root(), FAVORITES, &mine);
        write(b.root(), FAVORITES, &theirs);
        write(a.root(), SAVE, b"from A");
        sync(&a, &b, a_calls).unwrap();
        assert!(read(a.root(), FAVORITES).unwrap() == mine.as_bytes());
        assert!(read(b.root(), FAVORITES).unwrap() == theirs.as_bytes());
        assert_eq!(read(b.root(), SAVE).unwrap(), b"from A");
    }
}

/// Only a list may be said there and not read: a save said so ends the sync, and what is here is
/// not noted as agreed.
#[test]
fn a_save_is_never_left_out() {
    let (a, b) = pair();
    write(a.root(), SAVE, b"mine");
    let (out, asked) = call_a_hand(&a, &b, listed('0', 0, SAVE), b"\n".to_vec());
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");
    assert_eq!(asked, ["LIST"]);
    assert_eq!(read(a.root(), SAVE).unwrap(), b"mine");
    assert!(files::read_base(a.root(), &b.conf.id).is_empty());
}
