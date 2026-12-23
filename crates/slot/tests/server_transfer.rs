use slot::server::{route_with, sweep_uploads, Measure, Server, Space, RESERVE, UPLOADS_DIR};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const AUTH: &str = "c2xvdDoxMjM0";
const GB: u64 = 1 << 30;

fn roomy(_: &Path) -> Space {
    Space {
        total: 32 * GB,
        free: 8 * GB,
        largest: Some(4 * GB - 1),
    }
}

/// Read from the files themselves: a folder listing is late on a file still open on Windows.
fn bytes_received(root: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(root.join(UPLOADS_DIR)) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| std::fs::metadata(e.path()).ok())
        .map(|m| m.len())
        .sum()
}

/// A card with 100 bytes left for uploads, on which the bytes received take their place.
fn tight(root: &Path) -> Space {
    let used = bytes_received(root);
    Space {
        total: 32 * GB,
        free: RESERVE + 100 - used.min(100),
        largest: None,
    }
}

fn unreadable(_: &Path) -> Space {
    Space {
        total: 0,
        free: 0,
        largest: None,
    }
}

fn start_on(root: &Path, measure: Measure) -> Server {
    Server::start_with(
        root.to_path_buf(),
        0,
        "1234".into(),
        Arc::new(move |root, req| route_with(root, req, measure)),
    )
    .unwrap()
}

fn start(measure: Measure) -> (tempfile::TempDir, Server) {
    let d = tempfile::tempdir().unwrap();
    let server = start_on(d.path(), measure);
    (d, server)
}

fn open(port: u16, head: &str, length: usize, body: &[u8]) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        s,
        "{head} HTTP/1.1\r\nAuthorization: Basic {AUTH}\r\nContent-Length: {length}\r\n\r\n"
    )
    .unwrap();
    s.write_all(body).unwrap();
    s
}

fn answer(mut s: TcpStream) -> (u16, serde_json::Value) {
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split(' ').nth(1).and_then(|c| c.parse().ok());
    let body = text.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    (
        status.unwrap_or(0),
        serde_json::from_str(body).unwrap_or_default(),
    )
}

fn status(port: u16, target: &str) -> (u16, serde_json::Value) {
    answer(open(port, &format!("GET {target}"), 0, b""))
}

fn post(port: u16, target: &str, body: &[u8]) -> (u16, serde_json::Value) {
    answer(open(port, &format!("POST {target}"), body.len(), body))
}

/// Sends `body` out of `length` announced bytes, then cuts the link.
fn cut(port: u16, target: &str, length: usize, body: &[u8]) {
    let s = open(port, &format!("POST {target}"), length, body);
    s.shutdown(Shutdown::Write).unwrap();
    // 409 is "ask again" for the page: a cut is never the end of an upload.
    assert_eq!(answer(s).0, 409);
}

fn temps(root: &Path) -> usize {
    std::fs::read_dir(root.join(UPLOADS_DIR)).map_or(0, |d| d.count())
}

fn files_under(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

const ROM: &str = "/api/roms/GBA?upload&name=Emerald.gba&size=10&stamp=7";

#[test]
fn a_file_sent_whole_takes_its_name() {
    let (d, server) = start(roomy);
    let p = server.port();
    let (code, body) = status(p, ROM);
    assert_eq!((code, &body["received"]), (200, &0.into()));
    let (code, body) = post(p, &format!("{ROM}&offset=0"), b"0123456789");
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["files"][0], "Emerald.gba");
    let rom = d.path().join("Games/GBA/Emerald.gba");
    assert_eq!(std::fs::read(rom).unwrap(), b"0123456789");
    assert_eq!(temps(d.path()), 0);
    server.stop();
}

#[test]
fn an_empty_file_is_a_whole_file() {
    let (d, server) = start(roomy);
    let target = "/api/guides/GBA?upload&name=a.txt&size=0&offset=0";
    assert_eq!(post(server.port(), target, b"").0, 200);
    assert!(d.path().join("Guides/GBA/a.txt").is_file());
    server.stop();
}

#[test]
fn a_cut_upload_is_never_a_game_and_goes_on_where_it_stopped() {
    let (d, server) = start(roomy);
    let p = server.port();
    let games = d.path().join("Games/GBA");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("Emerald.gba"), b"old").unwrap();
    cut(p, &format!("{ROM}&offset=0"), 10, b"0123");
    assert_eq!(files_under(&games), ["Emerald.gba"]);
    assert_eq!(std::fs::read(games.join("Emerald.gba")).unwrap(), b"old");

    assert_eq!(status(p, ROM).1["received"], 4);
    let (code, _) = post(p, &format!("{ROM}&offset=2"), b"23456789");
    assert_eq!(code, 409, "only the point reached is accepted");
    assert_eq!(status(p, ROM).1["received"], 4);
    let (code, body) = post(p, &format!("{ROM}&offset=4"), b"456789");
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        std::fs::read(games.join("Emerald.gba")).unwrap(),
        b"0123456789"
    );
    assert_eq!(temps(d.path()), 0);
    server.stop();
}

