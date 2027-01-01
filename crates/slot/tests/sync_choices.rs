//! The notes, the statuses, what is hidden and what was played in a sync: nothing written is lost, an older console
//! goes on syncing the rest, and what another console names or sends is checked first.

use slot::sync::conf::{SyncConf, BASES};
use slot::sync::proto;
use slot::sync::session::{self, Failure, Outcome};
use slot_store::{write_slot_state, KidMode, PlayLog, Platform, Recent, SlotState, Turn, LIST_MAX, NOTES_MAX};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, SystemTime};

const NOTE: &str = "Notes/GBA/Pokemon Emerald.txt";
const STATUS: &str = "Config/status.txt";
const HIDDEN: &str = "Config/visibility.txt";
const PLAYED: &str = "Config/played.txt";
/// A date a set clock gives.
const DAY: u64 = 1_790_000_000;
const FAVORITES: &str = "Config/favorites.txt";
const SAVE: &str = "Saves/GB/Tetris.sav";

struct Console {
    card: tempfile::TempDir,
    conf: SyncConf,
}

impl Console {
    fn root(&self) -> &Path {
        self.card.path()
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let to = self.root().join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
    }

    /// Written `ago` seconds ago.
    fn write_ago(&self, path: &str, text: &str, ago: u64) {
        self.write(path, text);
        let file = std::fs::File::options().write(true).open(self.root().join(path)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(ago)).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        let bytes = std::fs::read(self.root().join(path)).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Every copy the syncs kept of `path`.
    fn copies(&self, path: &str) -> Vec<String> {
        let days = std::fs::read_dir(self.root().join("Backups/sync")).into_iter().flatten();
        let dir = Path::new(path).parent().unwrap();
        days.flatten()
            .filter_map(|day| std::fs::read_dir(day.path().join(dir)).ok())
            .flatten()
            .map(|copy| std::fs::read_to_string(copy.unwrap().path()).unwrap())
            .collect()
    }
}

fn pair() -> (Console, Console) {
    let group = Some(proto::random::<32>());
    let console = |id: &str| Console {
        card: tempfile::tempdir().unwrap(),
        conf: SyncConf { id: id.to_string(), group, peers: Vec::new() },
    };
    (console("aaaa0001"), console("bbbb0002"))
}

fn connected() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (to, listener.accept().unwrap().0)
}

fn sync(caller: &Console, called: &Console) -> Outcome {
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, called.root(), &called.conf, false));
        let out = session::call(to, caller.root(), &caller.conf, &called.conf.id);
        answered.join().unwrap().unwrap();
        out.unwrap()
    })
}

// -------------------------------------------------------------------------- what is merged

#[test]
fn two_notes_for_a_game_are_on_both_consoles() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        a.write(NOTE, "from A\n");
        b.write(NOTE, "from B\n");
        a.write("Notes/GB/Tetris.txt", "only here\n");
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        let text = a.read(NOTE).unwrap();
        assert_eq!(b.read(NOTE).unwrap(), text);
        assert!(text.contains("from A\n") && text.contains("from B\n"), "{text:?}");
        assert_eq!(b.read("Notes/GB/Tetris.txt").unwrap(), "only here\n");
        // Nothing more to say.
        let out = sync(called, caller);
        assert_eq!((out.pulled, out.pushed), (0, 0));
    }
}

#[test]
fn a_note_changed_or_taken_away_follows_and_leaves_a_copy() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        a.write(NOTE, "one\ntwo\n");
        sync(&a, &b);
        a.write(NOTE, "one, changed\n");
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        for c in [&a, &b] {
            assert_eq!(c.read(NOTE).unwrap(), "one, changed\n");
        }
        assert_eq!(b.copies(NOTE), ["one\ntwo\n"]);
        assert!(a.copies(NOTE).is_empty());
    }
}

/// A folder of notes lost on a computer, or a game deleted: its notes come back, none go.
#[test]
fn a_file_missing_takes_nothing_from_the_other_console() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        a.write(NOTE, "one\n");
        a.write(STATUS, "playing gba/Pokemon Emerald\n");
        sync(&a, &b);
        std::fs::remove_dir_all(a.root().join("Notes")).unwrap();
        std::fs::remove_file(a.root().join(STATUS)).unwrap();
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        for c in [&a, &b] {
            assert_eq!(c.read(NOTE).unwrap(), "one\n");
            assert_eq!(c.read(STATUS).unwrap(), "playing gba/Pokemon Emerald\n");
        }
    }
}

#[test]
fn a_status_follows_and_of_two_the_last_written_stays() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        a.write(STATUS, "try gba/Alpha\ntry gba/Beta\n");
        assert!(sync(&b, &a).lists, "the shelf is not told");
        // Beta is off on B. Alpha is changed on both, on A last.
        a.write_ago(STATUS, "try gba/Beta\nplaying gba/Alpha\n", 10);
        b.write_ago(STATUS, "hold gba/Alpha\n", 500);
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        for c in [&a, &b] {
            assert_eq!(c.read(STATUS).unwrap(), "playing gba/Alpha\n");
        }
        assert_eq!(b.copies(STATUS), ["hold gba/Alpha\n"]);
    }
}

// ------------------------------------------------------------------------ what is left out

