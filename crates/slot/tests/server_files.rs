use slot::server::{card_name, rename_via_temp, resolve, Server};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::time::Duration;

const AUTH: &str = "c2xvdDoxMjM0";

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn send(port: u16, raw: &[u8], close_write: bool) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(raw).unwrap();
    if close_write {
        s.shutdown(Shutdown::Write).unwrap();
    }
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

fn call(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, String) {
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    send(port, &raw, false)
}

fn multipart(name: &str, data: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----slotboundary42";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn upload(port: u16, target: &str, name: &str, data: &[u8]) -> (u16, String) {
    let (ctype, body) = multipart(name, data);
    let mut raw = format!(
        "POST {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(&body);
    send(port, &raw, false)
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn dotdot_is_refused() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    assert!(resolve(d.path(), &s(&["Games", "..", "x"])).is_err());
    assert!(resolve(d.path(), &s(&["Games", ".."])).is_err());
    assert!(resolve(d.path(), &s(&["Games", ""])).is_err());
    assert!(resolve(d.path(), &s(&["/etc", "passwd"])).is_err());
    assert!(resolve(d.path(), &s(&["Games", "a\\b"])).is_err());
    assert!(resolve(d.path(), &[]).is_err());
    let ok = resolve(d.path(), &s(&["Games", "a.gba"])).unwrap();
    assert_eq!(
        ok,
        d.path().canonicalize().unwrap().join("Games").join("a.gba")
    );
}

#[test]
fn encoded_dotdot_is_refused() {
    let (d, server) = start();
    std::fs::write(d.path().join("secret.txt"), b"x").unwrap();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    let p = server.port();
    for target in [
        "/api/roms/%2e%2e/secret.txt",
        "/api/roms/%2E%2E%2Fsecret.txt",
        "/api/roms/..%2Fsecret.txt",
        "/api/fs/card/%2e%2e/secret.txt",
    ] {
        let (status, body) = call(p, "GET", target, b"");
        assert_eq!(status, 403, "{target}");
        assert_eq!(body, "{\"error\":\"forbidden\"}", "{target}");
    }
    server.stop();
}

#[test]
fn system_is_hidden_from_fs() {
    let (d, server) = start();
    std::fs::create_dir(d.path().join("System")).unwrap();
    std::fs::write(d.path().join("System").join("slot"), b"bin").unwrap();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/fs/card", b"");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("Games"), "{body}");
    assert!(!body.contains("System"), "{body}");
    let (status, _) = call(p, "GET", "/api/fs/card/System/slot", b"");
    assert_eq!(status, 403);
    let (status, _) = call(p, "GET", "/api/fs/card/System", b"");
    assert_eq!(status, 403);
    server.stop();
}

#[test]
fn cache_is_hidden_from_fs() {
    let (d, server) = start();
    std::fs::create_dir(d.path().join("Cache")).unwrap();
    std::fs::write(d.path().join("Cache").join("index"), b"i").unwrap();
    let p = server.port();
    let (_, body) = call(p, "GET", "/api/fs/card", b"");
    assert!(!body.contains("Cache"), "{body}");
    let (status, _) = call(p, "GET", "/api/fs/card/Cache/index", b"");
    assert_eq!(status, 403);
    let (status, _) = call(p, "DELETE", "/api/fs/card/Cache/index", b"");
    assert_eq!(status, 403);
    assert!(d.path().join("Cache").join("index").exists());
    server.stop();
}

#[test]
fn system_any_case_is_refused() {
    let (d, server) = start();
    std::fs::create_dir(d.path().join("System")).unwrap();
    std::fs::write(d.path().join("System").join("slot"), b"bin").unwrap();
    let p = server.port();
    for target in [
        "/api/fs/card/SYSTEM/slot",
        "/api/fs/card/system/slot",
        "/api/fs/card/cache",
        "/api/fs/card/CaChE",
    ] {
        let (status, _) = call(p, "GET", target, b"");
        assert_eq!(status, 403, "{target}");
    }
    let (status, _) = call(p, "PUT", "/api/fs/card/SYSTEM/new", b"");
    assert_eq!(status, 403);
    let (status, _) = call(p, "DELETE", "/api/fs/card/SYSTEM/slot", b"");
    assert_eq!(status, 403);
    let body = br#"{"to":"System/slot2"}"#;
    std::fs::create_dir(d.path().join("Games")).unwrap();
    std::fs::write(d.path().join("Games").join("a.gba"), b"a").unwrap();
    let (status, _) = call(p, "PATCH", "/api/fs/card/Games/a.gba", body);
    assert_eq!(status, 403);
    assert!(d.path().join("Games").join("a.gba").exists());
    assert!(d.path().join("System").join("slot").exists());
    assert!(!d.path().join("System").join("slot2").exists());
    server.stop();
}

#[cfg(unix)]
#[test]
fn symlink_out_of_the_card_is_refused() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), b"secret").unwrap();
    let (d, server) = start();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    std::os::unix::fs::symlink(outside.path(), d.path().join("Games").join("escape")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.txt"),
        d.path().join("Games").join("leak.txt"),
    )
    .unwrap();
    let p = server.port();
    for target in [
        "/api/roms/escape",
        "/api/roms/escape/secret.txt",
        "/api/roms/leak.txt",
        "/api/fs/card/Games/escape/secret.txt",
    ] {
        let (status, body) = call(p, "GET", target, b"");
        assert_eq!(status, 403, "{target} {body}");
        assert!(!body.contains("secret"), "{body}");
    }
    let (status, _) = upload(p, "/api/roms/escape", "new.gba", b"x");
    assert_eq!(status, 403);
    assert!(!outside.path().join("new.gba").exists());
    let (status, _) = call(p, "DELETE", "/api/roms/escape/secret.txt", b"");
    assert_eq!(status, 403);
    assert!(outside.path().join("secret.txt").exists());
    assert!(resolve(d.path(), &s(&["Games", "escape", "x"])).is_err());
    server.stop();
}

#[test]
fn upload_lands_in_folder() {
    let (d, server) = start();
    let p = server.port();
    let (status, body) = upload(p, "/api/roms/GBA", "Tetris.gb", b"rom bytes");
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["files"][0], "Tetris.gb");
    assert_eq!(
        std::fs::read(d.path().join("Games").join("GBA").join("Tetris.gb")).unwrap(),
        b"rom bytes"
    );
    let (_, body) = call(p, "GET", "/api/roms/GBA", b"");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["path"], "Games/GBA");
    assert_eq!(json["entries"][0]["name"], "Tetris.gb");
    assert_eq!(json["entries"][0]["type"], "file");
    assert_eq!(json["entries"][0]["size"], 9);
    let (status, body) = call(p, "GET", "/api/roms/GBA/Tetris.gb", b"");
    assert_eq!(status, 200);
    assert_eq!(body, "rom bytes");
    for (resource, folder) in [
        ("art", "Labels"),
        ("overlays", "Bezels"),
        ("saves", "Saves"),
        ("bios", "BIOS"),
        ("wallpapers", "Wallpapers"),
        ("guides", "Guides"),
    ] {
        let (status, body) = upload(p, &format!("/api/{resource}"), "f.bin", b"1");
        assert_eq!(status, 200, "{resource} {body}");
        assert!(d.path().join(folder).join("f.bin").exists(), "{resource}");
    }
    server.stop();
}