#[test]
fn another_file_of_the_same_name_does_not_go_on_from_the_first() {
    let (_d, server) = start(roomy);
    let p = server.port();
    cut(p, &format!("{ROM}&offset=0"), 10, b"0123");
    for other in [
        ROM.replace("stamp=7", "stamp=8"),
        ROM.replace("size=10", "size=11"),
        ROM.replace("/GBA", "/GB"),
    ] {
        assert_eq!(status(p, &other).1["received"], 0, "{other}");
    }
    server.stop();
}

#[test]
fn the_size_sent_must_be_the_size_announced() {
    let (d, server) = start(roomy);
    let p = server.port();
    for (offset, body) in [
        ("0", &b"012"[..]),
        ("0", b"0123456789ab"),
        ("5", b"0123456789"),
    ] {
        let (code, _) = post(p, &format!("{ROM}&offset={offset}"), body);
        assert_eq!(code, 400, "{offset}");
    }
    let huge = format!("{ROM}&offset={}", u64::MAX);
    assert_eq!(post(p, &huge, b"0123").0, 400);
    for bad in ["", "&size=-1", "&size=x"] {
        let target = format!("/api/roms/GBA?upload&name=a.gba{bad}");
        assert_eq!(status(p, &target).0, 400, "{bad}");
    }
    assert!(!d.path().join("Games").exists());
    assert_eq!(temps(d.path()), 0);
    server.stop();
}