/// Not UTF-8, too big, a folder: left as they are on both, and all the rest passes.
#[test]
fn a_note_that_cannot_be_read_is_left_and_stops_nothing() {
    for a_calls in [true, false] {
        let (a, b) = pair();
        a.write("Notes/GBA/Old.txt", b"Pok\xe9mon\n");
        a.write("Notes/GBA/Long.txt", vec![b'x'; NOTES_MAX + 1]);
        std::fs::create_dir_all(a.root().join("Notes/GBA/Dir.txt")).unwrap();
        for name in ["Old", "Long", "Dir"] {
            b.write(&format!("Notes/GBA/{name}.txt"), "theirs\n");
        }
        // Each fits, not both.
        a.write("Notes/GB/Full.txt", vec![b'a'; NOTES_MAX - 10]);
        b.write("Notes/GB/Full.txt", vec![b'b'; NOTES_MAX - 10]);
        a.write(NOTE, "passes\n");
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        assert_eq!(std::fs::read(a.root().join("Notes/GBA/Old.txt")).unwrap(), b"Pok\xe9mon\n");
        assert_eq!(a.read("Notes/GBA/Long.txt").unwrap().len(), NOTES_MAX + 1);
        assert!(a.root().join("Notes/GBA/Dir.txt").is_dir());
        for name in ["Old", "Long", "Dir"] {
            assert_eq!(b.read(&format!("Notes/GBA/{name}.txt")).unwrap(), "theirs\n");
        }
        assert!(a.read("Notes/GB/Full.txt").unwrap().starts_with('a'));
        assert!(b.read("Notes/GB/Full.txt").unwrap().starts_with('b'));
        assert_eq!(b.read(NOTE).unwrap(), "passes\n");
    }
}

/// Mended with a line less: that line was not taken away, the file could not be read.
#[test]
fn a_note_mended_loses_no_line_there() {
    let (a, b) = pair();
    a.write(NOTE, "one\ntwo\n");
    sync(&a, &b);
    a.write(NOTE, b"on\xe9\n");
    sync(&a, &b);
    a.write(NOTE, "one\n");
    sync(&b, &a);
    for c in [&a, &b] {
        let text = c.read(NOTE).unwrap();
        assert!(text.contains("one\n") && text.contains("two\n"), "{text:?}");
    }
}

// ----------------------------------------------------------------------- an older console

struct Hand {
    r: BufReader<TcpStream>,
    w: TcpStream,
}

impl Hand {
    fn new(stream: TcpStream) -> Hand {
        Hand { w: stream.try_clone().unwrap(), r: BufReader::new(stream) }
    }

    fn line(&mut self) -> String {
        let mut l = String::new();
        let _ = self.r.read_line(&mut l);
        l.trim_end().to_string()
    }

    fn say(&mut self, line: &str) {
        let _ = writeln!(self.w, "{line}");
    }

    fn ask(&mut self, line: &str) -> String {
        self.say(line);
        self.line()
    }

    fn put(&mut self, path: &str, body: &str) -> String {
        let _ = write!(self.w, "CHOICE PUT {} 1 {path}\n{body}", body.len());
        self.line()
    }

    /// Calls as `caller`, up to the first request.
    fn calling(stream: TcpStream, caller: &Console) -> Hand {
        let mut hand = Hand::new(stream);
        let mine = proto::random::<16>();
        let id = &caller.conf.id;
        let hello = hand.ask(&format!("{} SYNC {id} {}", proto::MAGIC, proto::hex(&mine)));
        let theirs = proto::unhex(hello.split(' ').nth(2).unwrap()).unwrap();
        let key = caller.conf.group.unwrap();
        let proof = proto::proof(&key, "c", &mine, &theirs.try_into().unwrap());
        assert_eq!(hand.ask(&proto::hex(&proof)), "GO");
        hand
    }

    /// Answers as `called`, up to the first request.
    fn called(stream: TcpStream, called: &Console) -> Hand {
        let mut hand = Hand::new(stream);
        let hello = hand.line();
        let theirs = proto::unhex(hello.split(' ').nth(3).unwrap()).unwrap();
        let mine = proto::random::<16>();
        let key = called.conf.group.unwrap();
        let proof = proto::hex(&proto::proof(&key, "s", &theirs.try_into().unwrap(), &mine));
        hand.ask(&format!("OK {} {} {proof}", called.conf.id, proto::hex(&mine)));
        hand.say("GO");
        hand
    }
}