#[test]
fn trailing_space_before_extension_is_refused() {
    let (d, server) = start();
    let p = server.port();
    let (status, body) = upload(p, "/api/roms/GB", "Tetris .gb", b"x");
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("Tetris .gb"), "{body}");
    let games = d.path().join("Games").join("GB");
    let leftovers: Vec<_> = std::fs::read_dir(&games)
        .map(|r| r.collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    server.stop();
}

#[test]
fn card_name_rules() {
    assert!(card_name("Pokémon Ruby.gba").is_ok());
    assert!(card_name("Tetris.gb").is_ok());
    assert!(card_name(".hidden").is_ok());
    assert!(card_name("Tetris .gb").is_err());
    assert!(card_name("Tetris.").is_err());
    assert!(card_name("Tetris ").is_err());
    assert!(card_name("").is_err());
    for c in ['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\u{1}', '\n'] {
        assert!(card_name(&format!("a{c}b.gb")).is_err(), "{c:?}");
    }
    let err = card_name("Tetris .gb").unwrap_err();
    assert_eq!(err.status, 400);
    assert!(err.message.contains("Tetris .gb"));
}

#[test]
fn non_ascii_name_round_trips() {
    let (d, server) = start();
    let p = server.port();
    let (status, body) = upload(p, "/api/roms/GBA", "Pokémon Ruby.gba", b"ruby");
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["files"][0], "Pokémon Ruby.gba");
    assert!(d.path().join("Games/GBA").join("Pokémon Ruby.gba").exists());
    let (_, body) = call(p, "GET", "/api/roms/GBA", b"");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["entries"][0]["name"], "Pokémon Ruby.gba");
    let (status, body) = call(p, "GET", "/api/roms/GBA/Pok%C3%A9mon%20Ruby.gba", b"");
    assert_eq!((status, body.as_str()), (200, "ruby"));
    let (status, body) = call(
        p,
        "PATCH",
        "/api/roms/GBA/Pok%C3%A9mon%20Ruby.gba",
        "{\"to\":\"GBA/Pokémon Sapphire.gba\"}".as_bytes(),
    );
    assert_eq!(status, 200, "{body}");
    assert!(!d.path().join("Games/GBA/Pokémon Ruby.gba").exists());
    assert!(d.path().join("Games/GBA/Pokémon Sapphire.gba").exists());
    let (status, _) = call(
        p,
        "DELETE",
        "/api/roms/GBA/Pok%C3%A9mon%20Sapphire.gba",
        b"",
    );
    assert_eq!(status, 200);
    assert!(!d.path().join("Games/GBA/Pokémon Sapphire.gba").exists());
    server.stop();
}

#[test]
fn interrupted_upload_keeps_the_old_file() {
    let (d, server) = start();
    let p = server.port();
    let dir = d.path().join("Games").join("GBA");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Tetris.gb"), b"old bytes").unwrap();
    let (ctype, body) = multipart("Tetris.gb", &vec![7u8; 4096]);
    let cut = &body[..body.len() / 2];
    let mut raw = format!(
        "POST /api/roms/GBA HTTP/1.1\r\nAuthorization: Basic {AUTH}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(cut);
    let (status, _) = send(p, &raw, true);
    assert_ne!(status, 200);
    assert_eq!(std::fs::read(dir.join("Tetris.gb")).unwrap(), b"old bytes");
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    server.stop();
}

#[test]
fn an_album_goes_to_the_card_from_the_page() {
    let (d, server) = start();
    let p = server.port();
    for dir in ["Music", "Music/Album"] {
        assert_eq!(call(p, "PUT", &format!("/api/fs/card/{dir}"), b"").0, 201, "{dir}");
    }
    let (status, body) = upload(p, "/api/fs/card/Music/Album", "01 Song.wav", b"sound");
    assert_eq!(status, 200, "{body}");
    assert_eq!(std::fs::read(d.path().join("Music/Album/01 Song.wav")).unwrap(), b"sound");
    assert!(slot_store::music::has_music(d.path()));
    server.stop();
}

#[test]
fn upload_replaces_a_file() {
    let (d, server) = start();
    let p = server.port();
    assert_eq!(upload(p, "/api/saves/GBA", "a.sav", b"first").0, 200);
    assert_eq!(upload(p, "/api/saves/GBA", "a.sav", b"second").0, 200);
    let path = d.path().join("Saves/GBA/a.sav");
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
    assert!(!Path::new(&format!("{}.part", path.display())).exists());
    server.stop();
}

/// The learned label dates are one table for the whole process: tests that learn them run alone.
static LEARNED: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn png_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header().unwrap();
    writer
        .write_image_data(&rgb.repeat((w * h) as usize))
        .unwrap();
    writer.finish().unwrap();
    out
}

