//! What the page may ask about the games of every system, and what stays with the four it manages.

use slot::server::Server;
use slot_store::Platform;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const AUTH: &str = "Authorization: Basic c2xvdDoxMjM0\r\n";
const MANAGED: [&str; 4] = ["GB", "GBA", "GBAV", "GBC"];
const TAKEN: &str = r#"{"error":"a file with that name exists"}"#;
const UNKNOWN: &str = r#"{"error":"platform not found"}"#;
const STAMP: &str = "2026-10-09_10-00-00";

/// Every system slot knows but the four the page manages, with the name of a game of each.
fn others() -> Vec<(Platform, &'static str, String)> {
    let out: Vec<_> = Platform::ALL
        .into_iter()
        .filter(|p| !MANAGED.contains(&p.dir_name()))
        .map(|p| (p, p.dir_name(), format!("Alpha.{}", p.extensions()[0])))
        .collect();
    assert_eq!(out.len(), Platform::ALL.len() - MANAGED.len());
    out
}

/// A card with one game per system, and nothing beside them.
fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    for (_, tag, rom) in others() {
        put(dir.path(), &format!("Games/{tag}/{rom}"), b"rom");
    }
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn ask(port: u16, auth: &str, method: &str, target: &str, body: &[u8]) -> (u16, String) {
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // A label takes seconds to draw in a debug build, more on a busy machine.
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    s.write_all(&raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok());
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_string());
    (status.unwrap_or(0), body.unwrap_or_default())
}

fn call(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, String) {
    ask(port, AUTH, method, target, body)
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
    writer
        .write_image_data(&[255, 255, 255, 255].repeat((w * h) as usize))
        .unwrap();
    drop(writer);
    out
}

fn json(body: &str) -> serde_json::Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

#[test]
fn the_games_of_every_system_are_listed() {
    let (d, server) = start();
    for (platform, tag, rom) in others() {
        put(d.path(), &format!("Labels/{tag}/ALPHA.PNG"), b"label");
        let (status, said) = call(server.port(), "GET", &format!("/api/games/{tag}"), b"");
        assert_eq!(status, 200, "{tag}: {said}");
        let list = json(&said);
        assert_eq!(list["platform"], tag);
        assert_eq!(list["displayName"], platform.name());
        let games = list["games"].as_array().unwrap();
        assert_eq!(games.len(), 1, "{tag}");
        assert_eq!(games[0]["id"], 0, "{tag}");
        assert_eq!(games[0]["rom"], rom.as_str());
        assert_eq!(games[0]["displayName"], "Alpha");
        assert_eq!(games[0]["hasArt"], true, "{tag}");
        // Its picture is not served: no address that would answer nothing.
        assert!(games[0].get("cartUrl").is_none(), "{tag}: {said}");
    }
    server.stop();
}

#[test]
fn a_new_picture_goes_to_a_game_of_every_system_that_has_none() {
    let (d, server) = start();
    let p = server.port();
    let sent = png(8, 8);
    for (_, tag, rom) in others() {
        let target = format!("/api/games/{tag}/0/art?rom={rom}&new");
        let (status, said) = call(p, "POST", &target, &sent);
        assert_eq!(status, 200, "{tag}: {said}");
        assert_eq!(read(d.path(), &format!("Labels/{tag}/Alpha.png")), sent);
        let before = everything(d.path());
        let (status, said) = call(p, "POST", &target, &png(4, 4));
        assert_eq!((status, said.as_str()), (409, TAKEN), "{tag}");
        assert_eq!(everything(d.path()), before, "{tag}");
    }
    server.stop();
}

/// Laid whole on its ground, once: the label there is stays to the byte.
#[test]
fn a_new_picture_is_taken_whole_for_every_system() {
    let (d, server) = start();
    let p = server.port();
    for (platform, tag, rom) in others() {
        let target = format!("/api/games/{tag}/0/art?rom={rom}&new&whole");
        let (status, said) = call(p, "POST", &target, &png(8, 20));
        assert_eq!(status, 200, "{tag}: {said}");
        let cart = slot_store::scan_platform(d.path(), platform)
            .unwrap()
            .remove(0);
        let label = read(d.path(), &format!("Labels/{tag}/Alpha.png"));
        let (_, w, h) = slot_ui::decode_png_bytes(&label).unwrap();
        let (lw, lh) = slot_ui::label_size(&cart);
        assert_eq!(w * lh, h * lw, "{tag}: {w}x{h} for {lw}x{lh}");
        let before = everything(d.path());
        let (status, said) = call(p, "POST", &target, &png(20, 8));
        assert_eq!((status, said.as_str()), (409, TAKEN), "{tag}");
        assert_eq!(everything(d.path()), before, "{tag}");
    }
    server.stop();
}