/// The called side of the console-build before this one, word for word in what it answers: NO to
/// a word or a path it does not know.
#[test]
fn an_older_console_called_still_syncs_and_hears_of_no_note() {
    let (a, b) = pair();
    a.write(NOTE, "mine\n");
    a.write(STATUS, "try gba/Alpha\n");
    a.write(FAVORITES, "gb/Tetris\n");
    a.write(SAVE, "save");
    let (to, from) = connected();
    let heard = std::thread::scope(|s| {
        let older = s.spawn(|| {
            let mut hand = Hand::called(from, &b);
            let mut heard = Vec::new();
            loop {
                let line = hand.line();
                let words: Vec<&str> = line.split(' ').collect();
                match words[0] {
                    "LIST" => hand.say("END"),
                    "PUT" => {
                        let mut body = vec![0; words[2].parse().unwrap()];
                        hand.r.read_exact(&mut body).unwrap();
                        let known = [FAVORITES, SAVE].contains(&words[3]);
                        hand.say(if known { "OK" } else { "NO" });
                    }
                    "BASE" => hand.say("OK"),
                    "BYE" => break,
                    "" => panic!("cut after {heard:?}"),
                    _ => hand.say("NO"),
                }
                heard.push(line);
            }
            heard
        });
        let out = session::call(to, a.root(), &a.conf, &b.conf.id).unwrap();
        assert_eq!((out.pulled, out.pushed), (0, 2));
        older.join().unwrap()
    });
    let words: Vec<&str> = heard.iter().map(|l| l.split(' ').next().unwrap()).collect();
    assert_eq!(words, ["LIST", "PUT", "PUT", "BASE", "CHOICES"]);
    assert!(!heard.iter().any(|l| l.contains("Notes") || l.contains("status")), "{heard:?}");
    assert_eq!(a.read(NOTE).unwrap(), "mine\n");
}

#[test]
fn an_older_console_that_calls_is_told_of_no_note() {
    let (a, b) = pair();
    b.write(NOTE, "theirs\n");
    b.write(STATUS, "try gba/Alpha\n");
    b.write(FAVORITES, "gb/Tetris\n");
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut older = Hand::calling(to, &a);
        assert!(older.ask("LIST").ends_with(FAVORITES));
        assert_eq!(older.line(), "END");
        assert_eq!(older.ask("BASE"), "OK");
        older.say("BYE");
        answered.join().unwrap().unwrap();
    });
}

// --------------------------------------------------------------- what comes from the network

/// Paths out of what is synced here, asked for or sent: nothing is read, written or taken away.
#[test]
fn a_path_that_is_no_note_is_refused() {
    let long = format!("Notes/GBA/{}.txt", "x".repeat(400));
    let paths = [
        "../secret.txt",
        "Notes/../secret.txt",
        "Notes/GBA/../../secret.txt",
        "Notes/../Config/wifi.txt",
        "Notes/GBA/..\\..\\secret.txt",
        "Notes/GBA/.hidden.txt",
        "Notes//x.txt",
        "Notes/GBA/x.gba",
        "Notes/GBA/deep/x.txt",
        "Notes/GBA/a\u{7}.txt",
        "/Notes/GBA/x.txt",
        "Config/wifi.txt",
        "Config/sync.conf",
        SAVE,
        "",
        &long,
    ];
    let (a, b) = pair();
    for path in ["secret.txt", "Config/wifi.txt", "Config/sync.conf", SAVE] {
        b.write(path, "secret");
    }
    let base = format!("{BASES}/{}/base.txt", a.conf.id);
    b.write(&base, "agreed\n");
    let served = |ask: &dyn Fn(&mut Hand)| {
        let (to, from) = connected();
        std::thread::scope(|s| {
            let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
            ask(&mut Hand::calling(to, &a));
            let _ = answered.join().unwrap();
        });
    };
    served(&|hand| {
        for path in paths.iter().chain(&["../../base.txt", "../base.txt"]) {
            assert_eq!(hand.ask(&format!("CHOICE GET {path}")), "NONE", "{path:?}");
            assert_eq!(hand.ask(&format!("CHOICE DROP {path}")), "NO", "{path:?}");
        }
    });
    for path in paths {
        // It closes on what it did not read: the NO may not arrive.
        served(&|hand| assert!(["NO", ""].contains(&&*hand.put(path, "bad")), "{path:?}"));
    }
    // Too big, said before it is sent; no text.
    let huge = format!("CHOICE PUT {} 1 {NOTE}", NOTES_MAX + 1);
    served(&|hand| assert_eq!(hand.ask(&huge), "NO"));
    served(&|hand| {
        assert_eq!(hand.put(NOTE, "\u{ff}"), "OK", "two bytes of UTF-8");
        hand.w.write_all(format!("CHOICE PUT 2 1 {NOTE}\n").as_bytes()).unwrap();
        hand.w.write_all(b"\xe9\n").unwrap();
        assert_eq!(hand.line(), "NO");
    });
    assert_eq!(b.read(NOTE).unwrap(), "\u{ff}");
    for path in ["secret.txt", "Config/wifi.txt", "Config/sync.conf", SAVE] {
        assert_eq!(b.read(path).unwrap(), "secret");
    }
    assert_eq!(b.read(&base).unwrap(), "agreed\n");
    assert_eq!(std::fs::read_dir(b.root().join("Notes")).unwrap().count(), 1);
}