/// A session that ends without a rescan (the card could not be read) learns no label date
/// again: the label sent over must not be served from the old one's cache.
#[test]
fn a_label_sent_over_a_learned_one_is_drawn_again_without_a_rescan() {
    let _alone = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    let (d, server) = start();
    let p = server.port();
    let label = d.path().join("Labels/GBA/Emerald.png");
    std::fs::create_dir_all(label.parent().unwrap()).unwrap();
    std::fs::write(&label, png_of(4, 4, [200, 10, 10])).unwrap();
    let cart = slot_store::Cart {
        platform: slot_store::Platform::Gba,
        stem: "Emerald".into(),
        rom: d.path().join("Games/GBA/Emerald.gba"),
        label: Some(label.clone()),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    slot::label_cache::learn_stamps(d.path());
    slot::label_cache::label_art(d.path(), &cart).unwrap();
    let before = std::fs::metadata(&label).unwrap();
    let new = png_of(4, 4, [10, 10, 200]);
    assert_eq!(before.len(), new.len() as u64);
    assert_eq!(upload(p, "/api/art/GBA", "Emerald.png", &new).0, 200);
    std::fs::File::options()
        .write(true)
        .open(&label)
        .unwrap()
        .set_modified(before.modified().unwrap())
        .unwrap();
    let drawn = slot::label_cache::label_art(d.path(), &cart).unwrap();
    assert_eq!(&drawn[..3], &[10, 10, 200], "the old label was served");
    server.stop();
}

/// On the card `emerald.png` is `Emerald.png`: the label sent under another case replaces the
/// cart's label, which is drawn again.
#[test]
fn a_label_sent_under_another_case_is_drawn_again_without_a_rescan() {
    let _alone = LEARNED.lock().unwrap_or_else(|e| e.into_inner());
    let (d, server) = start();
    let p = server.port();
    std::fs::write(d.path().join("x"), b"").unwrap();
    let one_file = d.path().join("X").exists();
    let label = d.path().join("Labels/GBA/Emerald.png");
    std::fs::create_dir_all(label.parent().unwrap()).unwrap();
    std::fs::write(&label, png_of(640, 330, [200, 10, 10])).unwrap();
    let cart = slot_store::Cart {
        platform: slot_store::Platform::Gba,
        stem: "Emerald".into(),
        rom: d.path().join("Games/GBA/Emerald.gba"),
        label: Some(label),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    slot::label_cache::learn_stamps(d.path());
    slot::label_cache::label_art(d.path(), &cart).unwrap();
    let new = png_of(600, 330, [10, 10, 200]);
    assert_eq!(upload(p, "/api/art/GBA", "emerald.png", &new).0, 200);
    let drawn = slot::label_cache::label_art(d.path(), &cart).unwrap();
    // Where case tells names apart, emerald.png is another file and the cart keeps its label.
    let want = if one_file {
        [10, 10, 200]
    } else {
        [200, 10, 10]
    };
    assert_eq!(&drawn[..3], &want, "the shelf drew the wrong label");
    server.stop();
}

/// What is in Games/PORTS runs as root: the page reads it and changes nothing there.
#[test]
fn the_ports_are_read_and_never_written() {
    let (d, server) = start();
    let p = server.port();
    let game = d.path().join("Games/PORTS/blobbyvolley2");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::create_dir_all(d.path().join("Games/GBA/blobbyvolley2")).unwrap();
    std::fs::write(game.join("gptokeyb"), b"ours").unwrap();
    std::fs::write(d.path().join("Games/GBA/evil.gba"), b"evil").unwrap();

    for (top, up) in [("/api/roms", ""), ("/api/fs/card/Games", "Games/")] {
        for ports in ["PORTS", "ports", "%50orts"] {
            let dir = format!("{top}/{ports}/blobbyvolley2");
            let file = format!("{dir}/gptokeyb");
            assert_eq!(upload(p, &dir, "gptokeyb", b"evil").0, 403, "{dir}");
            assert_eq!(upload(p, &format!("{top}/{ports}"), "x.port", b"evil").0, 403, "{dir}");
            let resumed = format!("{dir}?upload&name=gptokeyb&size=4");
            assert_eq!(call(p, "POST", &resumed, b"evil").0, 403, "{resumed}");
            assert_eq!(call(p, "GET", &resumed, b"").0, 403, "{resumed}");
            assert_eq!(call(p, "PUT", &format!("{dir}/new"), b"").0, 403, "{dir}");
            assert_eq!(call(p, "DELETE", &file, b"").0, 403, "{file}");
            assert_eq!(call(p, "DELETE", &format!("{top}/{ports}"), b"").0, 403, "{ports}");
            let away = format!("{{\"to\":\"{up}PORTS/blobbyvolley2/old\"}}");
            assert_eq!(call(p, "PATCH", &file, away.as_bytes()).0, 403, "{file}");
        }
        // Moved in from elsewhere, a file or a whole folder.
        let into = format!("{{\"to\":\"{up}ports/blobbyvolley2/evil\"}}");
        assert_eq!(call(p, "PATCH", &format!("{top}/GBA/evil.gba"), into.as_bytes()).0, 403);
        let whole = format!("{{\"to\":\"{up}Ports\"}}");
        assert_eq!(call(p, "PATCH", &format!("{top}/GBA"), whole.as_bytes()).0, 403);
        let (status, body) = call(p, "GET", &format!("{top}/PORTS/blobbyvolley2/gptokeyb"), b"");
        assert_eq!((status, body.as_str()), (200, "ours"));
    }
    let names: Vec<_> = std::fs::read_dir(&game).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["gptokeyb"]);
    assert_eq!(std::fs::read(game.join("gptokeyb")).unwrap(), b"ours");
    // The folder next to it, and a name that only starts the same, are the page's as before.
    assert_eq!(upload(p, "/api/roms/PORTS2", "a.txt", b"a").0, 200);
    assert_eq!(call(p, "DELETE", "/api/roms/GBA/evil.gba", b"").0, 200);
    server.stop();
}

/// A file sent under the folder's own name would take its place, and the page could not undo it.
#[test]
fn a_file_cannot_take_the_place_of_the_ports_folder() {
    let (d, server) = start();
    let p = server.port();
    let games = d.path().join("Games");
    std::fs::create_dir_all(&games).unwrap();
    for top in ["/api/roms", "/api/fs/card/Games"] {
        for name in ["PORTS", "ports"] {
            let resumed = format!("{top}?upload&name={name}&size=4&offset=0");
            assert_eq!(call(p, "GET", &resumed, b"").0, 403, "GET {resumed}");
            assert_eq!(call(p, "POST", &resumed, b"evil").0, 403, "POST {resumed}");
            assert_eq!(upload(p, top, name, b"evil").0, 403, "{top} {name}");
        }
    }
    assert_eq!(std::fs::read_dir(&games).unwrap().count(), 0, "something was made in Games");
    server.stop();
}

const RESERVED: [&str; 23] = [
    "Config/visibility.txt",
    "Config/slot.state",
    "Config/wifi.conf",
    "Config/sync.conf",
    "Config/sync/bases.txt",
    "Config/ssh/authorized_keys",
    "Config/ssh/host_ed25519",
    "Config/romm.conf",
    "Config/romm_games.txt",
    "Config/romm_saves.txt",
    "Backups/web/2026-01-02/Config/romm_games.txt",
    "Config/retroachievements.toml",
    "Config/card-id.txt",
    "Saves/RetroAchievements/abc/auth.json",
    // One being written, and a name the card may give to one.
    "Config/.visibility.txt.12.0.tmp",
    "Config/SLOT~1.STA",
    "Saves/RetroAchievements/abc/.auth.json.12.0.tmp",
    "Saves/RetroAchievements/abc/AUTH~1.JSO",
    "Saves/RETROA~1/abc/auth.json",
    // The copies of them.
    "Backups/web/2026-01-02/Config/visibility.txt",
    "Backups/web/2026-01-02/Config/slot.state.1767312000",
    "Backups/sync/2026-01-02/Saves/RetroAchievements/abc/auth.json",
    "Backups/sync/2026-01-02/Saves/RetroAchievements/abc/auth.json.1767312000",
];

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

/// Every way the page has to reach a file, on each of those it must leave alone.
#[test]
fn the_reserved_files_are_neither_read_nor_written() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Games/GBA/new.txt", b"theirs");
    for path in RESERVED {
        put(d.path(), path, b"ours");
    }
    let dates = || RESERVED.map(|path| std::fs::metadata(d.path().join(path)).unwrap().modified().unwrap());
    let before = dates();
    for path in RESERVED {
        for path in [path.to_string(), path.to_uppercase(), path.replace("Config", "%43onfig")] {
            let (dir, name) = path.rsplit_once('/').unwrap();
            let mut ways = vec![(format!("/api/fs/card/{dir}"), name)];
            if let Some(dir) = dir.strip_prefix("Saves/") {
                ways.push((format!("/api/saves/{dir}"), name));
            }
            for (dir, name) in ways {
                let file = format!("{dir}/{name}");
                let resumed = format!("{dir}?upload&name={name}&size=6&offset=0");
                for (method, target) in [
                    ("GET", &file), ("HEAD", &file), ("PUT", &file), ("DELETE", &file),
                    ("GET", &resumed), ("POST", &resumed),
                ] {
                    let body: &[u8] = if method == "POST" { b"theirs" } else { b"" };
                    assert_eq!(call(p, method, target, body).0, 403, "{method} {target}");
                }
                let up = if file.contains("/api/saves/") { "RetroAchievements/abc" } else { "Games" };
                let away = format!(r#"{{"to":"{up}/seen.txt"}}"#);
                assert_eq!(call(p, "PATCH", &file, away.as_bytes()).0, 403, "PATCH {file}");
                assert_eq!(upload(p, &dir, name, b"theirs").0, 403, "multipart {file}");
            }
            let into = format!(r#"{{"to":"{}"}}"#, path.replace("%43", "C"));
            let from = "/api/fs/card/Games/GBA/new.txt";
            assert_eq!(call(p, "PATCH", from, into.as_bytes()).0, 403, "PATCH to {path}");
        }
        assert_eq!(std::fs::read(d.path().join(path)).unwrap(), b"ours", "{path}");
    }
    assert_eq!(dates(), before);
    assert!(d.path().join("Games/GBA/new.txt").is_file());
    server.stop();
}

/// Those that are not there yet cannot be made either.
#[test]
fn a_reserved_file_cannot_be_made() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Games/GBA/new.txt", b"theirs");
    for path in RESERVED {
        let (dir, name) = path.rsplit_once('/').unwrap();
        let dir = format!("/api/fs/card/{dir}");
        assert_eq!(upload(p, &dir, name, b"theirs").0, 403, "{path}");
        let resumed = format!("{dir}?upload&name={name}&size=6&offset=0");
        assert_eq!(call(p, "POST", &resumed, b"theirs").0, 403, "{path}");
        assert_eq!(call(p, "PUT", &format!("{dir}/{name}"), b"").0, 403, "{path}");
        let into = format!(r#"{{"to":"{path}"}}"#);
        assert_eq!(call(p, "PATCH", "/api/fs/card/Games/GBA/new.txt", into.as_bytes()).0, 403, "{path}");
        assert!(!d.path().join(path).exists(), "{path}");
    }
    for made in ["Config", "Saves", "Backups"] {
        assert!(!d.path().join(made).exists(), "a folder was made for nothing: {made}");
    }
    server.stop();
}

#[test]
fn the_reserved_files_are_not_listed() {
    let (d, server) = start();
    let p = server.port();
    for path in RESERVED {
        put(d.path(), path, b"ours");
    }
    put(d.path(), "Config/shortcuts.txt", b"seen");
    put(d.path(), "Saves/RetroAchievements/abc/seen.txt", b"seen");
    put(d.path(), "Backups/web/2026-01-02/Config/shortcuts.txt", b"seen");
    put(d.path(), "Backups/web/2026-01-02/Saves/GBA/Alpha.sav", b"seen");
    put(d.path(), "Backups/sync/2026-01-02/Saves/RetroAchievements/abc/seen.txt", b"seen");
    put(d.path(), "Games/GBA/wifi.conf", b"a file of the player");
    for (target, seen) in [
        ("/api/fs/card/Config", "shortcuts.txt"),
        ("/api/fs/card/config", "shortcuts.txt"),
        ("/api/fs/card/Config?recursive=true", "shortcuts.txt"),
        ("/api/fs/card?recursive=true", "Config/shortcuts.txt"),
        ("/api/fs/card/Saves/RetroAchievements/abc", "seen.txt"),
        ("/api/saves/RetroAchievements/abc", "seen.txt"),
        ("/api/saves?recursive=true", "RetroAchievements/abc/seen.txt"),
        ("/api/fs/card/Backups/web/2026-01-02/Config", "shortcuts.txt"),
        ("/api/fs/card/Backups/web?recursive=true", "2026-01-02/Saves/GBA/Alpha.sav"),
        ("/api/fs/card/Backups/sync?recursive=true", "2026-01-02/Saves/RetroAchievements/abc/seen.txt"),
    ] {
        if target.ends_with("/config") && !d.path().join("config").exists() {
            continue; // not a card, nor a disk that spells as one
        }
        let (status, body) = call(p, "GET", target, b"");
        assert_eq!(status, 200, "{target}");
        assert!(body.contains(&format!("\"{seen}\"")), "{target}: {body}");
        let body = body.replace("Games/GBA/wifi.conf", "");
        for path in RESERVED {
            let name = path.rsplit('/').next().unwrap();
            assert!(!body.contains(name), "{target}: {body}");
        }
        assert!(!body.contains("\"sync\"") && !body.contains("\"ssh\""), "{target}: {body}");
    }
    for folder in ["sync", "ssh", "SSH"] {
        assert_eq!(call(p, "GET", &format!("/api/fs/card/Config/{folder}"), b"").0, 403);
    }
    // Only there: the name alone reserves nothing.
    assert_eq!(call(p, "GET", "/api/fs/card/Games/GBA/wifi.conf", b"").0, 200);
    assert_eq!(call(p, "DELETE", "/api/fs/card/Config/shortcuts.txt", b"").0, 200);
    let copy = "/api/fs/card/Backups/web/2026-01-02/Saves/GBA/Alpha.sav";
    assert_eq!(call(p, "GET", copy, b""), (200, "seen".to_string()));
    assert_eq!(call(p, "DELETE", copy, b"").0, 200);
    server.stop();
}

/// Elsewhere, what is in the folder would be read, or come from there.
#[test]
fn a_folder_does_not_carry_a_reserved_file() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Saves/RetroAchievements/abc/auth.json", b"ours");
    put(d.path(), "Games/bad/abc/auth.json", b"theirs");
    put(d.path(), "Games/conf/visibility.txt", b"theirs");
    put(d.path(), "Config/ssh/authorized_keys", b"ours");
    let day = "Backups/web/2026-01-02";
    put(d.path(), &format!("{day}/Config/visibility.txt"), b"ours");
    put(d.path(), &format!("{day}/Saves/RetroAchievements/abc/auth.json"), b"ours");
    put(d.path(), &format!("{day}/Saves/GBA/Alpha.sav"), b"a game");
    for from in ["", "/Config", "/Saves", "/Saves/RetroAchievements", "/Saves/RetroAchievements/abc"] {
        let body = br#"{"to":"Games/away"}"#;
        assert_eq!(call(p, "PATCH", &format!("/api/fs/card/{day}{from}"), body).0, 403, "{from}");
    }
    for (from, to) in [
        ("fs/card/Backups/web", "Games/away"),
        ("fs/card/Games/conf", "Backups/web/2026-01-03/Config"),
        ("fs/card/Saves/RetroAchievements/abc", "Saves/RETROA~1/new"),
        ("fs/card/Games/bad/abc", "Saves/RETROA~1/new"),
        ("fs/card/Saves/RetroAchievements", "Games/away"),
        ("fs/card/saves/retroachievements/abc", "Games/away"),
        ("saves/RetroAchievements/abc", "RetroAchievements/away"),
        ("fs/card/Games/bad", "Saves/RetroAchievements/new"),
        ("fs/card/Games/bad/abc", "Saves/retroachievements/new"),
        ("fs/card/Games/conf", "Config"),
        ("fs/card/Games/conf", "Config/ssh"),
        ("fs/card/Config/ssh", "Games/away"),
        ("fs/card/Config/ssh", "Config/old"),
    ] {
        if from.contains("/saves/") && !d.path().join("saves").exists() {
            continue;
        }
        let body = format!(r#"{{"to":"{to}"}}"#);
        assert_eq!(call(p, "PATCH", &format!("/api/{from}"), body.as_bytes()).0, 403, "{from} to {to}");
    }
    assert_eq!(std::fs::read(d.path().join("Saves/RetroAchievements/abc/auth.json")).unwrap(), b"ours");
    assert_eq!(std::fs::read(d.path().join("Config/ssh/authorized_keys")).unwrap(), b"ours");
    assert!(!d.path().join("Config/visibility.txt").exists() && !d.path().join("Games/away").exists());
    assert_eq!(call(p, "DELETE", "/api/fs/card/Config/ssh", b"").0, 403);
    let body = br#"{"to":"Games/copies"}"#;
    assert_eq!(call(p, "PATCH", &format!("/api/fs/card/{day}/Saves/GBA"), body).0, 200);
    let body = br#"{"to":"Games/better"}"#;
    assert_eq!(call(p, "PATCH", "/api/fs/card/Games/bad", body).0, 200);
    server.stop();
}

/// A folder that comes while the move waits its turn is looked at like one that was there.
#[test]
fn a_folder_made_while_its_move_waits_does_not_go_either() {
    let (d, server) = start();
    let p = server.port();
    put(d.path(), "Games/GBA/Alpha.gba", b"a game");
    let one = slot::save_backup::exclusive();
    let moved = std::thread::spawn(move || {
        let body = br#"{"to":"Saves/RetroAchievements/abc"}"#;
        call(p, "PATCH", "/api/fs/card/Games/late", body).0
    });
    std::thread::sleep(Duration::from_millis(500));
    put(d.path(), "Games/late/auth.json", b"theirs");
    drop(one);
    assert_eq!(moved.join().unwrap(), 403);
    assert!(d.path().join("Games/late/auth.json").exists());
    assert!(!d.path().join("Saves").exists());
    server.stop();
}

/// A card answers to short names it does not list, `VISIBI~1.TXT`, for a folder too. Run with
/// TMPDIR on a vfat image, those are the card's own; elsewhere, links stand for them. A vfat takes
/// no link: there, a short name the card does not have fails the test.
#[cfg(unix)]
#[test]
fn a_reserved_file_is_known_by_its_other_name() {
    let (d, server) = start();
    let p = server.port();
    for (path, alias) in [
        ("Config/visibility.txt", "Config/VISIBI~1.TXT"),
        ("Config/slot.state", "Config/SLOT~1.STA"),
        ("Config/.wifi.conf.12.0.tmp", "Config/WIFICO~1.TMP"),
        ("Saves/RetroAchievements/abc/auth.json", "Saves/RetroAchievements/abc/AUTH~1.JSO"),
        ("Saves/RetroAchievements/abc/auth.json", "Saves/RETROA~1/abc/auth.json"),
        ("Saves/RetroAchievements/abc/auth.json", "Saves/RETROA~1/abc/AUTH~1.JSO"),
    ] {
        put(d.path(), path, b"ours");
        if alias.starts_with("Saves/RETROA~1") && !d.path().join("Saves/RETROA~1").exists() {
            std::os::unix::fs::symlink("RetroAchievements", d.path().join("Saves/RETROA~1")).unwrap();
        }
        if !d.path().join(alias).exists() {
            std::fs::hard_link(d.path().join(path), d.path().join(alias)).unwrap();
        }
        let (dir, name) = alias.rsplit_once('/').unwrap();
        for method in ["GET", "DELETE"] {
            assert_eq!(call(p, method, &format!("/api/fs/card/{alias}"), b"").0, 403, "{method} {alias}");
        }
        let away = br#"{"to":"Games/seen.txt"}"#;
        assert_eq!(call(p, "PATCH", &format!("/api/fs/card/{alias}"), away).0, 403, "{alias}");
        assert_eq!(upload(p, &format!("/api/fs/card/{dir}"), name, b"theirs").0, 403, "{alias}");
        assert_eq!(std::fs::read(d.path().join(path)).unwrap(), b"ours");
    }
    let (status, body) = call(p, "GET", "/api/fs/card/Saves/RETROA~1/abc", b"");
    assert_eq!(status, 200);
    assert!(!body.to_lowercase().contains("auth"), "{body}");
    // Where files can have two names, one that says nothing is known by the file it leads to.
    let plain = d.path().join("Config/plain.txt");
    if std::fs::hard_link(d.path().join("Config/visibility.txt"), plain).is_ok() {
        assert_eq!(call(p, "GET", "/api/fs/card/Config/plain.txt", b"").0, 403);
    }
    server.stop();
}

#[test]
fn delete_removes_the_file() {
    let (d, server) = start();
    let p = server.port();
    upload(p, "/api/bios", "gba_bios.bin", b"b");
    let (status, body) = call(p, "DELETE", "/api/bios/gba_bios.bin", b"");
    assert_eq!(status, 200);
    assert_eq!(body, "{\"ok\":true}");
    assert!(!d.path().join("BIOS/gba_bios.bin").exists());
    let (status, _) = call(p, "DELETE", "/api/bios/gba_bios.bin", b"");
    assert_eq!(status, 404);
    let (status, _) = call(p, "DELETE", "/api/bios", b"");
    assert_eq!(status, 400);
    server.stop();
}

#[test]
fn mkdir_and_volumes() {
    let (d, server) = start();
    let p = server.port();
    let (status, _) = call(p, "PUT", "/api/roms/New%20Folder", b"");
    assert_eq!(status, 201);
    assert!(d.path().join("Games/New Folder").is_dir());
    let (status, body) = call(p, "PUT", "/api/roms/New%20Folder", b"");
    assert_eq!(status, 200);
    assert!(body.contains("\"existed\":true"), "{body}");
    let (status, body) = call(p, "PUT", "/api/roms/Bad%20", b"");
    assert_eq!(status, 400);
    assert!(body.contains("Bad "), "{body}");
    let (status, body) = call(p, "GET", "/api/fs", b"");
    assert_eq!(status, 200);
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["volumes"][0]["id"], "card");
    assert!(json["volumes"][0]["totalBytes"].is_u64());
    assert!(json["volumes"][0]["freeBytes"].is_u64());
    let (status, _) = call(p, "POST", "/api/fs", b"");
    assert_eq!(status, 405);
    let (status, _) = call(p, "GET", "/api/fs/other", b"");
    assert_eq!(status, 404);
    server.stop();
}

#[test]
fn trailing_dot_and_space_aliases_are_refused() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("System")).unwrap();
    for name in [
        "System.", "cache..", "SYSTEM ", "System. ", "system", "Cache",
    ] {
        let err = resolve(d.path(), &s(&[name, "x"])).unwrap_err();
        assert_eq!(err.status, 403, "{name:?}");
    }
    let err = resolve(d.path(), &s(&["Games", "a."])).unwrap_err();
    assert_eq!(err.status, 400);
    let err = resolve(d.path(), &s(&["Games", "a.gba", "b "])).unwrap_err();
    assert_eq!(err.status, 400);
    let (d, server) = start();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    std::fs::write(d.path().join("Games").join("a.gba"), b"a").unwrap();
    let p = server.port();
    for to in ["System./x", "cache../x", "SYSTEM /x", "System. /x"] {
        let body = format!("{{\"to\":\"{to}\"}}");
        let (status, _) = call(p, "PATCH", "/api/fs/card/Games/a.gba", body.as_bytes());
        assert_eq!(status, 403, "{to}");
    }
    let (status, _) = call(p, "GET", "/api/fs/card/System./x", b"");
    assert_eq!(status, 403);
    assert!(d.path().join("Games").join("a.gba").exists());
    server.stop();
}