/// Whatever the case of its name, and not for a file that is no description.
#[test]
fn the_list_says_which_games_have_a_description() {
    let (d, server) = start();
    let p = server.port();
    let has = |tag: &str| {
        let list = json(&call(p, "GET", &format!("/api/games/{tag}"), b"").1);
        list["games"][0]["hasAbout"].clone()
    };
    put(d.path(), "Games/GBA/Alpha.gba", b"rom");
    let tags = others().into_iter().map(|(_, tag, _)| tag).chain(["GBA"]);
    for tag in tags {
        assert_eq!(has(tag), false, "{tag}");
        put(d.path(), &format!("Descriptions/{tag}/Alpha.png"), b"x");
        put(d.path(), &format!("Descriptions/{tag}/Beta.txt"), b"x");
        assert_eq!(has(tag), false, "{tag}");
        put(
            d.path(),
            &format!("Descriptions/{tag}/ALPHA.TXT"),
            b"A hero.",
        );
        assert_eq!(has(tag), true, "{tag}");
    }
    server.stop();
}

#[test]
fn a_description_goes_to_a_game_of_every_system() {
    let (d, server) = start();
    let p = server.port();
    for (_, tag, rom) in others() {
        let about = format!("/api/games/{tag}/0/about?rom={rom}");
        let new = format!("{about}&new");
        assert_eq!(call(p, "GET", &about, b"").0, 404, "{tag}");
        let (status, said) = call(p, "POST", &new, b"A hero.");
        assert_eq!(status, 200, "{tag}: {said}");
        let rel = format!("Descriptions/{tag}/Alpha.txt");
        assert_eq!(read(d.path(), &rel), b"A hero.");
        let (status, said) = call(p, "POST", &new, b"Another.");
        assert_eq!((status, said.as_str()), (409, TAKEN), "{tag}");
        assert_eq!(json(&call(p, "GET", &about, b"").1)["text"], "A hero.");
        assert_eq!(call(p, "DELETE", &about, b"").0, 200, "{tag}");
        assert!(!d.path().join(rel).exists());
    }
    server.stop();
}