/// What the console called lists and sends is checked the same.
#[test]
fn a_caller_takes_nothing_but_notes() {
    let sha = "1".repeat(64);
    let answers = |lines: String, data: &'static str| {
        let (a, b) = pair();
        let (to, from) = connected();
        let out = std::thread::scope(|s| {
            s.spawn(|| {
                let mut hand = Hand::called(from, &b);
                loop {
                    let line = hand.line();
                    match line.split(' ').next().unwrap() {
                        "LIST" => hand.say("END"),
                        "BASE" => hand.say("OK"),
                        "CHOICES" => hand.say(&format!("{lines}END")),
                        "CHOICE" if line.starts_with("CHOICE GET") => hand.say(data),
                        "CHOICE" if line == "CHOICE MORE" => hand.say("NO"),
                        "CHOICE" => hand.say("OK"),
                        _ => return,
                    }
                }
            });
            session::call(to, a.root(), &a.conf, &b.conf.id)
        });
        (a, out)
    };
    let listed = |path: &str| format!("{sha} 1 3 {path}\n");
    let bad: String = ["../x.txt", "Notes/../x.txt", "Config/wifi.txt", SAVE].map(listed).concat();
    let (a, out) = answers(bad, "DATA 3\nbad");
    assert_eq!(out.unwrap().pulled, 0);
    assert!(!a.root().join("Notes").exists() && !a.root().join("Saves").exists());
    assert!(!a.root().join("Config/wifi.txt").exists());

    // More than it may hold, whatever the list said.
    let (a, out) = answers(listed(NOTE), "DATA 60000000");
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");
    assert_eq!(a.read(NOTE), None);
    let (_, out) = answers("no list\n".into(), "");
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");
}

/// The player writes between what the caller was given and what it sends back.
#[test]
fn a_note_written_meanwhile_is_kept() {
    let (a, b) = pair();
    b.write(NOTE, "old\n");
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut hand = Hand::calling(to, &a);
        assert!(hand.ask("CHOICES").ends_with(NOTE));
        assert_eq!(hand.line(), "END");
        slot_store::add_note(&b.root().join(NOTE), "meanwhile").unwrap();
        assert_eq!(hand.put(NOTE, "new\n"), "OK");
        assert_eq!(hand.ask("CHOICE BASE"), "OK");
        hand.say("BYE");
        answered.join().unwrap().unwrap();
    });
    let text = b.read(NOTE).unwrap();
    for line in ["old\n", "meanwhile\n", "new\n"] {
        assert!(text.contains(line), "{text:?}");
    }
    // Not what both have: not noted as agreed.
    assert!(!b.root().join(format!("{BASES}/{}/choices/{NOTE}", a.conf.id)).exists());
}

/// Filled then emptied, over and over: the copies kept have a bound.
#[test]
fn emptied_over_and_over_does_not_fill_the_card() {
    let (a, b) = pair();
    b.write(NOTE, "0\n");
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut hand = Hand::calling(to, &a);
        assert!(hand.ask("CHOICES").ends_with(NOTE));
        assert_eq!(hand.line(), "END");
        for n in 10..40 {
            assert_eq!(hand.put(NOTE, ""), "OK");
            assert_eq!(hand.put(NOTE, &format!("{n}\n")), "OK");
        }
        hand.say("BYE");
        answered.join().unwrap().unwrap();
    });
    let kept = b.copies(NOTE).len();
    assert!((1..=11).contains(&kept), "{kept} copies");
}

#[test]
fn another_console_does_not_fill_the_card_with_files() {
    let (a, b) = pair();
    let dir = b.root().join("Notes/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..9_999 {
        std::fs::write(dir.join(format!("{n}.txt")), "").unwrap();
    }
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut hand = Hand::calling(to, &a);
        hand.r.get_ref().set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        assert_eq!(hand.put("Notes/GB/last.txt", "a\n"), "OK");
        assert_eq!(hand.put("Notes/GB/more.txt", "a\n"), "NO");
        // One already there still passes.
        assert_eq!(hand.put("Notes/GBA/1.txt", "a\n"), "OK");
        hand.say("BYE");
        answered.join().unwrap().unwrap();
    });
    assert!(!b.root().join("Notes/GB/more.txt").exists());
}

// ------------------------------------------------------------------ cut, repeated, by three

/// The link drops once the other console has taken it. The player then goes back to what was
/// there before: that is the last word, not what was agreed long ago.
#[test]
fn a_sync_cut_after_a_put_does_not_undo_what_the_player_does_next() {
    let (a, b) = pair();
    let (before, after) = ("try gba/Alpha\n", "playing gba/Alpha\n");
    a.write_ago(STATUS, before, 900);
    a.write(NOTE, "one\ntwo\n");
    sync(&a, &b);
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut hand = Hand::calling(to, &a);
        assert!(hand.ask("CHOICES").ends_with(STATUS));
        while hand.line() != "END" {}
        assert_eq!(hand.put(STATUS, after), "OK");
        assert_eq!(hand.put(NOTE, "one\n"), "OK");
        drop(hand);
        assert!(answered.join().unwrap().is_err());
    });
    // A wrote its own before it sent them.
    a.write_ago(STATUS, after, 600);
    a.write(NOTE, "one\n");
    b.write(STATUS, before);
    b.write(NOTE, "one\ntwo\n");
    sync(&b, &a);
    for c in [&a, &b] {
        assert_eq!(c.read(STATUS).unwrap(), before);
        assert_eq!(c.read(NOTE).unwrap(), "one\ntwo\n");
    }
}