#[test]
fn a_file_being_received_is_not_written_twice_at_once() {
    let (d, server) = start(roomy);
    let p = server.port();
    let target = format!("{ROM}&offset=0");
    let mut first = open(p, &format!("POST {target}"), 10, b"0123");
    let begun = Instant::now();
    while temps(d.path()) == 0 {
        assert!(begun.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(status(p, ROM).0, 409);
    assert_eq!(post(p, &target, b"0123456789").0, 409);
    first.write_all(b"456789").unwrap();
    assert_eq!(answer(first).0, 200);
    let rom = d.path().join("Games/GBA/Emerald.gba");
    assert_eq!(std::fs::read(rom).unwrap(), b"0123456789");
    server.stop();
}

#[test]
fn a_file_too_big_for_the_card_is_refused_before_it_is_sent() {
    let (d, server) = start(tight);
    let p = server.port();
    let big = "/api/roms/GBA?upload&name=big.gba&size=101";
    let (code, body) = status(p, big);
    assert_eq!(code, 507);
    assert_eq!(body["error"], "not enough space on the card");
    assert_eq!(post(p, &format!("{big}&offset=0"), &[1; 101]).0, 507);
    assert_eq!(status(p, &big.replace("101", "100")).0, 200);
    assert_eq!(temps(d.path()), 0);
    assert_eq!(status(p, "/api/fs").1["volumes"][0]["freeBytes"], 100);
    server.stop();
}

#[test]
fn abandoned_uploads_give_their_room_back() {
    let (d, server) = start(tight);
    let p = server.port();
    let first = "/api/roms/GBA?upload&name=a.gba&size=90";
    cut(p, &format!("{first}&offset=0"), 90, &[1; 60]);
    assert_eq!(status(p, "/api/fs").1["volumes"][0]["freeBytes"], 100);
    assert_eq!(status(p, first).1["received"], 60, "its own part is kept");
    let (code, _) = status(p, "/api/roms/GBA?upload&name=b.gba&size=80");
    assert_eq!(code, 200);
    assert_eq!(temps(d.path()), 0);
    server.stop();
}

#[test]
fn an_unreadable_card_size_refuses_nothing() {
    let (_d, server) = start(unreadable);
    assert_eq!(status(server.port(), ROM).0, 200);
    server.stop();
}

#[test]
fn leftovers_go_when_the_server_starts_and_stops() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join(UPLOADS_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(d.path().join("Games/GBA")).unwrap();
    std::fs::write(d.path().join("Games/GBA/mine.gba.part"), b"x").unwrap();
    std::fs::write(dir.join("0123"), b"left by a power cut").unwrap();
    let server = start_on(d.path(), roomy);
    assert_eq!(status(server.port(), "/api/fs").0, 200);
    assert_eq!(temps(d.path()), 0);
    cut(server.port(), &format!("{ROM}&offset=0"), 10, b"0123");
    assert_eq!(temps(d.path()), 1);
    server.stop();
    assert_eq!(temps(d.path()), 0);
    std::fs::write(dir.join("0123"), b"x").unwrap();
    slot::root::ensure(d.path());
    assert_eq!(temps(d.path()), 0);
    sweep_uploads(d.path());
    assert!(d.path().join("Games/GBA/mine.gba.part").exists());
}

#[test]
fn no_name_leaves_the_folder_and_the_pin_is_asked() {
    let (d, server) = start(roomy);
    let p = server.port();
    for name in [
        "..%2F..%2Fx.gba",
        "..",
        ".",
        "",
        "a%2Fb.gba",
        "a%5Cb.gba",
        "C%3Ax.gba",
        "a%00.gba",
        "x.gba%20",
    ] {
        let target = format!("/api/roms/GBA?upload&name={name}&size=1&offset=0");
        let (code, body) = post(p, &target, b"x");
        assert!((400..=403).contains(&code), "{name} {code} {body}");
        assert!((400..=403).contains(&status(p, &target).0), "{name}");
    }
    for target in [
        "/api/roms/%2e%2e/System?upload&name=slot&size=1&offset=0",
        "/api/fs/card/System?upload&name=slot&size=1&offset=0",
        "/api/fs/card/Cache/uploads?upload&name=x&size=1&offset=0",
        "/api/fs/card?upload&name=System&size=1&offset=0",
    ] {
        assert_eq!(post(p, target, b"x").0, 403, "{target}");
    }
    std::fs::create_dir_all(d.path().join("Games/GBA/folder.gba")).unwrap();
    let folder = "/api/roms/GBA?upload&name=folder.gba&size=1&offset=0";
    assert_eq!(post(p, folder, b"x").0, 400);
    assert_eq!(files_under(d.path()), ["Games"]);

    let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
    write!(
        s,
        "POST {ROM}&offset=0 HTTP/1.1\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    assert_eq!(answer(s).0, 401);
    server.stop();
}

#[test]
fn a_file_over_the_card_format_limit_is_refused_before_it_is_sent() {
    let (_d, server) = start(roomy);
    let target = "/api/roms/GBA?upload&name=big.gba&size=";
    assert_eq!(status(server.port(), &format!("{target}{}", 4 * GB)).0, 413);
    assert_eq!(
        status(server.port(), &format!("{target}{}", 4 * GB - 1)).0,
        200
    );
    server.stop();
}

/// The browser never reads the answer to a big body the server stopped reading.
#[test]
fn a_page_that_lost_the_refusal_is_told_when_it_asks_again() {
    let (d, server) = start(roomy);
    let p = server.port();
    // The card fails: the uploads folder cannot be made.
    std::fs::create_dir_all(d.path().join("Cache")).unwrap();
    std::fs::write(d.path().join(UPLOADS_DIR), b"").unwrap();
    assert_eq!(post(p, &format!("{ROM}&offset=0"), b"0123456789").0, 500);
    let (code, body) = status(p, &format!("{ROM}&retry"));
    assert_eq!(code, 500);
    assert_eq!(body["error"], "the card could not store the file");
    std::fs::remove_file(d.path().join(UPLOADS_DIR)).unwrap();
    assert_eq!(status(p, ROM).0, 200, "a new try starts clean");
    server.stop();
}

#[test]
fn a_page_that_lost_the_success_does_not_send_again() {
    let (d, server) = start(roomy);
    let p = server.port();
    assert_eq!(post(p, &format!("{ROM}&offset=0"), b"0123456789").0, 200);
    for _ in 0..2 {
        assert_eq!(status(p, &format!("{ROM}&retry")).1["done"], true);
    }
    std::fs::remove_file(d.path().join("Games/GBA/Emerald.gba")).unwrap();
    let (code, body) = status(p, &format!("{ROM}&retry"));
    assert_eq!((code, &body["received"]), (200, &0.into()), "{body}");
    assert_eq!(post(p, &format!("{ROM}&offset=0"), b"0123456789").0, 200);
    let (_, body) = status(p, ROM);
    assert_eq!(body["received"], 0, "sent again on purpose: {body}");
    server.stop();
}

#[test]
fn uploads_under_way_keep_their_room() {
    let (d, server) = start(tight);
    let p = server.port();
    let first = "/api/roms/GBA?upload&name=a.gba&size=60&offset=0";
    let mut s = open(p, &format!("POST {first}"), 60, &[1; 20]);
    let begun = Instant::now();
    while bytes_received(d.path()) < 20 {
        assert!(begun.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(status(p, "/api/fs").1["volumes"][0]["freeBytes"], 40);
    let other = "/api/roms/GBA?upload&name=b.gba&size=";
    assert_eq!(status(p, &format!("{other}41")).0, 507);
    assert_eq!(status(p, &format!("{other}40")).0, 200);
    s.write_all(&[1; 40]).unwrap();
    assert_eq!(answer(s).0, 200);
    server.stop();
}

#[test]
fn an_impossible_file_does_not_cost_the_others_what_they_sent() {
    let (_d, server) = start(tight);
    let p = server.port();
    let first = "/api/roms/GBA?upload&name=a.gba&size=90";
    cut(p, &format!("{first}&offset=0"), 90, &[1; 60]);
    let huge = "/api/roms/GBA?upload&name=b.gba&size=5000";
    assert_eq!(status(p, huge).0, 507);
    assert_eq!(status(p, first).1["received"], 60);
    server.stop();
}

/// 10 bytes under the reserve, on a card where leftovers hold 30 bytes: 20 can be had, not 25.
fn under_reserve(_: &Path) -> Space {
    Space {
        total: 32 * GB,
        free: RESERVE - 10,
        largest: None,
    }
}

#[test]
fn leftovers_that_only_refill_the_reserve_are_kept() {
    let (d, server) = start(under_reserve);
    let p = server.port();
    // Once it answers, the server has swept what a power cut left.
    assert_eq!(status(p, "/api/fs").0, 200);
    std::fs::create_dir_all(d.path().join(UPLOADS_DIR)).unwrap();
    std::fs::write(d.path().join(UPLOADS_DIR).join("left"), [1; 30]).unwrap();
    assert_eq!(status(p, "/api/fs").1["volumes"][0]["freeBytes"], 20);
    let target = "/api/roms/GBA?upload&name=a.gba&size=25";
    assert_eq!(status(p, target).0, 507);
    assert_eq!(temps(d.path()), 1);
    server.stop();
}

#[test]
fn a_multipart_upload_gives_back_the_room_it_has_filled() {
    let (d, server) = start(roomy);
    let p = server.port();
    let whole = 1 << 20;
    let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
    write!(
        s,
        "POST /api/roms/GBA HTTP/1.1\r\nAuthorization: Basic {AUTH}\r\nContent-Type: multipart/form-data; boundary=b\r\nContent-Length: {whole}\r\n\r\n--b\r\nContent-Disposition: form-data; name=\"f\"; filename=\"a.gba\"\r\n\r\n"
    )
    .unwrap();
    let sent = whole - 100_000;
    s.write_all(&vec![1; sent]).unwrap();
    let begun = Instant::now();
    while bytes_received(d.path()) + 1000 < sent as u64 {
        assert!(begun.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50));
    let free = status(p, "/api/fs").1["volumes"][0]["freeBytes"].as_u64();
    let kept = 8 * GB - RESERVE - free.unwrap();
    assert!((90_000..110_000).contains(&kept), "{kept}");
    drop(s);
    server.stop();
}

/// 100 bytes free in all, less than what big uploads leave.
fn almost_full(_: &Path) -> Space {
    Space {
        total: 32 * GB,
        free: 100,
        largest: None,
    }
}

#[test]
fn a_game_page_upload_uses_the_last_room_and_no_more() {
    let (d, server) = start(almost_full);
    let png = |len: usize| {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(len, 0);
        png
    };
    let rom = d.path().join("Games/GBA/Alpha.gba");
    for (target, file) in [
        ("saves?name=a.sav", "Saves/GBA/Alpha.sav"),
        ("guides?name=a.txt", "Guides/GBA/Alpha.txt"),
        ("art?name=a.png", "Labels/GBA/Alpha.png"),
    ] {
        let file = d.path().join(file);
        for path in [&rom, &file] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"old").unwrap();
        }
        let target = format!("/api/games/GBA/0/{target}&rom=Alpha.gba");
        let (code, body) = post(server.port(), &target, &png(101));
        assert_eq!(code, 507, "{target}: {body}");
        assert_eq!(std::fs::read(&file).unwrap(), b"old", "{target}");
        assert_eq!(temps(d.path()), 0, "{target}");
        assert_eq!(post(server.port(), &target, &png(100)).0, 200, "{target}");
        assert_eq!(std::fs::read(&file).unwrap(), png(100), "{target}");
    }
    // A game still leaves that room to the saves.
    let (code, _) = post(server.port(), &format!("{ROM}&offset=0"), b"0123456789");
    assert_eq!(code, 507);
    server.stop();
}

#[test]
fn a_big_file_refused_by_the_game_page_still_gets_its_answer() {
    let (d, server) = start(roomy);
    let rom = d.path().join("Games/GBA/Alpha.gba");
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(rom, b"rom").unwrap();
    let big = vec![7; 8 << 20];
    for target in ["saves?name=a.zip", "guides?name=a.pdf", "guides?name=a.txt"] {
        let (code, body) = post(
            server.port(),
            &format!("/api/games/GBA/0/{target}&rom=Alpha.gba"),
            &big,
        );
        assert!(code == 400 || code == 413, "{target}: {code} {body}");
    }
    server.stop();
}