/// Everything else is refused as before, as if the system were not there, and changes nothing.
#[test]
fn the_rest_stays_with_the_systems_the_page_manages() {
    let (d, server) = start();
    let picture = png(8, 8);
    let state = format!("/0/states/mgba/{STAMP}?");
    let asks: Vec<(&str, &str, &[u8])> = vec![
        // A game sent, renamed, deleted or taken away.
        ("POST", "?name=Beta", b"rom"),
        ("PUT", "?name=Beta", b"rom"),
        ("DELETE", "?", b""),
        ("POST", "/0?name=Beta", b"rom"),
        ("POST", "/0/rename?name=Gamma", b""),
        ("DELETE", "/0?", b""),
        ("DELETE", "/0?purge=true", b""),
        ("GET", "/0?", b""),
        ("GET", "/0/roms?", b""),
        ("GET", "/0/rom?", b""),
        ("POST", "/0/rom?name=Beta", b"rom"),
        // Its saves and its states.
        ("GET", "/0/saves?", b""),
        ("GET", "/0/saves?file=Alpha.sav", b""),
        ("POST", "/0/saves?name=a.sav", b"new"),
        ("POST", "/0/saves?name=a.sav&new", b"new"),
        ("DELETE", "/0/saves?file=Alpha.sav", b""),
        ("GET", "/0/copies?", b""),
        ("POST", "/0/copies?", b""),
        ("GET", "/0/states?", b""),
        ("GET", "/0/states/mgba/resume?", b""),
        ("DELETE", "/0/states/mgba/resume?", b""),
        ("DELETE", &state, b""),
        // Its guide, and its picture but for a new one.
        ("GET", "/0/guides?", b""),
        ("POST", "/0/guides?name=a.txt", b"new"),
        ("DELETE", "/0/guides?file=Alpha.txt", b""),
        ("GET", "/0/cart?", b""),
        ("GET", "/0/art?", b""),
        ("GET", "/0/art?new", b""),
        ("DELETE", "/0/art?", b""),
        ("DELETE", "/0/art?new", b""),
        ("POST", "/0/art?name=a.png", &picture),
        ("POST", "/0/art?logo", &picture),
        ("POST", "/0/art?whole", &picture),
        ("POST", "/0/art?name=a.png&whole", &picture),
        // Nor a new one asked for in a way that is not named.
        ("POST", "/0/art?new&whole&other", &picture),
        ("POST", "/0/art?new&replace", &picture),
        ("POST", "/0/fetch-label?", b""),
        ("POST", "/0/fetch-label?new", b""),
        // Something under what is open.
        ("GET", "/0/about/saves?", b""),
        ("POST", "/0/art/saves?new", &picture),
    ];
    for (_, tag, _) in others() {
        put(d.path(), &format!("Saves/{tag}/Alpha.sav"), b"save");
        put(d.path(), &format!("Labels/{tag}/Alpha.png"), b"label");
        put(d.path(), &format!("Guides/{tag}/Alpha.txt"), b"guide");
        for name in ["resume", STAMP] {
            let rel = format!("States/{tag}/mgba/Alpha/{name}.state");
            put(d.path(), &rel, b"state");
        }
    }
    let before = everything(d.path());
    for (_, tag, rom) in others() {
        for (method, what, body) in &asks {
            let target = format!("/api/games/{tag}{what}&rom={rom}");
            let (status, said) = call(server.port(), method, &target, body);
            assert_eq!((status, said.as_str()), (404, UNKNOWN), "{method} {target}");
        }
    }
    assert_eq!(everything(d.path()), before);
    server.stop();
}

/// A picture of the page's cache is given before the game is looked for.
#[test]
fn a_picture_left_in_the_cache_is_not_served() {
    let (d, server) = start();
    let v = "0123456789abcdef-0123456789abcdef";
    for (_, tag, rom) in others() {
        put(
            d.path(),
            &format!("Cache/server-carts/{tag}/{v}.webp"),
            b"webp",
        );
        let target = format!("/api/games/{tag}/0/cart?v={v}&rom={rom}");
        let (status, said) = call(server.port(), "GET", &target, b"");
        assert_eq!((status, said.as_str()), (404, UNKNOWN), "{tag}");
    }
    server.stop();
}

/// The lists of the page are made from these.
#[test]
fn the_page_is_told_of_no_other_system() {
    let (_d, server) = start();
    let (status, said) = call(server.port(), "GET", "/api/tags", b"");
    assert_eq!(status, 200, "{said}");
    let tags = json(&said);
    let mut tags: Vec<&str> = tags["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    tags.sort();
    assert_eq!(tags, MANAGED);
    server.stop();
}

#[test]
fn nothing_is_open_without_the_pin() {
    let (d, server) = start();
    let before = everything(d.path());
    for (method, what) in [
        ("GET", ""),
        ("POST", "/0/art?rom=Alpha.sfc&new"),
        ("GET", "/0/about?rom=Alpha.sfc"),
        ("GET", "/0/pictures?rom=Alpha.sfc"),
        ("POST", "/0/pictures?rom=Alpha.sfc&find=launchbox"),
        ("POST", "/0/about?rom=Alpha.sfc&new"),
        ("DELETE", "/0/about?rom=Alpha.sfc"),
    ] {
        let target = format!("/api/games/SNES{what}");
        let (status, _) = ask(server.port(), "", method, &target, b"");
        assert_eq!(status, 401, "{method} {target}");
    }
    assert_eq!(everything(d.path()), before);
    server.stop();
}

#[test]
fn a_system_slot_does_not_know_is_not_found() {
    let (d, server) = start();
    put(d.path(), "Games/N64/Alpha.z64", b"rom");
    for tag in ["N64", "..", "Games", "SNES%2F..%2FGBA"] {
        let (status, _) = call(server.port(), "GET", &format!("/api/games/{tag}"), b"");
        assert!((400..500).contains(&status), "{tag}: {status}");
    }
    server.stop();
}