/// The same, the caller being the one that was cut: the other goes away at the first PUT.
#[test]
fn a_caller_cut_keeps_no_old_word_on_what_was_agreed() {
    let (a, b) = pair();
    a.write(NOTE, "one\ntwo\n");
    sync(&a, &b);
    a.write(NOTE, "one\n");
    let sha = slot::sync::files::sha(b"one\ntwo\n");
    let (to, from) = connected();
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut hand = Hand::called(from, &b);
            loop {
                let line = hand.line();
                match line.split(' ').next().unwrap() {
                    "LIST" => hand.say("END"),
                    "BASE" => hand.say("OK"),
                    "CHOICES" => hand.say(&format!("{sha} 1 8 {NOTE}\nEND")),
                    _ if line.starts_with("CHOICE GET") => hand.say("DATA 8\none\ntwo"),
                    _ => return,
                }
            }
        });
        assert!(session::call(to, a.root(), &a.conf, &b.conf.id).is_err());
    });
    assert!(!a.root().join(format!("{BASES}/{}/choices/{NOTE}", b.conf.id)).exists());
}

/// A guide written on a computer, with lines that come back and empty ones.
#[test]
fn lines_that_come_back_are_kept_or_copied() {
    let guide = "Level 1\nkey\n\nLevel 2\nkey\n";
    for a_calls in [true, false] {
        // All of A's is in it already.
        let (a, b) = pair();
        a.write(NOTE, "key\n");
        b.write(NOTE, guide);
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        assert_eq!((a.read(NOTE).unwrap(), b.read(NOTE).unwrap()), (guide.into(), guide.into()));

        let (a, b) = pair();
        a.write(NOTE, "key\nmine\n");
        b.write(NOTE, guide);
        let (caller, called) = if a_calls { (&a, &b) } else { (&b, &a) };
        sync(caller, called);
        let there = b.read(NOTE).unwrap();
        assert!(there.contains("mine\n") && there.contains("Level 2\n"), "{there:?}");
        assert!(there.contains(guide) || b.copies(NOTE) == [guide], "{there:?}");
    }
}

/// What came from a third console is not what the player did here last.
#[test]
fn a_status_brought_by_another_console_does_not_make_the_file_newer() {
    let (a, b) = pair();
    let mut c = pair().0;
    c.conf = SyncConf { id: "cccc0003".into(), ..a.conf.clone() };
    b.write_ago(STATUS, "try gba/Alpha\n", 7000);
    c.write_ago(STATUS, "hold gb/Tetris\n", 5000);
    a.write_ago(STATUS, "playing gba/Alpha\n", 1000);
    sync(&b, &c);
    sync(&c, &b);
    sync(&a, &b);
    for card in [&a, &b] {
        let text = card.read(STATUS).unwrap();
        assert!(text.contains("playing gba/Alpha\n") && !text.contains("try"), "{text:?}");
        assert!(text.contains("hold gb/Tetris\n"), "{text:?}");
    }
}

/// The same game, its file spelled two ways, on a card that does not tell them apart.
#[cfg(windows)]
#[test]
fn a_name_spelled_two_ways_loses_no_note() {
    let (a, b) = pair();
    a.write("Notes/GBA/Alpha.txt", "from A\n");
    b.write("Notes/GBA/alpha.txt", "from B\n");
    for (caller, called) in [(&a, &b), (&b, &a), (&a, &b)] {
        sync(caller, called);
        for c in [&a, &b] {
            let text = c.read("Notes/GBA/Alpha.txt").unwrap();
            assert!(text.contains("from A\n") && text.contains("from B\n"), "{text:?}");
        }
    }
}

/// A status given while a sync runs is of now: the date of the lists read before is not its own.
#[test]
fn a_status_given_meanwhile_keeps_its_date() {
    let (a, b) = pair();
    b.write_ago(STATUS, "try gba/Alpha\n", 9000);
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        let mut hand = Hand::calling(to, &a);
        assert!(hand.ask("CHOICES").ends_with(STATUS));
        assert_eq!(hand.line(), "END");
        b.write(STATUS, "hold gba/Alpha\n");
        assert_eq!(hand.put(STATUS, "try gba/Alpha\ntry gb/Tetris\n"), "OK");
        hand.say("BYE");
        answered.join().unwrap().unwrap();
    });
    assert!(b.read(STATUS).unwrap().contains("hold gba/Alpha\n"));
    let date = std::fs::metadata(b.root().join(STATUS)).unwrap().modified().unwrap();
    assert!(date.elapsed().unwrap_or_default() < Duration::from_secs(600), "the date went back");
}

/// Past the bound of files, one that is not taken is not agreed either.
#[test]
fn a_file_past_the_bound_is_not_agreed() {
    let (a, b) = pair();
    let dir = a.root().join("Notes/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..10_000 {
        std::fs::write(dir.join(format!("{n}.txt")), "").unwrap();
    }
    b.write("Notes/GB/Zeta.txt", "b\n");
    let (to, from) = connected();
    let heard = std::thread::scope(|s| {
        let other = s.spawn(|| {
            let mut hand = Hand::called(from, &b);
            let sha = slot::sync::files::sha(b"b\n");
            loop {
                let line = hand.line();
                match line.split(' ').next().unwrap() {
                    "LIST" => hand.say("END"),
                    "BASE" => hand.say("OK"),
                    "CHOICES" => hand.say(&format!("{sha} 1 2 Notes/GB/Zeta.txt\nEND")),
                    _ => return line,
                }
            }
        });
        let _ = session::call(to, a.root(), &a.conf, &b.conf.id);
        other.join().unwrap()
    });
    assert_eq!(heard, "CHOICE DROP Notes/GB/Zeta.txt");
}