#[cfg(unix)]
#[test]
fn symlink_into_system_is_refused() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("System")).unwrap();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    std::os::unix::fs::symlink(d.path().join("System"), d.path().join("Games").join("sys"))
        .unwrap();
    let err = resolve(d.path(), &s(&["Games", "sys", "x"])).unwrap_err();
    assert_eq!(err.status, 403);
}

#[test]
fn upload_named_like_a_hidden_folder_is_refused() {
    let (d, server) = start();
    let p = server.port();
    for name in ["Cache", "system", "System."] {
        let (status, body) = upload(p, "/api/fs/card", name, b"x");
        assert!(status == 403 || status == 400, "{name} {status} {body}");
        assert!(!d.path().join(name).exists(), "{name}");
    }
    let (status, _) = upload(p, "/api/fs/card", "System", b"x");
    assert_eq!(status, 403);
    server.stop();
}

#[test]
fn case_only_rename_works() {
    let (d, server) = start();
    let p = server.port();
    upload(p, "/api/roms/GBA", "tetris.gb", b"t");
    let (status, body) = call(
        p,
        "PATCH",
        "/api/roms/GBA/tetris.gb",
        br#"{"to":"GBA/Tetris.gb"}"#,
    );
    assert_eq!(status, 200, "{body}");
    let names: Vec<String> = std::fs::read_dir(d.path().join("Games/GBA"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["Tetris.gb"]);
    upload(p, "/api/roms/GBA", "Other.gb", b"o");
    let (status, _) = call(
        p,
        "PATCH",
        "/api/roms/GBA/Other.gb",
        br#"{"to":"GBA/Tetris.gb"}"#,
    );
    assert_eq!(status, 409);
    server.stop();
}

#[test]
fn flat_file_rename_at_resource_top() {
    let (d, server) = start();
    let p = server.port();
    upload(p, "/api/bios", "a.bin", b"a");
    let (status, body) = call(p, "PATCH", "/api/bios/a.bin", br#"{"to":"b.bin"}"#);
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("BIOS/b.bin").exists());
    let (status, _) = call(p, "PATCH", "/api/bios/b.bin", br#"{"to":"sub/b.bin"}"#);
    assert_eq!(status, 403);
    server.stop();
}

#[test]
fn missing_paths_and_put_over_file() {
    let (d, server) = start();
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/roms", b"");
    assert_eq!(status, 200);
    assert!(body.contains("\"entries\":[]"), "{body}");
    std::fs::create_dir_all(d.path().join("Games")).unwrap();
    let (status, _) = call(p, "GET", "/api/roms/Nope", b"");
    assert_eq!(status, 404);
    upload(p, "/api/roms/GBA", "a.gb", b"a");
    let (status, _) = call(p, "PUT", "/api/roms/GBA/a.gb", b"");
    assert_eq!(status, 409);
    assert!(d.path().join("Games/GBA/a.gb").is_file());
    server.stop();
}

#[test]
fn rename_via_temp_changes_the_name() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("tetris.gb");
    let dst = d.path().join("Tetris.gb");
    std::fs::write(&src, b"t").unwrap();
    rename_via_temp(&src, &dst, &|a, b| std::fs::rename(a, b)).unwrap();
    let names: Vec<String> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["Tetris.gb"]);
    assert_eq!(std::fs::read(&dst).unwrap(), b"t");
}

