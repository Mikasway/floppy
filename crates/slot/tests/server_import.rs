//! What the page brings over from another frontend: a picture and a description, put on the card
//! only for a game that has none.

use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const AUTH: &str = "c2xvdDoxMjM0";
const TAKEN: &str = r#"{"error":"a file with that name exists"}"#;
const CHANGED: &str = r#"{"error":"the game at that id has changed"}"#;

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "Games/GBA/Alpha.gba", b"alpha-rom");
    put(dir.path(), "Games/GBA/Beta.gba", b"beta-rom");
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn call(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, String) {
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // A label takes seconds to draw in a debug build, more on a busy machine.
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // A long one comes in two goes, as over Wi-Fi: an answer given before the end cuts the second.
    let (first, rest) = raw.split_at(raw.len().min(1 << 20));
    s.write_all(first).unwrap();
    if !rest.is_empty() {
        std::thread::sleep(Duration::from_millis(500));
        s.write_all(rest).unwrap();
    }
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok());
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_string());
    (status.unwrap_or(0), body.unwrap_or_default())
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

fn read(root: &Path, rel: &str) -> Vec<u8> {
    std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Every file of the card with what it holds.
fn everything(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(everything(&path));
        } else {
            out.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    let mut writer = enc.write_header().unwrap();
    let px: Vec<u8> = (0..w * h)
        .flat_map(|i| [255, 255, 255, if i % w > w / 4 { 255 } else { 0 }])
        .collect();
    writer.write_image_data(&px).unwrap();
    drop(writer);
    out
}

fn text_of(said: &str) -> String {
    let said: serde_json::Value = serde_json::from_str(said).unwrap();
    said["text"].as_str().unwrap().to_string()
}

const ART: &str = "/api/games/GBA/0/art?name=a.png&rom=Alpha.gba";
const ABOUT: &str = "/api/games/GBA/0/about?rom=Alpha.gba";

fn new(target: &str) -> String {
    format!("{target}&new")
}

/// Asks while another writer holds the card, and lets it go once `meanwhile` is done.
fn asked_during(
    port: u16,
    target: String,
    body: Vec<u8>,
    meanwhile: impl FnOnce(),
) -> (u16, String) {
    let writing = slot::save_backup::exclusive();
    let asked = std::thread::spawn(move || call(port, "POST", &target, &body));
    std::thread::sleep(Duration::from_millis(500));
    meanwhile();
    drop(writing);
    asked.join().unwrap()
}

#[test]
fn a_new_picture_goes_to_a_game_that_has_none() {
    let (d, server) = start();
    let sent = png(8, 8);
    let (status, said) = call(server.port(), "POST", &new(ART), &sent);
    assert_eq!(status, 200, "{said}");
    assert_eq!(read(d.path(), "Labels/GBA/Alpha.png"), sent);
    server.stop();
}

#[test]
fn a_new_picture_leaves_the_label_of_the_card_to_the_byte() {
    for name in ["Alpha.png", "ALPHA.PNG"] {
        let (d, server) = start();
        let rel = format!("Labels/GBA/{name}");
        put(d.path(), &rel, b"chosen in the studio");
        let before = everything(d.path());
        for target in [new(ART), new(ART) + "&logo"] {
            let (status, said) = call(server.port(), "POST", &target, &png(8, 8));
            assert_eq!((status, said.as_str()), (409, TAKEN), "{target}");
            assert_eq!(everything(d.path()), before, "{target}");
        }
        server.stop();
    }
}

/// The game had no label when the page looked, nor when the console read the request.
#[test]
fn a_label_come_since_the_preview_is_kept() {
    let (d, server) = start();
    let (status, said) = asked_during(server.port(), new(ART), png(8, 8), || {
        assert!(!d.path().join("Labels/GBA/Alpha.png").exists());
        put(d.path(), "Labels/GBA/Alpha.png", b"come since");
    });
    assert_eq!((status, said.as_str()), (409, TAKEN));
    assert_eq!(read(d.path(), "Labels/GBA/Alpha.png"), b"come since");
    server.stop();
}

#[test]
fn nothing_is_put_under_the_old_name_of_a_game_renamed_meanwhile() {
    for (target, body) in [(ART, png(8, 8)), (ABOUT, b"A hero.".to_vec())] {
        let (d, server) = start();
        let (status, said) = asked_during(server.port(), new(target), body, || {
            let games = d.path().join("Games/GBA");
            std::fs::rename(games.join("Alpha.gba"), games.join("Delta.gba")).unwrap();
        });
        assert_eq!((status, said.as_str()), (409, CHANGED), "{target}");
        assert!(!d.path().join("Labels/GBA/Alpha.png").exists());
        assert!(!d.path().join("Descriptions").exists());
        server.stop();
    }
}

/// Without `new` nor `logo`, a picture is what it always was: put over the old one, as it came.
#[test]
fn a_picture_sent_as_before_still_replaces_and_is_not_touched() {
    let (d, server) = start();
    put(d.path(), "Labels/GBA/Alpha.png", b"old");
    let sent = b"\x89PNG\r\n\x1a\nnot even a whole one";
    let (status, said) = call(server.port(), "POST", ART, sent);
    assert_eq!((status, said.as_str()), (200, r#"{"ok":true}"#));
    assert_eq!(read(d.path(), "Labels/GBA/Alpha.png"), sent);
    server.stop();
}

#[test]
fn a_logo_is_laid_on_the_label_the_studio_would_make() {
    let (d, server) = start();
    let wheel = png(200, 80);
    let (status, said) = call(server.port(), "POST", &(new(ART) + "&logo"), &wheel);
    assert_eq!(status, 200, "{said}");
    let want = slot::art::make::logo_label(&wheel, None, "Alpha", slot_store::Platform::Gba);
    assert!(read(d.path(), "Labels/GBA/Alpha.png") == want.unwrap());
    server.stop();
}

#[test]
fn a_logo_that_cannot_be_drawn_is_refused() {
    let (d, server) = start();
    let before = everything(d.path());
    // Cut short, and one that claims more pixels than the console decodes.
    let cut = png(200, 80)[..60].to_vec();
    let mut huge = png(8, 8);
    huge[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
    for sent in [cut, huge] {
        let (status, said) = call(server.port(), "POST", &(new(ART) + "&logo"), &sent);
        assert_eq!(status, 400, "{said}");
        assert_eq!(said, r#"{"error":"label must be a png"}"#);
        assert_eq!(everything(d.path()), before);
    }
    server.stop();
}

#[test]
fn a_picture_is_taken_whole_only_when_new_and_not_as_a_logo() {
    let (d, server) = start();
    let p = server.port();
    let before = everything(d.path());
    for how in ["&whole", "&new&whole&logo", "&whole&logo"] {
        let (status, said) = call(p, "POST", &format!("{ART}{how}"), &png(8, 8));
        assert_eq!(status, 400, "{how}: {said}");
        assert_eq!(said, r#"{"error":"bad request"}"#, "{how}");
        assert_eq!(everything(d.path()), before, "{how}");
    }
    let sent = png(30, 80);
    let (status, said) = call(p, "POST", &(new(ART) + "&whole"), &sent);
    assert_eq!(status, 200, "{said}");
    let cart = slot_store::scan_platform(d.path(), slot_store::Platform::Gba)
        .unwrap()
        .remove(0);
    let want = slot::art::whole::whole_label(&sent, &cart);
    assert!(read(d.path(), "Labels/GBA/Alpha.png") == want.unwrap());
    server.stop();
}

/// Past the weight of a label, or claiming more pixels than the console decodes.
#[test]
fn a_whole_picture_has_the_bounds_of_a_label() {
    let (d, server) = start();
    let p = server.port();
    let before = everything(d.path());
    let target = new(ART) + "&whole";
    let mut heavy = png(8, 8);
    heavy.resize(8 * 1024 * 1024 + 1, 0);
    assert_eq!(call(p, "POST", &target, &heavy).0, 413);
    let mut huge = png(8, 8);
    huge[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
    for sent in [huge, png(200, 80)[..60].to_vec(), b"\xff\xd8\xff".to_vec()] {
        let (status, said) = call(p, "POST", &target, &sent);
        assert_eq!(status, 400, "{said}");
        assert_eq!(said, r#"{"error":"label must be a png"}"#);
    }
    assert_eq!(everything(d.path()), before);
    server.stop();
}

#[test]
fn a_description_is_sent_read_and_deleted() {
    let (d, server) = start();
    let p = server.port();
    assert_eq!(call(p, "GET", ABOUT, b"").0, 404);
    assert_eq!(call(p, "DELETE", ABOUT, b"").0, 404);
    let sent = "\u{feff}Un héros.\r\n\r\nDeux\tmondes\u{0}\u{202e}.\r\n";
    let (status, said) = call(p, "POST", &new(ABOUT), sent.as_bytes());
    assert_eq!((status, said.as_str()), (200, r#"{"ok":true}"#));
    let want = "Un héros.\n\nDeux mondes.";
    assert_eq!(
        read(d.path(), "Descriptions/GBA/Alpha.txt"),
        want.as_bytes()
    );
    let (status, said) = call(p, "GET", ABOUT, b"");
    assert_eq!((status, text_of(&said).as_str()), (200, want));
    assert_eq!(call(p, "DELETE", ABOUT, b"").0, 200);
    assert!(!d.path().join("Descriptions/GBA/Alpha.txt").exists());
    assert_eq!(call(p, "PUT", ABOUT, b"").0, 405);
    server.stop();
}

#[test]
fn a_description_already_there_is_kept() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Descriptions/GBA/ALPHA.TXT", b"Mine.");
    let before = everything(d.path());
    let (status, said) = call(p, "POST", &new(ABOUT), b"Theirs.");
    assert_eq!((status, said.as_str()), (409, TAKEN));
    // Nor by a request that does not say `new`.
    assert_eq!(call(p, "POST", ABOUT, b"Theirs.").0, 400);
    assert_eq!(everything(d.path()), before);
    let beta = "/api/games/GBA/1/about?rom=Beta.gba&new";
    let (status, said) = asked_during(p, beta.into(), b"Theirs.".to_vec(), || {
        put(d.path(), "Descriptions/GBA/Beta.txt", b"Come since.");
    });
    assert_eq!((status, said.as_str()), (409, TAKEN));
    assert_eq!(read(d.path(), "Descriptions/GBA/Beta.txt"), b"Come since.");
    server.stop();
}

#[test]
fn a_description_is_bounded_and_is_text() {
    let (d, server) = start();
    let p = server.port();
    let before = everything(d.path());
    let long = vec![b'a'; 8 * 1024 + 1];
    assert_eq!(call(p, "POST", &new(ABOUT), &long).0, 413);
    // Far past it, the page still reads the answer.
    assert_eq!(call(p, "POST", &new(ABOUT), &vec![b'a'; 3 << 20]).0, 413);
    assert_eq!(call(p, "POST", &new(ABOUT), b"caf\xe9").0, 400);
    assert_eq!(
        call(p, "POST", &new(ABOUT), " \r\n\u{200b}".as_bytes()).0,
        400
    );
    assert_eq!(everything(d.path()), before);
    assert_eq!(call(p, "POST", &new(ABOUT), &long[1..]).0, 200);
    assert_eq!(text_of(&call(p, "GET", ABOUT, b"").1).len(), 8 * 1024);
    // One a computer made too long is not read into the memory of the console.
    put(d.path(), "Descriptions/GBA/Alpha.txt", &long);
    let (status, said) = call(p, "GET", ABOUT, b"");
    assert_eq!(
        (status, said.as_str()),
        (500, r#"{"error":"card unavailable"}"#)
    );
    server.stop();
}

/// The page never says where: whatever it adds, the file has the name of the game.
#[test]
fn the_page_does_not_name_the_file() {
    let (d, server) = start();
    let more = "&name=..%2F..%2FConfig%2Fslot.state&file=Beta.txt";
    let target = format!("{}{more}", new(ABOUT));
    assert_eq!(call(server.port(), "POST", &target, b"A hero.").0, 200);
    assert_eq!(read(d.path(), "Descriptions/GBA/Alpha.txt"), b"A hero.");
    assert!(!d.path().join("Config").exists());
    assert!(!d.path().join("Descriptions/GBA/Beta.txt").exists());
    server.stop();
}

#[test]
fn a_description_is_asked_for_by_the_name_of_its_game() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Descriptions/GBA/Alpha.txt", b"A hero.");
    let before = everything(d.path());
    let other = "/api/games/GBA/0/about?rom=Aaa.gba";
    for (method, target) in [
        ("GET", other.into()),
        ("POST", new(other)),
        ("DELETE", other.into()),
    ] {
        let (status, said) = call(p, method, &target, b"");
        assert_eq!((status, said.as_str()), (409, CHANGED), "{method}");
    }
    assert_eq!(call(p, "POST", "/api/games/GBA/0/about?new", b"x").0, 400);
    assert_eq!(call(p, "DELETE", "/api/games/GBA/0/about", b"").0, 400);
    assert_eq!(everything(d.path()), before);
    server.stop();
}

#[cfg(unix)]
#[test]
fn a_description_a_link_leads_out_of_the_card_for_is_left_alone() {
    let (d, server) = start();
    let p = server.port();
    let out = tempfile::tempdir().unwrap();
    put(out.path(), "secret.txt", b"secret");
    let dir = d.path().join("Descriptions/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(out.path().join("secret.txt"), dir.join("Alpha.txt")).unwrap();
    assert_eq!(call(p, "GET", ABOUT, b"").0, 403);
    assert_eq!(call(p, "POST", &new(ABOUT), b"x").0, 409);
    assert_eq!(call(p, "DELETE", ABOUT, b"").0, 403);
    assert_eq!(read(out.path(), "secret.txt"), b"secret");
    server.stop();
}

#[test]
fn a_description_follows_its_game() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Descriptions/GBA/Alpha.txt", b"A hero.");
    put(d.path(), "Descriptions/GBA/Beta.txt", b"Another.");
    let rename = "/api/games/GBA/0/rename?rom=Alpha.gba&name=";
    // The name is taken: nothing moves.
    put(d.path(), "Descriptions/GBA/Gamma.txt", b"Alone.");
    let before = everything(d.path());
    assert_eq!(call(p, "POST", &format!("{rename}Gamma"), b"").0, 409);
    assert_eq!(everything(d.path()), before);
    assert_eq!(call(p, "POST", &format!("{rename}Aaa"), b"").0, 200);
    assert_eq!(read(d.path(), "Descriptions/GBA/Aaa.txt"), b"A hero.");
    assert!(!d.path().join("Descriptions/GBA/Alpha.txt").exists());
    // Kept with the saves, unless all of the game is to go.
    assert_eq!(
        call(p, "DELETE", "/api/games/GBA/1?rom=Beta.gba", b"").0,
        200
    );
    assert!(d.path().join("Descriptions/GBA/Beta.txt").exists());
    assert_eq!(
        call(p, "DELETE", "/api/games/GBA/0?rom=Aaa.gba&purge=true", b"").0,
        200
    );
    assert!(!d.path().join("Descriptions/GBA/Aaa.txt").exists());
    server.stop();
}