// ------------------------------------------------------------- what is hidden, what was played

/// `f` for each of the two that may call.
fn whoever_calls(f: impl Fn(&Console, &Console, &dyn Fn() -> Outcome)) {
    for a_calls in [true, false] {
        let (a, b) = pair();
        f(&a, &b, &|| if a_calls { sync(&a, &b) } else { sync(&b, &a) });
    }
}

fn third(a: &Console) -> Console {
    let mut c = pair().0;
    c.conf = SyncConf { id: "cccc0003".into(), ..a.conf.clone() };
    c
}

fn play(c: &Console, stem: &str, secs: u64, at: u64) {
    std::fs::create_dir_all(c.root().join("Config")).unwrap();
    let game = Recent { platform: Platform::Gba, stem: stem.into() };
    PlayLog::write(c.root(), &[], &[Turn { game, secs, at: Some(at) }]).unwrap();
}

/// `serve` asks what it likes of `b`, called by `a`.
fn asked(a: &Console, b: &Console, ask: impl FnOnce(&mut Hand)) -> Result<Outcome, Failure> {
    let (to, from) = connected();
    std::thread::scope(|s| {
        let answered = s.spawn(|| session::answer(from, b.root(), &b.conf, false));
        ask(&mut Hand::calling(to, a));
        answered.join().unwrap()
    })
}

#[test]
fn what_is_hidden_or_shown_again_follows() {
    whoever_calls(|a, b, sync| {
        a.write(HIDDEN, "game=gba/Alpha\nshelf=gb\n");
        b.write(HIDDEN, "game=gba/Beta\n");
        assert!(sync().lists);
        // Never synced: all of both.
        for c in [a, b] {
            assert_eq!(c.read(HIDDEN).unwrap(), "game=gba/Alpha\ngame=gba/Beta\nshelf=gb\n");
        }
        assert_eq!((sync().pulled, sync().pushed), (0, 0));
        // Alpha shown again on A, Gamma hidden on B.
        a.write(HIDDEN, "game=gba/Beta\nshelf=gb\n");
        b.write(HIDDEN, "game=gba/Alpha\ngame=gba/Beta\ngame=gba/Gamma\nshelf=gb\n");
        sync();
        for c in [a, b] {
            assert_eq!(c.read(HIDDEN).unwrap(), "game=gba/Beta\ngame=gba/Gamma\nshelf=gb\n");
        }
        assert!(b.copies(HIDDEN).iter().any(|t| t.contains("gba/Alpha")));
        // All shown again on B; the file lost on A shows nothing again.
        b.write(HIDDEN, "");
        sync();
        assert_eq!((a.read(HIDDEN).unwrap(), b.read(HIDDEN).unwrap()), (String::new(), String::new()));
        a.write(HIDDEN, "shelf=gb\n");
        sync();
        std::fs::remove_file(a.root().join(HIDDEN)).unwrap();
        sync();
        assert_eq!((a.read(HIDDEN).unwrap(), b.read(HIDDEN).unwrap()), ("shelf=gb\n".into(), "shelf=gb\n".into()));
    });
}

/// The game is gone from A, or read no more there: nobody showed it again on B.
#[test]
fn a_hidden_game_that_goes_from_one_console_stays_hidden_on_the_other() {
    whoever_calls(|a, b, sync| {
        a.write(HIDDEN, "game=gba/Alpha\ngame=gba/Beta\n");
        sync();
        slot::sync::forget_hidden(a.root());
        a.write(HIDDEN, "game=gba/Beta\n");
        sync();
        assert_eq!(b.read(HIDDEN).unwrap(), "game=gba/Alpha\ngame=gba/Beta\n");
        // Agreed again: shown again on A, it is on B.
        a.write(HIDDEN, "game=gba/Beta\n");
        sync();
        assert_eq!(b.read(HIDDEN).unwrap(), "game=gba/Beta\n");
    });
}

#[test]
fn of_a_game_played_on_both_the_longest_time_and_the_last_date_stay() {
    whoever_calls(|a, b, sync| {
        a.write(PLAYED, format!("600 {DAY} gba/Alpha\n30 0 gba/Mine\n"));
        b.write(PLAYED, format!("60 {} gba/Alpha\n90 {} gb/Theirs\n", DAY + 900, DAY + 500));
        assert!(sync().lists);
        let want = format!("600 {} gba/Alpha\n90 {} gb/Theirs\n30 0 gba/Mine\n", DAY + 900, DAY + 500);
        for c in [a, b] {
            assert_eq!(c.read(PLAYED).unwrap(), want);
        }
        assert_eq!(a.copies(PLAYED).len(), 1);
        // Again, and not played since: not a byte, nor a date of the file.
        let date = |c: &Console| std::fs::metadata(c.root().join(PLAYED)).unwrap().modified().unwrap();
        let before = (date(a), date(b));
        for _ in 0..3 {
            let out = sync();
            assert_eq!((out.pulled, out.pushed, out.lists), (0, 0, false));
        }
        assert_eq!((a.read(PLAYED).unwrap(), b.read(PLAYED).unwrap(), (date(a), date(b))), (want.clone(), want, before));
    });
}

