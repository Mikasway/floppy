//! A save of several files in one zip: told from another as the server does, and refused whole
//! when any of it could not be a save.

use std::io::{Cursor, Read, Write};
use std::net::TcpListener;

use slot::romm::save_api::{http_save_api, Version};
use slot::romm::save_pack::{md5, pack, print_of, says_something, unpack, Part, MOST_FILES};
use slot::romm::{ApiError, Protocol, RommConf};
use slot::sync::files::MAX_FILE;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn part(name: &str, bytes: &[u8]) -> Part {
    Part {
        name: name.into(),
        bytes: bytes.to_vec(),
    }
}

/// A zip with these files, whatever they are called.
fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Made by Python's `zipfile`: `save.srm` then `save.nv`.
const OF_PYTHON: &str = "504b03041400000008000000215caef42ed0090000000700000008000000736176652e73726d4b4a2c29492daa0400504b03041400000008000000215cd58b810e070000000500000007000000736176652e6e764bcecfcc2b0600504b010214001400000008000000215caef42ed00900000007000000080000000000000000000000800100000000736176652e73726d504b010214001400000008000000215cd58b810e070000000500000007000000000000000000000080012f000000736176652e6e76504b050600000000020002006b0000005b0000000000";

/// What `hash_zip_contents` of RomM 5.5.2 says of the same files.
#[test]
fn the_hash_is_the_one_of_the_server() {
    for (parts, said) in [
        (
            vec![part("save.nv", b"coins")],
            "58d2752d753aa3b53090fd93b53c90cd",
        ),
        (
            vec![
                part("save.srm", b"battery"),
                part("save.nv", b"coins"),
                part("save.mcr", b"card"),
            ],
            "54e6bb87e7875b3d27e723407034f83e",
        ),
        (
            vec![
                part("ULES00001DATA/B.BIN", b"b"),
                part("ULES00001DATA/A.BIN", b"a"),
                part("ULES00001SLOT2/\u{e9}.BIN", b""),
                part("ULES00001data/A.BIN", b"low"),
            ],
            "ffacb59d21970796251a271f0efff6de",
        ),
    ] {
        assert_eq!(md5(&parts), said);
    }
}

#[test]
fn what_is_packed_comes_out_the_same() {
    let parts = vec![
        part("a/1", b"one"),
        part("a/2", b""),
        part("b/1", &[7; 5000]),
    ];
    let mut mixed = parts.clone();
    mixed.reverse();
    let zip = pack(&mixed).unwrap();
    assert_eq!(unpack(&zip).unwrap(), parts);
    assert_eq!(print_of(&mixed), print_of(&parts));
}

#[test]
fn a_zip_packed_otherwise_is_the_same_save() {
    let zip: Vec<u8> = (0..OF_PYTHON.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&OF_PYTHON[at..at + 2], 16).unwrap())
        .collect();
    let mine = [part("save.nv", b"coins"), part("save.srm", b"battery")];
    let theirs = unpack(&zip).unwrap();
    assert_eq!(theirs, mine);
    assert_ne!(pack(&mine).unwrap(), zip);
    assert_eq!(print_of(&theirs), print_of(&mine));
    // One byte, one name or one file apart, it is another.
    for other in [
        vec![part("save.nv", b"coinz"), part("save.srm", b"battery")],
        vec![part("save.nv", b"coins"), part("save.mcr", b"battery")],
        vec![part("save.nv", b"coins")],
    ] {
        assert_ne!(print_of(&other), print_of(&mine));
        assert_ne!(md5(&other), md5(&mine));
    }
}

#[test]
fn one_wrong_name_and_none_of_it_is_good() {
    let good: (&str, &[u8]) = ("a/good", b"good");
    assert!(unpack(&zip_of(&[good])).is_some());
    let long = "n".repeat(401);
    for wrong in [
        "../a", "a/../b", "a/..", "/a", "a//b", "a\\b", "a:b", "a?", "a*", "a|b", "a\"b", "a<b",
        "a\u{1}", "a.", "a /b", ".a", "a/.b", "A/GOOD", "", &long,
    ] {
        assert_eq!(unpack(&zip_of(&[good, (wrong, b"x")])), None, "{wrong:?}");
    }
}