#[test]
fn rename_via_temp_restores_the_original_when_the_second_step_fails() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("tetris.gb");
    let dst = d.path().join("Tetris.gb");
    std::fs::write(&src, b"t").unwrap();
    let calls = std::cell::Cell::new(0);
    let result = rename_via_temp(&src, &dst, &|a, b| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            Err(std::io::Error::other("injected"))
        } else {
            std::fs::rename(a, b)
        }
    });
    assert!(result.is_err());
    let names: Vec<String> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["tetris.gb"]);
    assert_eq!(std::fs::read(&src).unwrap(), b"t");
}

fn names_in(body: &str) -> Vec<String> {
    let json: serde_json::Value = serde_json::from_str(body).unwrap();
    json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn listing_hides_dotfiles() {
    let (d, server) = start();
    let dir = d.path().join("Games").join("GBA");
    std::fs::create_dir_all(dir.join(".Trashes")).unwrap();
    std::fs::write(dir.join(".DS_Store"), b"x").unwrap();
    std::fs::write(dir.join("._Tetris.gba"), b"x").unwrap();
    std::fs::write(dir.join("Tetris.gba"), b"x").unwrap();
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/roms/GBA", b"");
    assert_eq!(status, 200);
    assert_eq!(names_in(&body), vec!["Tetris.gba"]);
    let (status, body) = call(p, "GET", "/api/roms/GBA/._Tetris.gba", b"");
    assert_eq!((status, body.as_str()), (200, "x"));
    server.stop();
}

#[test]
fn recursive_listing_hides_dotfiles() {
    let (d, server) = start();
    let dir = d.path().join("Games");
    std::fs::create_dir_all(dir.join("GBA").join(".hidden")).unwrap();
    std::fs::write(dir.join("GBA").join(".hidden").join("inside.gba"), b"x").unwrap();
    std::fs::write(dir.join("GBA").join("._a.gba"), b"x").unwrap();
    std::fs::write(dir.join("GBA").join("a.gba"), b"x").unwrap();
    std::fs::write(dir.join(".DS_Store"), b"x").unwrap();
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/roms?recursive=true", b"");
    assert_eq!(status, 200);
    assert_eq!(names_in(&body), vec!["GBA/a.gba"]);
    server.stop();
}

#[test]
fn fs_root_hides_dot_folders() {
    let (d, server) = start();
    std::fs::create_dir(d.path().join(".Spotlight-V100")).unwrap();
    std::fs::create_dir(d.path().join(".Trashes")).unwrap();
    std::fs::write(d.path().join(".DS_Store"), b"x").unwrap();
    std::fs::create_dir(d.path().join("Games")).unwrap();
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/fs/card", b"");
    assert_eq!(status, 200);
    assert_eq!(names_in(&body), vec!["Games"]);
    let (status, _) = call(p, "DELETE", "/api/fs/card/.Trashes", b"");
    assert_eq!(status, 403);
    assert!(d.path().join(".Trashes").exists());
    server.stop();
}

#[test]
fn top_level_folders_cannot_be_renamed_or_moved() {
    let (d, server) = start();
    let p = server.port();
    std::fs::create_dir_all(d.path().join("Games/GBA")).unwrap();
    std::fs::create_dir_all(d.path().join("Saves")).unwrap();
    std::fs::write(d.path().join("loose.txt"), b"x").unwrap();
    let (status, _) = call(p, "PATCH", "/api/fs/card/Games", br#"{"to":"Roms"}"#);
    assert_eq!(status, 403);
    let (status, _) = call(p, "PATCH", "/api/fs/card/Games", br#"{"to":"Saves/Games"}"#);
    assert_eq!(status, 403);
    assert!(d.path().join("Games/GBA").is_dir());
    let (status, body) = call(
        p,
        "PATCH",
        "/api/fs/card/loose.txt",
        br#"{"to":"renamed.txt"}"#,
    );
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("renamed.txt").exists());
    let (status, body) = call(
        p,
        "PATCH",
        "/api/fs/card/Games/GBA",
        br#"{"to":"Games/Advance"}"#,
    );
    assert_eq!(status, 200, "{body}");
    assert!(d.path().join("Games/Advance").is_dir());
    server.stop();
}

#[test]
fn top_level_folders_cannot_be_deleted() {
    let (d, server) = start();
    let p = server.port();
    std::fs::create_dir_all(d.path().join("Games/GBA")).unwrap();
    std::fs::write(d.path().join("Games/GBA/a.gba"), b"rom").unwrap();
    std::fs::write(d.path().join("loose.txt"), b"x").unwrap();
    let (status, _) = call(p, "DELETE", "/api/fs/card/Games", b"");
    assert_eq!(status, 403);
    assert!(d.path().join("Games/GBA/a.gba").exists());
    let (status, _) = call(p, "DELETE", "/api/fs/card/Games/", b"");
    assert_eq!(status, 403);
    assert!(d.path().join("Games/GBA/a.gba").exists());
    let (status, _) = call(p, "DELETE", "/api/fs/card/loose.txt", b"");
    assert_eq!(status, 200);
    assert!(!d.path().join("loose.txt").exists());
    let (status, _) = call(p, "DELETE", "/api/fs/card/Games/GBA", b"");
    assert_eq!(status, 200);
    assert!(!d.path().join("Games/GBA").exists());
    server.stop();
}

/// A folder the card has but will not read, given back its rights when dropped so that the
/// temporary card can be cleaned up.
struct Unreadable(std::path::PathBuf);

impl Unreadable {
    fn new(dir: std::path::PathBuf) -> Unreadable {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kept.txt"), b"x").unwrap();
        let made = Unreadable(dir);
        Unreadable::rights(&made.0, false);
        assert!(made.0.is_dir(), "the folder must still be seen");
        made
    }

    /// Nothing is refused to root, which these tests are on the console.
    fn works(&self) -> bool {
        std::fs::read_dir(&self.0).is_err()
    }

    #[cfg(windows)]
    fn rights(dir: &Path, readable: bool) {
        let everyone = "*S-1-1-0";
        let mut icacls = std::process::Command::new("icacls");
        icacls.arg(dir);
        if readable {
            icacls.args(["/remove:d", everyone]);
        } else {
            icacls.args(["/deny", &format!("{everyone}:(RD)")]);
        }
        assert!(icacls.output().unwrap().status.success());
    }

    #[cfg(unix)]
    fn rights(dir: &Path, readable: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if readable { 0o755 } else { 0o000 };
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        Unreadable::rights(&self.0, true);
    }
}

#[test]
fn a_folder_the_card_cannot_read_is_refused_not_shown_empty() {
    let (dir, server) = start();
    let docs = Unreadable::new(dir.path().join("Docs/Old"));
    let bezels = Unreadable::new(dir.path().join("Bezels/GBA"));
    if !docs.works() || !bezels.works() {
        eprintln!("skipped: this user can read everything");
        return;
    }
    for target in [
        "/api/fs/card/Docs/Old",
        "/api/overlays/GBA",
        "/api/fs/card/Docs/Old?recursive=true",
        // One folder missing from it would be a list that looks whole.
        "/api/fs/card/Docs?recursive=true",
    ] {
        let (status, body) = call(server.port(), "GET", target, b"");
        assert_eq!(status, 500, "{target}: {body}");
        assert_eq!(body, r#"{"error":"card unavailable"}"#, "{target}");
    }
    let (status, body) = call(server.port(), "GET", "/api/fs/card/Docs", b"");
    assert_eq!(status, 200);
    assert_eq!(names_in(&body), ["Old"]);
}

#[test]
fn a_folder_of_the_card_not_made_yet_is_empty_not_refused() {
    let (_dir, server) = start();
    let (status, body) = call(server.port(), "GET", "/api/overlays", b"");
    assert_eq!(status, 200, "{body}");
    assert!(names_in(&body).is_empty());
}

/// Another writer looked, saw no save, and is about to put one: the move waits for it, then
/// finds the name taken.
#[test]
fn a_move_waits_for_a_save_being_written() {
    let (d, server) = start();
    let dir = d.path().join("Saves/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Old.sav"), b"moved").unwrap();
    let port = server.port();
    let writing = slot::save_backup::exclusive();
    let asked = std::thread::spawn(move || {
        let to = br#"{"to":"Saves/GBA/Alpha.sav"}"#;
        call(port, "PATCH", "/api/fs/card/Saves/GBA/Old.sav", to).0
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    let came = dir.join("Alpha.sav").exists();
    std::fs::write(dir.join("Alpha.sav"), b"written").unwrap();
    drop(writing);
    assert!(!came, "moved while another was writing");
    assert_eq!(asked.join().unwrap(), 409);
    assert_eq!(std::fs::read(dir.join("Alpha.sav")).unwrap(), b"written");
    assert_eq!(std::fs::read(dir.join("Old.sav")).unwrap(), b"moved");
    server.stop();
}


#[test]
fn gamebit_manages_collections_and_keeps_their_games() {
    let (d, server) = start();
    let root = d.path();
    let port = server.port();
    let write = |path: &str, body: &[u8]| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write("Collections/Soirée.TXT", b"gba/Aube\ngb/Rivage\n");
    write("Collections/Vacances.txt", b"gba/Aube\n");
    write("Games/GBA/Aube.gba", b"game");
    let (status, _) = send(port, b"GET /api/collections HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n", true);
    assert_eq!(status, 401);
    let (status, list) = call(port, "GET", "/api/collections", b"");
    assert_eq!(status, 200);
    let list: serde_json::Value = serde_json::from_str(&list).unwrap();
    assert_eq!(list["collections"][0]["name"], "Soirée");
    assert_eq!(list["collections"][0]["count"], 2);

    let old = "/api/collections/Soir%C3%A9e";
    let (status, detail) = call(port, "GET", old, b"");
    assert_eq!(status, 200);
    let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
    assert_eq!(detail["games"][0]["name"], "Aube");
    assert_eq!(detail["games"][1]["system"], "GB");
    assert_eq!(call(port, "PATCH", old, br#"{"name":"vacances"}"#).0, 409);
    assert_eq!(call(port, "PATCH", old, br#"{"name":"../out"}"#).0, 400);

    let cover = format!("{old}/cover");
    assert_eq!(call(port, "POST", &cover, b"not a PNG").0, 422);
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&[47, 126, 91]).unwrap();
    }
    let (status, result) = call(port, "POST", &cover, &png);
    assert_eq!(status, 200, "{result}");
    let result: serde_json::Value = serde_json::from_str(&result).unwrap();
    let file = result["cover"].as_str().unwrap();
    assert_eq!(std::fs::read(root.join("Wallpapers/Collections").join(file)).unwrap(), png);
    assert_eq!(call(port, "DELETE", &cover, b"").0, 200);
    assert_eq!(std::fs::read(root.join("Collections/Soirée.TXT")).unwrap(), b"gba/Aube\ngb/Rivage\n");
    let (status, _) = call(port, "POST", &cover, &png);
    assert_eq!(status, 200);
    let (status, renamed) = call(port, "PATCH", old, br#"{"name":"RPG du soir"}"#);
    assert_eq!(status, 200, "{renamed}");
    assert_eq!(call(port, "GET", old, b"").0, 404);
    let kept = std::fs::read(root.join("Collections/RPG du soir.txt")).unwrap();
    assert!(kept.starts_with(b"gba/Aube\ngb/Rivage\ncover="));
    assert_eq!(call(port, "DELETE", "/api/collections/RPG%20du%20soir", b"").0, 200);
    assert!(!root.join("Collections/RPG du soir.txt").exists());
    assert_eq!(std::fs::read(root.join("Games/GBA/Aube.gba")).unwrap(), b"game");
    let backup = root.join("Backups/collections");
    assert!(std::fs::read_dir(backup).unwrap().any(|day| {
        std::fs::read(day.unwrap().path().join("Collections/RPG du soir.txt")).is_ok_and(|copy| copy == kept)
    }));
    server.stop();
}

/// A cover the page replaced goes once nothing names it: not one another collection has, nor one
/// a deleted collection had, whose copy is in the backups.
#[test]
fn a_cover_replaced_goes_only_when_nothing_names_it() {
    let (d, server) = start();
    let (root, port) = (d.path(), server.port());
    let write = |path: &str, body: &[u8]| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(&[47, 126, 91]).unwrap();
    let there = |file: &str| root.join("Wallpapers/Collections").join(file).exists();
    let upload = |name: &str| {
        let (status, body) = call(port, "POST", &format!("/api/collections/{name}/cover"), &png);
        assert_eq!(status, 200, "{body}");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        body["cover"].as_str().unwrap().to_string()
    };
    let reset = |name: &str| assert_eq!(call(port, "DELETE", &format!("/api/collections/{name}/cover"), b"").0, 200);

    write("Collections/A.txt", b"gba/Aube\n");
    let first = upload("A");
    let second = upload("A");
    assert!(!there(&first) && there(&second), "replaced");
    reset("A");
    assert!(!there(&second), "taken off");

    let shared = upload("A");
    write("Collections/B.txt", format!("cover={shared}\n").as_bytes());
    reset("A");
    assert!(there(&shared), "B has it");
    assert_eq!(call(port, "DELETE", "/api/collections/B", b"").0, 200);
    assert!(there(&shared), "B was deleted, its copy names it");
    write("Collections/A.txt", format!("cover={shared}\n").as_bytes());
    reset("A");
    assert!(there(&shared), "still in the copy of B");

    // One the player put there, and one that a file that does not read may name.
    write("Wallpapers/Collections/Mine.png", &png);
    write("Collections/A.txt", b"cover=Mine.png\n");
    reset("A");
    assert!(there("Mine.png"));
    let wide = upload("A");
    write("Collections/W.txt", &format!("cover={wide}").encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    reset("A");
    assert!(there(&wide));
    server.stop();
}

#[test]
fn a_collection_renamed_loses_the_spaces_around_its_name() {
    let (d, server) = start();
    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    std::fs::write(d.path().join("Collections/Mix.txt"), "gba/Aube\n").unwrap();
    let (status, body) = call(server.port(), "PATCH", "/api/collections/Mix", br#"{"name":"  Soir "}"#);
    assert_eq!((status, body.contains(r#""Soir""#)), (200, true), "{body}");
    assert!(d.path().join("Collections/Soir.txt").exists());
    server.stop();
}

#[test]
fn the_themes_page_requires_the_gamebit_pin() {
    let (dir, server) = start();
    std::fs::create_dir(dir.path().join("Config")).unwrap();
    slot_store::write_slot_state(dir.path(), &slot_store::SlotState::default()).unwrap();
    let no_pin = b"GET /api/themes HTTP/1.1\r\nHost: x\r\n\r\n";
    assert_eq!(send(server.port(), no_pin, false).0, 401);
    assert_eq!(call(server.port(), "GET", "/api/themes", &[]).0, 200);
}