/// 10 minutes on A reach C by B, C plays 5 more, and meets A: 115 minutes, never 125.
#[test]
fn three_consoles_never_count_a_time_twice() {
    let (a, b) = pair();
    let c = third(&a);
    for console in [&a, &b, &c] {
        play(console, "Alpha", 6000, DAY);
    }
    let round = || [(&a, &b), (&b, &c), (&c, &a)].map(|(x, y)| sync(x, y));
    round();
    play(&a, "Alpha", 600, DAY + 1000);
    sync(&a, &b);
    sync(&b, &c);
    play(&c, "Alpha", 300, DAY + 2000);
    round();
    round();
    let want = format!("6900 {} gba/Alpha\n", DAY + 2000);
    for console in [&a, &b, &c] {
        assert_eq!(console.read(PLAYED).unwrap(), want);
    }
    assert!(round().iter().all(|out| (out.pulled, out.pushed) == (0, 0)));

    // Played on two of them between two syncs: less than the real time at worst, never more.
    play(&a, "Alpha", 600, DAY + 3000);
    play(&b, "Alpha", 300, DAY + 4000);
    round();
    round();
    for console in [&a, &b, &c] {
        assert_eq!(console.read(PLAYED).unwrap(), format!("7500 {} gba/Alpha\n", DAY + 4000));
    }
}

/// The caller has written its own, and the link drops before the other console has it.
#[test]
fn a_sync_cut_between_the_two_writes_counts_nothing_twice() {
    let (a, b) = pair();
    play(&a, "Alpha", 100, DAY);
    play(&b, "Alpha", 300, DAY + 10);
    a.write(HIDDEN, "shelf=gb\n");
    b.write(HIDDEN, "shelf=nes\n");
    let theirs = b.read(PLAYED).unwrap();
    let sha = slot::sync::files::sha(theirs.as_bytes());
    let (to, from) = connected();
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut hand = Hand::called(from, &b);
            loop {
                let line = hand.line();
                match line.split(' ').next().unwrap() {
                    "LIST" | "CHOICES" => hand.say("END"),
                    "BASE" => hand.say("OK"),
                    _ if line == "CHOICE MORE" => hand.say(&format!("{sha} 1 {} {PLAYED}\nEND", theirs.len())),
                    _ if line.starts_with("CHOICE GET") => hand.say(&format!("DATA {}\n{}", theirs.len(), theirs.trim_end())),
                    _ => return,
                }
            }
        });
        assert!(session::call(to, a.root(), &a.conf, &b.conf.id).is_err());
    });
    assert_eq!(a.read(PLAYED).unwrap(), theirs);
    for (caller, called) in [(&b, &a), (&a, &b)] {
        sync(caller, called);
        for c in [&a, &b] {
            assert_eq!(c.read(PLAYED).unwrap(), theirs);
            assert_eq!(c.read(HIDDEN).unwrap(), "shelf=gb\nshelf=nes\n");
        }
    }
}

#[test]
fn a_game_that_ends_during_the_sync_is_not_lost() {
    let (a, b) = pair();
    play(&b, "Alpha", 100, DAY);
    asked(&a, &b, |hand| {
        assert!(hand.ask("CHOICE MORE").ends_with(PLAYED));
        assert_eq!(hand.line(), "END");
        play(&b, "Beta", 50, DAY + 20);
        // What the caller made of the file before that; it lowers no time either.
        assert_eq!(hand.put(PLAYED, &format!("9 {} gb/Gamma\n7 {DAY} gba/Alpha\n", DAY + 10)), "OK");
        hand.say("BYE");
    })
    .unwrap();
    let want = format!("50 {} gba/Beta\n9 {} gb/Gamma\n100 {DAY} gba/Alpha\n", DAY + 20, DAY + 10);
    assert_eq!(b.read(PLAYED).unwrap(), want);
}

/// With no file yet, the last games played are what the console knows: they stay.
#[test]
fn the_first_history_that_comes_keeps_the_recents() {
    whoever_calls(|a, b, sync| {
        std::fs::create_dir_all(a.root().join("Config")).unwrap();
        let recents = vec![Recent { platform: Platform::Gba, stem: "Recent".into() }];
        write_slot_state(a.root(), &SlotState { recents, ..SlotState::default() }).unwrap();
        play(b, "Alpha", 100, DAY);
        sync();
        let want = format!("100 {DAY} gba/Alpha\n0 0 gba/Recent\n");
        assert_eq!(a.read(PLAYED).unwrap(), want);
        // Called, A had no file to list: B hears of its recents at the next one.
        sync();
        for c in [a, b] {
            assert_eq!(c.read(PLAYED).unwrap(), want);
        }
    });
}

#[test]
fn a_list_that_cannot_be_read_changes_nothing_on_both() {
    whoever_calls(|a, b, sync| {
        for path in [HIDDEN, PLAYED] {
            a.write(path, b"game=gba/Pok\xe9mon\n");
        }
        b.write(HIDDEN, "shelf=gb\n");
        play(b, "Alpha", 100, DAY);
        a.write(NOTE, "passes\n");
        let before = b.read(PLAYED);
        sync();
        for path in [HIDDEN, PLAYED] {
            assert_eq!(std::fs::read(a.root().join(path)).unwrap(), b"game=gba/Pok\xe9mon\n");
        }
        assert_eq!((b.read(HIDDEN).unwrap(), b.read(PLAYED)), ("shelf=gb\n".into(), before));
        assert_eq!(b.read(NOTE).unwrap(), "passes\n");
    });
}