#[test]
fn a_folder_or_a_link_is_no_file_of_a_save() {
    let how = SimpleFileOptions::default();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_directory("a", how).unwrap();
    assert_eq!(unpack(&zip.finish().unwrap().into_inner()), None);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_symlink("a", "b", how).unwrap();
    assert_eq!(unpack(&zip.finish().unwrap().into_inner()), None);
}

#[test]
fn a_save_has_no_more_files_than_that() {
    let names: Vec<String> = (0..=MOST_FILES).map(|n| format!("f{n}")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    assert_eq!(unpack(&zip_of(&files)), None);
    assert_eq!(unpack(&zip_of(&files[1..])).unwrap().len(), MOST_FILES);
}

/// Two halves of the most, then one byte: counted over all the files, as they come out.
#[test]
fn no_more_comes_out_than_a_save_weighs() {
    let half = vec![0; MAX_FILE as usize / 2];
    let most = zip_of(&[("a", &half), ("b", &half)]);
    assert!(unpack(&most).is_some());
    let mut over = zip_of(&[("a", &half), ("b", &half), ("c", b"1")]);
    assert_eq!(unpack(&over), None);
    // The same with every size told to be none.
    for (mark, at) in [(&b"PK\x03\x04"[..], 22), (b"PK\x01\x02", 24)] {
        for found in 0..over.len() - 30 {
            if over[found..].starts_with(mark) {
                over[found + at..found + at + 4].fill(0);
            }
        }
    }
    assert_eq!(unpack(&over), None);
}

#[test]
fn a_damaged_zip_gives_nothing() {
    let zip = pack(&[part("a", b"some words of it"), part("b", b"more")]).unwrap();
    for cut in 0..zip.len() {
        assert_eq!(unpack(&zip[..cut]), None, "{cut}");
    }
    let at = zip.windows(1).position(|w| w == b"a").unwrap() + 3;
    let mut wrong = zip.clone();
    wrong[at] ^= 0xff;
    assert_eq!(unpack(&wrong), None);
    assert_eq!(unpack(b"not a zip"), None);
}

#[test]
fn files_that_hold_nothing_say_nothing() {
    let nothing = [part("a", b""), part("b", &[0; 512]), part("c", &[0xff; 9])];
    assert!(!says_something(&nothing));
    assert!(says_something(
        &[nothing.to_vec(), vec![part("d", b"x")]].concat()
    ));
}

/// Answers once with `body`.
fn answering(body: Vec<u8>) -> RommConf {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let _ = sock.read(&mut [0; 4096]);
        let len = body.len();
        let head = format!("HTTP/1.1 200 X\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
        sock.write_all(&[head.as_bytes(), &body].concat()).unwrap();
    });
    RommConf {
        protocol: Protocol::Http,
        server: "127.0.0.1".into(),
        port: Some(port),
        device_id: Some("d".into()),
        token: Some("t".into()),
        ..RommConf::default()
    }
}

/// The server hashes what is in it: that of the zip itself is never told.
#[test]
fn a_zip_that_comes_is_checked_by_what_it_holds() {
    let parts = [part("save.nv", b"coins")];
    let zip = pack(&parts).unwrap();
    let version = |md5: String| Version {
        id: 1,
        size: zip.len() as u64,
        md5,
        at: 0,
    };
    let get = |version: &Version| http_save_api(&answering(zip.clone())).content(version);
    assert_eq!(get(&version(md5(&parts))), Ok(zip.clone()));
    let other = md5(&[part("save.nv", b"coinz")]);
    assert_eq!(get(&version(other)), Err(ApiError::Truncated));
}
