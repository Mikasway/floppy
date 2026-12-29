//! What another console of the group says of itself and of its card is checked before it is used.

use slot::sync::conf::{SyncConf, BASES};
use slot::sync::files;
use slot::sync::proto;
use slot::sync::session::{self, Failure, Outcome, LISTED_MAX};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

const PEER: &str = "bbbb0002";
const SAVE: &str = "Saves/GB/Tetris.sav";

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
}

/// Every file and folder under `dir`.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        out.insert(e.path(), std::fs::read(e.path()).ok());
        if e.path().is_dir() {
            out.extend(tree(&e.path()));
        }
    }
    out
}

/// `root` calls [`PEER`]; what answers calls itself `id` and lists `listed`.
fn call(root: &Path, id: &str, listed: String) -> Result<Outcome, Failure> {
    let group = proto::random::<32>();
    let conf = SyncConf {
        id: "aaaa0001".to_string(),
        group: Some(group),
        peers: Vec::new(),
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let id = id.to_string();
    let answered = std::thread::spawn(move || {
        let mut w = listener.accept().unwrap().0;
        let mut r = BufReader::new(w.try_clone().unwrap());
        let mut line = || {
            let mut l = String::new();
            let _ = r.read_line(&mut l);
            l.trim_end().to_string()
        };
        let hello = line();
        let nonce = proto::unhex(hello.split(' ').nth(3).unwrap()).unwrap();
        let mine = proto::random::<16>();
        let proof = proto::proof(&group, "s", &nonce.try_into().unwrap(), &mine);
        let (mine, proof) = (proto::hex(&mine), proto::hex(&proof));
        let _ = writeln!(w, "OK {id} {mine} {proof}");
        if line().is_empty() {
            return;
        }
        let _ = writeln!(w, "GO");
        loop {
            let _ = match line().split(' ').next().unwrap() {
                "LIST" => w.write_all(format!("{listed}END\n").as_bytes()),
                "BASE" => w.write_all(b"OK\n"),
                "CHOICES" => w.write_all(b"NO\n"),
                _ => return,
            };
        }
    });
    let out = session::call(to, root, &conf, PEER);
    answered.join().unwrap();
    out
}

/// The name a console gives is a folder here: only the one that was called may answer.
#[test]
fn only_the_console_called_may_answer() {
    let d = tempfile::tempdir().unwrap();
    for id in [PEER, "cccc0003"] {
        write(d.path(), &format!("{BASES}/{id}/base.txt"), b"agreed\n");
        write(d.path(), &format!("{BASES}/{id}/files/kept"), b"agreed\n");
    }
    let before = tree(d.path());
    let long = "b".repeat(33);
    for id in ["../x", "", "bbb", &long, "BBBB0002", "cccc0003"] {
        let out = call(d.path(), id, String::new());
        assert!(matches!(out, Err(Failure::Stranger)), "{id:?}: {out:?}");
        assert!(tree(d.path()) == before, "{id:?}: the card changed");
    }
    assert_eq!(call(d.path(), PEER, String::new()).unwrap().peer, PEER);
}

/// The same line, over and over: a list has an end.
#[test]
fn a_list_that_does_not_end_is_given_up() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), SAVE, b"mine");
    let line = format!("{} 1 4 {SAVE}\n", files::sha(b"mine"));
    call(d.path(), PEER, line.repeat(LISTED_MAX)).unwrap();
    let out = call(d.path(), PEER, line.repeat(LISTED_MAX + 1));
    assert!(matches!(out, Err(Failure::Garbled)), "{out:?}");
}

/// The achievement images of a whole library are listed with the saves.
#[test]
fn a_card_full_of_achievement_images_is_listed_whole() {
    let d = tempfile::tempdir().unwrap();
    write(d.path(), SAVE, b"mine");
    let line = format!("{} 1 4 {SAVE}\n", files::sha(b"mine"));
    call(d.path(), PEER, line.repeat(1_200 * 50)).unwrap();
}

#[test]
fn a_date_past_the_end_of_time_is_left_out() {
    let d = tempfile::tempdir().unwrap();
    files::put(d.path(), SAVE, b"theirs", u64::MAX).unwrap();
    assert_eq!(std::fs::read(d.path().join(SAVE)).unwrap(), b"theirs");
}