/// What the parent hid from the child is not shown by another console.
#[test]
fn a_console_in_kid_mode_keeps_what_it_hides() {
    whoever_calls(|a, b, sync| {
        a.write(HIDDEN, "game=gba/Alpha\n");
        sync();
        write_slot_state(b.root(), &SlotState { kid_mode: KidMode::Shelves, ..SlotState::default() }).unwrap();
        a.write(HIDDEN, "game=gba/Beta\n");
        play(a, "Alpha", 100, DAY);
        sync();
        assert_eq!(b.read(HIDDEN).unwrap(), "game=gba/Alpha\n");
        assert_eq!(a.read(HIDDEN).unwrap(), "game=gba/Beta\n");
        assert_eq!(b.read(PLAYED), a.read(PLAYED));
    });
}

/// The called side of the version that passes the notes and the statuses alone: it answers NO to a
/// path it does not know, and hangs up.
#[test]
fn a_console_that_only_knows_of_notes_called_still_syncs_them() {
    let (a, b) = pair();
    a.write(NOTE, "mine\n");
    a.write(STATUS, "try gba/Alpha\n");
    a.write(HIDDEN, "shelf=gb\n");
    a.write(SAVE, "save");
    play(&a, "Alpha", 100, DAY);
    let (to, from) = connected();
    let heard = std::thread::scope(|s| {
        let older = s.spawn(|| {
            let mut hand = Hand::called(from, &b);
            let mut heard = Vec::new();
            loop {
                let line = hand.line();
                let words: Vec<&str> = line.split(' ').collect();
                match words[..] {
                    ["LIST"] | ["CHOICES"] => hand.say("END"),
                    ["PUT", _, size, ..] | ["CHOICE", "PUT", size, ..] => {
                        let mut body = vec![0; size.parse().unwrap()];
                        hand.r.read_exact(&mut body).unwrap();
                        assert!([SAVE, STATUS].contains(words.last().unwrap()) || line.ends_with(NOTE), "{line}");
                        hand.say("OK");
                    }
                    ["BASE"] | ["CHOICE", "BASE"] => hand.say("OK"),
                    ["BYE"] => break,
                    [""] => panic!("cut after {heard:?}"),
                    _ => hand.say("NO"),
                }
                heard.push(line);
            }
            heard
        });
        let out = session::call(to, a.root(), &a.conf, &b.conf.id).unwrap();
        assert_eq!((out.pulled, out.pushed), (0, 3));
        older.join().unwrap()
    });
    assert_eq!(heard.last().unwrap(), "CHOICE BASE", "{heard:?}");
    assert_eq!(a.read(HIDDEN).unwrap(), "shelf=gb\n");
}

#[test]
fn a_console_that_only_knows_of_notes_calls_and_hears_of_nothing_else() {
    let (a, b) = pair();
    b.write(STATUS, "try gba/Alpha\n");
    b.write(HIDDEN, "shelf=gb\n");
    play(&b, "Alpha", 100, DAY);
    asked(&a, &b, |older| {
        assert_eq!(older.ask("LIST"), "END");
        assert_eq!(older.ask("BASE"), "OK");
        assert!(older.ask("CHOICES").ends_with(STATUS));
        assert_eq!(older.line(), "END");
        assert_eq!(older.put(NOTE, "theirs\n"), "OK");
        assert_eq!(older.ask("CHOICE BASE"), "OK");
        older.say("BYE");
    })
    .unwrap();
    assert_eq!(b.read(NOTE).unwrap(), "theirs\n");
    // Not agreed with a console that never heard of it.
    let agreed = b.root().join(format!("{BASES}/{}/choices", a.conf.id));
    assert!(agreed.join(STATUS).exists() && !agreed.join(HIDDEN).exists());
}

#[test]
fn what_another_console_says_was_played_is_bounded() {
    let (a, b) = pair();
    play(&b, "Alpha", 100, DAY);
    let before = b.read(PLAYED).unwrap();
    let bad = format!("{} {DAY} gba/Alpha\n-1 -1 gba/Alpha\n1 {} gba/Alpha\n9 9 ../../x\n", u64::MAX, u64::MAX);
    asked(&a, &b, |hand| {
        assert_eq!(hand.put(PLAYED, &bad), "OK");
        for path in [PLAYED, HIDDEN] {
            assert_eq!(hand.put(path, &"1 0 gb/A\n".repeat(100_001)), "NO", "{path}");
        }
        hand.say("BYE");
    })
    .unwrap();
    for path in [PLAYED, HIDDEN] {
        let _ = asked(&a, &b, |hand| {
            assert_eq!(hand.ask(&format!("CHOICE PUT {} 1 {path}", LIST_MAX + 1)), "NO", "{path}");
        });
    }
    assert_eq!(b.read(PLAYED).unwrap(), before);
    assert_eq!(b.read(HIDDEN), None);
}
