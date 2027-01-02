use slot::server::{Server, UPLOADS_DIR};
use slot_store::{Core, Platform, StateRing};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

const AUTH: &str = "c2xvdDoxMjM0";

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn call_full(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, String, String) {
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {AUTH}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // The tests of this file wait for one another at the saves' lock.
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    s.write_all(&raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .map(|(h, b)| (h.to_string(), b.to_string()))
        .unwrap_or_default();
    (status, head, body)
}

fn call(port: u16, method: &str, target: &str, body: &[u8]) -> (u16, String) {
    let (status, _, body) = call_full(port, method, target, body);
    (status, body)
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

fn json(body: &str) -> serde_json::Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

fn library(root: &Path) {
    put(root, "Games/GBA/Alpha.gba", b"alpha-rom");
    put(root, "Games/GBA/Beta.gba", b"beta-rom");
    put(root, "Labels/GBA/Alpha.png", b"png-bytes");
    put(root, "Saves/GBA/Alpha.sav", b"save-bytes");
    put(root, "Guides/GBA/Alpha.txt", b"guide text");
}

#[test]
fn tags_are_the_four_platforms() {
    let (_d, server) = start();
    let (status, body) = call(server.port(), "GET", "/api/tags", b"");
    assert_eq!(status, 200, "{body}");
    let v = json(&body);
    let mut tags: Vec<String> = v["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    tags.sort();
    assert_eq!(tags, ["GB", "GBA", "GBAV", "GBC"]);
    server.stop();
}

#[test]
fn game_lists_with_label_url() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (status, body) = call(p, "GET", "/api/games/GBA", b"");
    assert_eq!(status, 200, "{body}");
    let v = json(&body);
    assert_eq!(v["platform"], "GBA");
    let games = v["games"].as_array().unwrap();
    assert_eq!(games.len(), 2);
    let alpha = &games[0];
    assert_eq!(alpha["id"], 0);
    assert_eq!(alpha["rom"], "Alpha.gba");
    assert_eq!(alpha["displayName"], "Alpha");
    assert_eq!(alpha["hasArt"], true);
    assert_eq!(alpha["savesCount"], 1);
    assert_eq!(alpha["guidesCount"], 1);
    assert_eq!(alpha["statesCount"], 0);
    assert_eq!(alpha["multiDisc"], false);
    assert!(alpha.get("artUrl").is_none());
    let (status, head, art) = call_full(p, "GET", "/api/games/GBA/0/art", b"");
    assert_eq!(status, 200);
    assert_eq!(art, "png-bytes");
    assert!(
        head.to_ascii_lowercase()
            .contains("cache-control: public, max-age=31536000, immutable"),
        "{head}"
    );
    let (status, body) = call(p, "GET", "/api/games/GBA/0", b"");
    assert_eq!(status, 200, "{body}");
    let detail = json(&body);
    assert_eq!(detail["size"], 9);
    assert_eq!(detail["platformDisplayName"], "Game Boy Advance");
    assert!(detail["modified"].as_u64().unwrap() > 0);
    server.stop();
}

#[test]
fn game_without_label_has_no_art() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (_, body) = call(p, "GET", "/api/games/GBA", b"");
    let beta = &json(&body)["games"][1];
    assert_eq!(beta["hasArt"], false);
    let (status, _) = call(p, "GET", "/api/games/GBA/1/art", b"");
    assert_eq!(status, 404);
    server.stop();
}

#[test]
fn rename_moves_save_label_and_guide() {
    let (d, server) = start();
    library(d.path());
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha");
    ring.write_resume(b"resume").unwrap();
    let p = server.port();
    let (status, body) = call(
        p,
        "POST",
        "/api/games/GBA/0/rename?name=Gamma.gba&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200, "{body}");
    let r = d.path();
    assert!(r.join("Games/GBA/Gamma.gba").exists());
    assert!(!r.join("Games/GBA/Alpha.gba").exists());
    assert_eq!(
        std::fs::read(r.join("Saves/GBA/Gamma.sav")).unwrap(),
        b"save-bytes"
    );
    assert_eq!(
        std::fs::read(r.join("Labels/GBA/Gamma.png")).unwrap(),
        b"png-bytes"
    );
    assert_eq!(
        std::fs::read(r.join("Guides/GBA/Gamma.txt")).unwrap(),
        b"guide text"
    );
    assert!(!r.join("Saves/GBA/Alpha.sav").exists());
    assert!(!r.join("Labels/GBA/Alpha.png").exists());
    assert!(!r.join("Guides/GBA/Alpha.txt").exists());
    let moved = StateRing::new(r, Platform::Gba, Core::Mgba, "Gamma");
    assert_eq!(moved.read_resume().unwrap().unwrap(), b"resume");
    server.stop();
}

#[test]
fn rename_refuses_bad_names_and_moves_nothing() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    for name in [
        "Gamma%20.gba",
        "Gamma.gba%20",
        "Gamma.",
        "..%2Fx.gba",
        "a%3Ab.gba",
        "",
        ".hidden.gba",
    ] {
        let (status, body) = call(
            p,
            "POST",
            &format!("/api/games/GBA/0/rename?name={name}&rom=Alpha.gba"),
            b"",
        );
        assert!(status == 400 || status == 403, "{name}: {status} {body}");
    }
    let r = d.path();
    assert!(r.join("Games/GBA/Alpha.gba").exists());
    assert!(r.join("Saves/GBA/Alpha.sav").exists());
    assert!(r.join("Labels/GBA/Alpha.png").exists());
    assert!(r.join("Guides/GBA/Alpha.txt").exists());
    let entries: Vec<_> = std::fs::read_dir(r.join("Games/GBA")).unwrap().collect();
    assert_eq!(entries.len(), 2);
    server.stop();
}

#[test]
fn rename_onto_an_existing_game_conflicts() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (status, _) = call(
        p,
        "POST",
        "/api/games/GBA/0/rename?name=Beta.gba&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 409);
    assert!(d.path().join("Games/GBA/Alpha.gba").exists());
    assert!(d.path().join("Saves/GBA/Alpha.sav").exists());
    server.stop();
}

#[test]
fn delete_without_purge_keeps_save_label_and_guide() {
    let (d, server) = start();
    library(d.path());
    let (status, _) = call(
        server.port(),
        "DELETE",
        "/api/games/GBA/0?rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200);
    let r = d.path();
    assert!(!r.join("Games/GBA/Alpha.gba").exists());
    assert!(r.join("Saves/GBA/Alpha.sav").exists());
    assert!(r.join("Labels/GBA/Alpha.png").exists());
    assert!(r.join("Guides/GBA/Alpha.txt").exists());
    server.stop();
}

#[test]
fn purge_removes_save_label_and_guide() {
    let (d, server) = start();
    library(d.path());
    StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha")
        .write_resume(b"r")
        .unwrap();
    let (status, _) = call(
        server.port(),
        "DELETE",
        "/api/games/GBA/0?purge=true&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200);
    let r = d.path();
    assert!(!r.join("Games/GBA/Alpha.gba").exists());
    assert!(!r.join("Saves/GBA/Alpha.sav").exists());
    assert!(!r.join("Labels/GBA/Alpha.png").exists());
    assert!(!r.join("Guides/GBA/Alpha.txt").exists());
    assert!(!r.join("States/GBA/mgba/Alpha").exists());
    assert!(r.join("Games/GBA/Beta.gba").exists());
    server.stop();
}

#[test]
fn save_upload_names_cores_with_a_resume_state() {
    let (d, server) = start();
    library(d.path());
    StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha")
        .write_resume(b"resume")
        .unwrap();
    let (status, body) = call(
        server.port(),
        "POST",
        "/api/games/GBA/0/saves?name=whatever.SAV&rom=Alpha.gba",
        b"new-save",
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        json(&body),
        serde_json::json!({ "ok": true, "resumeCores": ["mGBA"] })
    );
    assert_eq!(
        std::fs::read(d.path().join("Saves/GBA/Alpha.sav")).unwrap(),
        b"new-save"
    );
    server.stop();
}

#[test]
fn save_upload_with_no_resume_reports_none() {
    let (d, server) = start();
    library(d.path());
    let (status, body) = call(
        server.port(),
        "POST",
        "/api/games/GBA/1/saves?name=x.srm&rom=Beta.gba",
        b"fresh",
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        json(&body),
        serde_json::json!({ "ok": true, "resumeCores": [] })
    );
    assert_eq!(
        std::fs::read(d.path().join("Saves/GBA/Beta.srm")).unwrap(),
        b"fresh"
    );
    server.stop();
}

#[test]
fn resume_state_is_left_alone() {
    let (d, server) = start();
    library(d.path());
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha");
    ring.write_resume(b"resume-bytes").unwrap();
    call(
        server.port(),
        "POST",
        "/api/games/GBA/0/saves?name=a.sav&rom=Alpha.gba",
        b"new-save",
    );
    assert_eq!(ring.read_resume().unwrap().unwrap(), b"resume-bytes");
    server.stop();
}

#[test]
fn save_upload_with_a_bad_name_writes_nothing() {
    let (d, server) = start();
    library(d.path());
    for name in ["a%20.sav", "noext", "..%2Fa.sav"] {
        let (status, _) = call(
            server.port(),
            "POST",
            &format!("/api/games/GBA/0/saves?name={name}&rom=Alpha.gba"),
            b"x",
        );
        assert!(status == 400 || status == 403, "{name}: {status}");
    }
    assert_eq!(
        std::fs::read(d.path().join("Saves/GBA/Alpha.sav")).unwrap(),
        b"save-bytes"
    );
    server.stop();
}

#[test]
fn saves_list_download_and_delete() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (_, body) = call(p, "GET", "/api/games/GBA/0/saves", b"");
    let files = json(&body)["files"].clone();
    assert_eq!(files[0]["name"], "Alpha.sav");
    assert_eq!(files[0]["size"], 10);
    let (status, body) = call(p, "GET", "/api/games/GBA/0/saves?file=Alpha.sav", b"");
    assert_eq!((status, body.as_str()), (200, "save-bytes"));
    let (status, _) = call(p, "GET", "/api/games/GBA/1/saves?file=Alpha.sav", b"");
    assert_eq!(status, 404);
    let (status, _) = call(
        p,
        "DELETE",
        "/api/games/GBA/0/saves?file=Alpha.sav&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200);
    assert!(!d.path().join("Saves/GBA/Alpha.sav").exists());
    server.stop();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_default()
}

fn references(root: &Path) {
    put(root, "Config/favorites.txt", b"gba/Alpha\ngba/Beta\n");
    put(root, "Config/recents.txt", b"gba/Alpha\ngbc/Alpha\n");
    put(root, "Config/played.txt", b"90 5 gba/Alpha\n7 3 gbc/Alpha\n");
    put(root, "Config/added.txt", b"5 gba/Beta\n4 gba/Alpha\ngbc/Alpha\n");
    put(root, "Config/status.txt", b"hold gbc/Alpha\nplaying gba/Alpha\ntry gba/Beta\n");
    put(
        root,
        "Config/cart_shell.txt",
        b"Alpha = auto\nBeta = auto\n",
    );
    put(
        root,
        "Config/cart_form.txt",
        b"# mine\nGBA/Alpha = famicom\nNES/Alpha = nes\nGBA/Beta = famicom\n",
    );
    put(
        root,
        "Config/guides.txt",
        b"GBA/Alpha.txt = 3 4 1\nGBA/Beta.txt = 1 1 1\n",
    );
}

#[test]
fn rename_carries_favorites_recents_shell_and_guide_spot() {
    let (d, server) = start();
    library(d.path());
    references(d.path());
    let (status, body) = call(
        server.port(),
        "POST",
        "/api/games/GBA/0/rename?name=Gamma.gba&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200, "{body}");
    let r = d.path();
    assert_eq!(read(r, "Config/favorites.txt"), "gba/Gamma\ngba/Beta\n");
    assert_eq!(read(r, "Config/recents.txt"), "gba/Gamma\ngbc/Alpha\n");
    assert_eq!(read(r, "Config/played.txt"), "90 5 gba/Gamma\n7 3 gbc/Alpha\n");
    assert_eq!(read(r, "Config/added.txt"), "5 gba/Beta\n4 gba/Gamma\ngbc/Alpha\n");
    assert_eq!(read(r, "Config/status.txt"), "hold gbc/Alpha\nplaying gba/Gamma\ntry gba/Beta\n");
    let shell = read(r, "Config/cart_shell.txt");
    assert!(
        shell.contains("Gamma = auto") && shell.contains("Beta = auto") && !shell.contains("Alpha"),
        "{shell}"
    );
    let forms = read(r, "Config/cart_form.txt");
    assert!(
        forms.contains("GBA/Gamma = famicom") && forms.contains("NES/Alpha = nes") && !forms.contains("GBA/Alpha"),
        "{forms}"
    );
    let spots = read(r, "Config/guides.txt");
    assert!(
        spots.contains("GBA/Gamma.txt = 3 4 1")
            && spots.contains("GBA/Beta.txt")
            && !spots.contains("Alpha"),
        "{spots}"
    );
    server.stop();
}

#[test]
fn purge_removes_favorites_recents_shell_and_guide_spot() {
    let (d, server) = start();
    library(d.path());
    references(d.path());
    let (status, body) = call(
        server.port(),
        "DELETE",
        "/api/games/GBA/0?purge=true&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200, "{body}");
    let r = d.path();
    assert_eq!(read(r, "Config/favorites.txt"), "gba/Beta\n");
    assert_eq!(read(r, "Config/recents.txt"), "gbc/Alpha\n");
    assert_eq!(read(r, "Config/played.txt"), "7 3 gbc/Alpha\n");
    assert_eq!(read(r, "Config/added.txt"), "5 gba/Beta\ngbc/Alpha\n");
    assert_eq!(read(r, "Config/status.txt"), "hold gbc/Alpha\ntry gba/Beta\n");
    let shell = read(r, "Config/cart_shell.txt");
    assert!(
        shell.contains("Beta") && !shell.contains("Alpha"),
        "{shell}"
    );
    assert_eq!(read(r, "Config/cart_form.txt"), "# mine\nNES/Alpha = nes\nGBA/Beta = famicom\n");
    let spots = read(r, "Config/guides.txt");
    assert!(
        spots.contains("Beta") && !spots.contains("Alpha"),
        "{spots}"
    );
    server.stop();
}

#[test]
fn delete_without_purge_leaves_references() {
    let (d, server) = start();
    library(d.path());
    references(d.path());
    call(
        server.port(),
        "DELETE",
        "/api/games/GBA/0?rom=Alpha.gba",
        b"",
    );
    assert_eq!(
        read(d.path(), "Config/favorites.txt"),
        "gba/Alpha\ngba/Beta\n"
    );
    server.stop();
}

#[test]
fn purge_needs_the_rom_name_and_refuses_a_shifted_id() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (status, _) = call(p, "DELETE", "/api/games/GBA/0?purge=true", b"");
    assert_eq!(status, 400);
    let (status, _) = call(p, "DELETE", "/api/games/GBA/0?purge=true&rom=Beta.gba", b"");
    assert_eq!(status, 409);
    let (status, _) = call(p, "DELETE", "/api/games/GBA/0?rom=Beta.gba", b"");
    assert_eq!(status, 409);
    let r = d.path();
    assert!(r.join("Games/GBA/Alpha.gba").exists());
    assert!(r.join("Saves/GBA/Alpha.sav").exists());
    assert!(r.join("Labels/GBA/Alpha.png").exists());
    server.stop();
}

#[test]
fn ids_are_plain_digits_without_leading_zeros() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    for id in ["00", "01", "%2B1", "1x", "-1", "99"] {
        let (status, _) = call(p, "GET", &format!("/api/games/GBA/{id}"), b"");
        assert_eq!(status, 404, "{id}");
    }
    let (status, _) = call(p, "GET", "/api/games/GBA/0", b"");
    assert_eq!(status, 200);
    server.stop();
}

#[test]
fn save_upload_takes_only_sav_and_srm() {
    let (d, server) = start();
    library(d.path());
    for name in ["a.exe", "a.sh", "a.txt", "a.state"] {
        let (status, _) = call(
            server.port(),
            "POST",
            &format!("/api/games/GBA/0/saves?name={name}&rom=Alpha.gba"),
            b"x",
        );
        assert_eq!(status, 400, "{name}");
    }
    assert_eq!(
        std::fs::read_dir(d.path().join("Saves/GBA"))
            .unwrap()
            .count(),
        1
    );
    server.stop();
}

#[test]
fn guides_list_download_upload_and_delete() {
    let (d, server) = start();
    library(d.path());
    put(d.path(), "Config/guides.txt", b"GBA/Alpha.txt = 3 4 1\n");
    let p = server.port();
    let (_, body) = call(p, "GET", "/api/games/GBA/0/guides", b"");
    assert_eq!(json(&body)["files"][0]["name"], "Alpha.txt");
    let (status, body) = call(p, "GET", "/api/games/GBA/0/guides?file=Alpha.txt", b"");
    assert_eq!((status, body.as_str()), (200, "guide text"));
    let (_, body) = call(p, "GET", "/api/games/GBA/1/guides", b"");
    assert_eq!(json(&body)["files"].as_array().unwrap().len(), 0);
    let (status, _) = call(
        p,
        "POST",
        "/api/games/GBA/1/guides?name=whatever.txt&rom=Beta.gba",
        b"beta guide",
    );
    assert_eq!(status, 200);
    assert_eq!(read(d.path(), "Guides/GBA/Beta.txt"), "beta guide");
    let (status, _) = call(
        p,
        "POST",
        "/api/games/GBA/1/guides?name=x.pdf&rom=Beta.gba",
        b"nope",
    );
    assert_eq!(status, 400);
    let (status, _) = call(
        p,
        "DELETE",
        "/api/games/GBA/0/guides?file=Alpha.txt&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200);
    assert!(!d.path().join("Guides/GBA/Alpha.txt").exists());
    assert!(!read(d.path(), "Config/guides.txt").contains("Alpha"));
    server.stop();
}

#[test]
fn art_upload_caches_the_label_for_the_shelf() {
    let (d, server) = start();
    // A name of its own: a label sent under the same name by another test holds back the cache.
    put(d.path(), "Games/GBA/Shelved.gba", b"rom");
    let (status, _) = call(
        server.port(),
        "POST",
        "/api/games/GBA/0/art?name=cover.png&rom=Shelved.gba",
        b"\x89PNG\r\n\x1a\nrest",
    );
    assert_eq!(status, 200);
    assert!(d.path().join("Cache/Labels/GBA/Lanczos3/Shelved.lz4").exists());
    server.stop();
}

fn solid_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header().unwrap();
    let px: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    writer.write_image_data(&px).unwrap();
    drop(writer);
    out
}

#[test]
fn art_upload_over_a_label_learned_at_boot_shows_the_new_label() {
    let (d, server) = start();
    let root = d.path();
    put(root, "Games/GBA/Gamma.gba", b"gamma-rom");
    put(
        root,
        "Labels/GBA/Gamma.png",
        &solid_png(640, 330, [200, 10, 10]),
    );
    slot::label_cache::learn_stamps(root);
    let cart = slot_store::Cart {
        platform: Platform::Gba,
        stem: "Gamma".into(),
        rom: root.join("Games/GBA/Gamma.gba"),
        label: Some(root.join("Labels/GBA/Gamma.png")),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    assert_eq!(
        &slot::label_cache::label_art(root, &cart).unwrap()[..3],
        &[200, 10, 10]
    );
    let (status, _) = call(
        server.port(),
        "POST",
        "/api/games/GBA/0/art?name=new.png&rom=Gamma.gba",
        &solid_png(640, 330, [10, 10, 200]),
    );
    assert_eq!(status, 200);
    assert_eq!(
        &slot::label_cache::label_art(root, &cart).unwrap()[..3],
        &[10, 10, 200]
    );
    server.stop();
}

#[test]
fn art_upload_replaces_the_label_and_delete_removes_it() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let png = b"\x89PNG\r\n\x1a\nrest";
    let (status, _) = call(
        p,
        "POST",
        "/api/games/GBA/1/art?name=cover.jpg&rom=Beta.gba",
        png,
    );
    assert_eq!(status, 200);
    assert_eq!(
        std::fs::read(d.path().join("Labels/GBA/Beta.png")).unwrap(),
        png
    );
    let (status, _) = call(
        p,
        "POST",
        "/api/games/GBA/0/art?name=x.png&rom=Alpha.gba",
        b"not a png",
    );
    assert_eq!(status, 400);
    assert_eq!(
        std::fs::read(d.path().join("Labels/GBA/Alpha.png")).unwrap(),
        b"png-bytes"
    );
    let (status, _) = call(p, "DELETE", "/api/games/GBA/0/art?rom=Alpha.gba", b"");
    assert_eq!(status, 200);
    assert!(!d.path().join("Labels/GBA/Alpha.png").exists());
    // The page can put it back.
    let (status, body) = call(p, "GET", "/api/games/GBA/0/pictures?rom=Alpha.gba", b"");
    assert_eq!(status, 200, "{body}");
    let id = json(&body)["previous"][0]["id"].as_str().unwrap().to_string();
    let back = format!("/api/games/GBA/0/pictures?rom=Alpha.gba&use={id}");
    assert_eq!(call(p, "POST", &back, b"").0, 200);
    assert_eq!(std::fs::read(d.path().join("Labels/GBA/Alpha.png")).unwrap(), b"png-bytes");
    assert_eq!(call(p, "DELETE", "/api/games/GBA/0/art?rom=Alpha.gba", b"").0, 200);
    let (status, _) = call(p, "DELETE", "/api/games/GBA/0/art?rom=Alpha.gba", b"");
    assert_eq!(status, 404);
    server.stop();
}

#[test]
fn roms_list_and_download() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let (_, body) = call(p, "GET", "/api/games/GBA/0/roms", b"");
    let file = &json(&body)["files"][0];
    assert_eq!(file["name"], "Alpha.gba");
    assert_eq!(file["size"], 9);
    let (status, body) = call(p, "GET", "/api/games/GBA/0/rom?file=Alpha.gba", b"");
    assert_eq!((status, body.as_str()), (200, "alpha-rom"));
    let (status, _) = call(p, "GET", "/api/games/GBA/0/rom?file=Beta.gba", b"");
    assert_eq!(status, 404);
    server.stop();
}

fn resume_names(platform: Platform, tag: &str, file: &str) -> serde_json::Value {
    let (d, server) = start();
    put(d.path(), &format!("Games/{tag}/{file}"), b"rom");
    for core in Core::ALL {
        StateRing::new(d.path(), platform, core, "Alpha")
            .write_resume(b"r")
            .unwrap();
    }
    let (status, body) = call(
        server.port(),
        "POST",
        &format!("/api/games/{tag}/0/saves?name=a.sav&rom={file}"),
        b"x",
    );
    assert_eq!(status, 200, "{body}");
    server.stop();
    json(&body)["resumeCores"].clone()
}

#[test]
fn a_gb_game_lists_mgba_and_gambatte_only() {
    assert_eq!(
        resume_names(Platform::Gb, "GB", "Alpha.gb"),
        serde_json::json!(["mGBA", "Gambatte"])
    );
}

#[test]
fn a_gba_game_lists_mgba_and_gpsp_only() {
    assert_eq!(
        resume_names(Platform::Gba, "GBA", "Alpha.gba"),
        serde_json::json!(["mGBA", "gpSP"])
    );
}

fn collections(root: &Path) {
    put(root, "Collections/Puzzlers.txt", b"gba/Alpha\ngb/Beta\n");
    put(root, "Collections/Other.txt", b"gb/Beta\n");
    put(root, "Collections/order.txt", b"Puzzlers\nOther\n");
}

/// The other files of the folder are left as they are.
#[test]
fn collections_follow_a_rename_and_a_purge() {
    let (d, server) = start();
    library(d.path());
    collections(d.path());
    let (status, body) = call(
        server.port(),
        "POST",
        "/api/games/GBA/0/rename?name=Gamma.gba&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200, "{body}");
    server.stop();
    let (d2, server) = start();
    library(d2.path());
    collections(d2.path());
    let (status, body) = call(
        server.port(),
        "DELETE",
        "/api/games/GBA/0?purge=true&rom=Alpha.gba",
        b"",
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        read(d2.path(), "Collections/Puzzlers.txt"),
        "gb/Beta\n"
    );
    assert_eq!(
        read(d.path(), "Collections/Puzzlers.txt"),
        "gba/Gamma\ngb/Beta\n"
    );
    assert_eq!(read(d.path(), "Collections/Other.txt"), "gb/Beta\n");
    assert_eq!(read(d.path(), "Collections/order.txt"), "Puzzlers\nOther\n");
    server.stop();
}

#[cfg(not(feature = "nds"))]
#[test]
fn gamebit_does_not_serve_ds_games() {
    let (d, server) = start();
    put(d.path(), "Games/NDS/Mario Kart DS.nds", b"ds-rom");
    let (status, body) = call(server.port(), "GET", "/api/games/NDS", b"");
    assert_ne!(status, 200, "{body}");
    server.stop();
}

/// Starts an upload of 1000 bytes and leaves it halfway, once the console holds some of it.
fn stalled(root: &Path, port: u16, target: &str, start: &[u8]) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        s,
        "POST {target} HTTP/1.1\r\nAuthorization: Basic {AUTH}\r\nContent-Length: 1000\r\n\r\n"
    )
    .unwrap();
    s.write_all(start).unwrap();
    let begun = Instant::now();
    while names(root, UPLOADS_DIR).is_empty() && begun.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    s
}

fn names(root: &Path, folder: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join(folder)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_game_page_upload_is_received_away_from_the_users_files() {
    for (target, folder, old) in [
        ("saves?name=a.sav", "Saves/GBA", "Alpha.sav"),
        ("guides?name=a.txt", "Guides/GBA", "Alpha.txt"),
    ] {
        let (d, server) = start();
        library(d.path());
        let before = std::fs::read(d.path().join(folder).join(old)).unwrap();
        let target = format!("/api/games/GBA/0/{target}&rom=Alpha.gba");
        let s = stalled(d.path(), server.port(), &target, b"half");
        // A power cut here leaves only what the next start sweeps.
        assert_eq!(names(d.path(), folder), [old], "{target}");
        assert_eq!(names(d.path(), UPLOADS_DIR).len(), 1, "{target}");
        let begun = Instant::now();
        server.stop();
        assert!(begun.elapsed() < Duration::from_secs(3), "{target}");
        drop(s);
        assert_eq!(names(d.path(), folder), [old], "{target}");
        assert!(names(d.path(), UPLOADS_DIR).is_empty(), "{target}");
        let after = std::fs::read(d.path().join(folder).join(old)).unwrap();
        assert_eq!(after, before, "{target}");
    }
}

#[test]
fn a_game_page_upload_leaves_an_old_part_file_alone() {
    let (d, server) = start();
    library(d.path());
    put(d.path(), "Saves/GBA/Alpha.sav.part", b"not ours");
    let target = "/api/games/GBA/0/saves?name=a.sav&rom=Alpha.gba";
    assert_eq!(call(server.port(), "POST", target, b"new-save").0, 200);
    server.stop();
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), "new-save");
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav.part"), "not ours");
}

#[test]
fn a_game_page_upload_without_its_size_changes_nothing() {
    let (d, server) = start();
    library(d.path());
    for (target, file) in [
        ("saves?name=a.sav", "Saves/GBA/Alpha.sav"),
        ("guides?name=a.txt", "Guides/GBA/Alpha.txt"),
    ] {
        let before = read(d.path(), file);
        for length in ["", "Transfer-Encoding: chunked\r\n"] {
            let mut s = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(
                s,
                "POST /api/games/GBA/0/{target}&rom=Alpha.gba HTTP/1.1\r\nAuthorization: Basic {AUTH}\r\n{length}\r\n"
            )
            .unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            assert!(out.starts_with("HTTP/1.1 400"), "{target}: {out}");
            assert_eq!(read(d.path(), file), before, "{target}");
        }
    }
    server.stop();
}

/// Every file of the card with what it holds.
fn everything(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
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

const STAMP: &str = "2026-10-09_10-00-00";

/// One write of each kind, as the page asks for them about the game at place 0.
fn writes() -> Vec<(&'static str, String, &'static [u8])> {
    let png = b"\x89PNG\r\n\x1a\nnew";
    let mut out: Vec<(&str, &str, &[u8])> = vec![
        ("POST", "/rename?name=Gamma.gba", b""),
        ("POST", "/art?name=a.png", png),
        ("DELETE", "/art?", b""),
        ("POST", "/fetch-label?", b""),
        ("POST", "/saves?name=a.sav", b"new"),
        ("DELETE", "/saves?file=Alpha.sav", b""),
        ("POST", "/guides?name=a.txt", b"new"),
        ("DELETE", "/guides?file=Alpha.txt", b""),
        ("POST", "/about?new", b"new"),
        ("DELETE", "/about?", b""),
        ("DELETE", "/states/mgba/resume?", b""),
        ("DELETE", "?", b""),
        ("DELETE", "?purge=true", b""),
    ];
    let stamped = format!("/states/mgba/{STAMP}?");
    out.push(("DELETE", &stamped, b""));
    out.into_iter()
        .map(|(method, what, body)| (method, format!("/api/games/GBA/0{what}"), body))
        .collect()
}

fn with_states(root: &Path) {
    library(root);
    put(root, "States/GBA/mgba/Alpha/resume.state", b"resume");
    put(
        root,
        &format!("States/GBA/mgba/Alpha/{STAMP}.state"),
        b"state",
    );
}

#[test]
fn a_write_about_a_game_whose_place_was_taken_changes_nothing() {
    let (d, server) = start();
    with_states(d.path());
    let before = everything(d.path());
    // The page shows Aaa.gba, at place 0. It is gone since: Alpha.gba has that place.
    for (method, target, body) in writes() {
        let target = format!("{target}&rom=Aaa.gba");
        let (status, said) = call(server.port(), method, &target, body);
        assert_eq!(status, 409, "{method} {target}: {said}");
        assert_eq!(
            said, r#"{"error":"the game at that id has changed"}"#,
            "{method} {target}"
        );
        assert_eq!(everything(d.path()), before, "{method} {target}");
    }
    server.stop();
}

#[test]
fn a_write_that_does_not_name_its_game_is_refused() {
    let (d, server) = start();
    with_states(d.path());
    let before = everything(d.path());
    for (method, target, body) in writes() {
        let (status, said) = call(server.port(), method, &target, body);
        assert_eq!(status, 400, "{method} {target}: {said}");
        assert_eq!(
            said, r#"{"error":"rom param required"}"#,
            "{method} {target}"
        );
        assert_eq!(everything(d.path()), before, "{method} {target}");
    }
    server.stop();
}

#[test]
fn a_read_that_names_its_game_never_answers_for_another() {
    let (d, server) = start();
    with_states(d.path());
    let p = server.port();
    for what in [
        "",
        "/art",
        "/cart",
        "/roms",
        "/rom",
        "/saves",
        "/guides",
        "/states",
        "/states/mgba/resume",
    ] {
        let target = format!("/api/games/GBA/0{what}");
        let (status, _) = call(p, "GET", &format!("{target}?rom=Aaa.gba"), b"");
        assert_eq!(status, 409, "{target}");
        let (status, _) = call(p, "GET", &format!("{target}?rom=Alpha.gba"), b"");
        assert_eq!(status, 200, "{target}");
        let (status, _) = call(p, "GET", &target, b"");
        assert_eq!(status, 200, "{target}");
    }
    server.stop();
}

/// The last game of the list went: nothing is at its place any more.
#[test]
fn a_game_named_at_a_place_that_is_gone_has_changed() {
    let (d, server) = start();
    library(d.path());
    let p = server.port();
    let save = "/api/games/GBA/2/saves?name=a.sav&rom=Zeta.gba";
    assert_eq!(call(p, "POST", save, b"new").0, 409);
    assert_eq!(call(p, "GET", "/api/games/GBA/2?rom=Zeta.gba", b"").0, 409);
    assert_eq!(call(p, "GET", "/api/games/GBA/2", b"").0, 404);
    server.stop();
}

/// The page reads an answer only once its whole file is taken.
#[test]
fn a_big_save_for_a_game_whose_place_was_taken_still_gets_its_answer() {
    let (d, server) = start();
    library(d.path());
    let big = vec![7; 8 << 20];
    let target = "/api/games/GBA/0/saves?name=a.sav&rom=Aaa.gba";
    let (status, said) = call(server.port(), "POST", target, &big);
    assert_eq!(status, 409, "{said}");
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), "save-bytes");
    server.stop();
}

/// Another writer looked, saw no save, and is about to put one: the rename waits for it, then
/// finds the name taken and moves nothing.
#[test]
fn a_rename_waits_for_a_save_being_written() {
    let (d, server) = start();
    library(d.path());
    let port = server.port();
    let writing = slot::save_backup::exclusive();
    let asked = std::thread::spawn(move || {
        let target = "/api/games/GBA/0/rename?name=Delta&rom=Alpha.gba";
        call(port, "POST", target, b"").0
    });
    std::thread::sleep(Duration::from_millis(500));
    let came = d.path().join("Saves/GBA/Delta.sav").exists();
    put(d.path(), "Saves/GBA/Delta.sav", b"written");
    drop(writing);
    assert!(!came, "renamed while another was writing");
    assert_eq!(asked.join().unwrap(), 409);
    assert_eq!(read(d.path(), "Saves/GBA/Delta.sav"), "written");
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), "save-bytes");
    assert_eq!(read(d.path(), "Games/GBA/Alpha.gba"), "alpha-rom");
    server.stop();
}

/// The names were free when the rename looked: a save put at one of them before its turn came
/// must not be replaced. The many files make the moves last.
#[test]
fn a_save_written_during_a_rename_is_not_replaced() {
    let (d, server) = start();
    library(d.path());
    for i in 0..300 {
        put(d.path(), &format!("Saves/GBA/Alpha.a{i:03}"), b"more");
    }
    let port = server.port();
    let asked = std::thread::spawn(move || {
        let target = "/api/games/GBA/0/rename?name=Delta&rom=Alpha.gba";
        call(port, "POST", target, b"").0
    });
    let begun = Instant::now();
    while !d.path().join("Games/GBA/Delta.gba").exists() {
        assert!(begun.elapsed() < Duration::from_secs(5), "never renamed");
        std::thread::yield_now();
    }
    let wrote = {
        let _one = slot::save_backup::exclusive();
        let free = !d.path().join("Saves/GBA/Delta.sav").exists();
        if free {
            put(d.path(), "Saves/GBA/Delta.sav", b"written");
        }
        free
    };
    assert_eq!(asked.join().unwrap(), 200);
    let want = if wrote { "written" } else { "save-bytes" };
    assert_eq!(read(d.path(), "Saves/GBA/Delta.sav"), want);
    server.stop();
}

/// The first save, state and label of a game, written while the rename waits, follow it.
#[test]
fn a_rename_takes_along_what_was_written_while_it_waited() {
    let (d, server) = start();
    put(d.path(), "Games/GBA/Alpha.gba", b"alpha-rom");
    let port = server.port();
    let writing = slot::save_backup::exclusive();
    let asked = std::thread::spawn(move || {
        let target = "/api/games/GBA/0/rename?name=Delta&rom=Alpha.gba";
        call(port, "POST", target, b"").0
    });
    std::thread::sleep(Duration::from_millis(500));
    put(d.path(), "Saves/GBA/Alpha.sav", b"first");
    put(d.path(), "States/GBA/mgba/Alpha/one", b"state");
    put(d.path(), "Labels/GBA/alpha.PNG", b"label");
    drop(writing);
    assert_eq!(asked.join().unwrap(), 200);
    assert_eq!(read(d.path(), "Games/GBA/Delta.gba"), "alpha-rom");
    assert_eq!(read(d.path(), "Saves/GBA/Delta.sav"), "first");
    assert_eq!(read(d.path(), "States/GBA/mgba/Delta/one"), "state");
    assert_eq!(read(d.path(), "Labels/GBA/Delta.PNG"), "label");
    assert!(!d.path().join("Saves/GBA/Alpha.sav").exists());
    server.stop();
}

/// A bag adds favorites as soon as the rename lets it: neither the new ones nor the new name of
/// the game are lost. The many files leave it the time to ask.
#[test]
fn favorites_added_during_a_rename_are_not_lost() {
    let (d, server) = start();
    library(d.path());
    put(d.path(), "Config/favorites.txt", b"gba/Alpha\n");
    for i in 0..300 {
        put(d.path(), &format!("Saves/GBA/Alpha.a{i:03}"), b"more");
    }
    let port = server.port();
    let asked = std::thread::spawn(move || {
        let target = "/api/games/GBA/0/rename?name=Delta&rom=Alpha.gba";
        call(port, "POST", target, b"").0
    });
    let begun = Instant::now();
    while !d.path().join("Games/GBA/Delta.gba").exists() {
        assert!(begun.elapsed() < Duration::from_secs(5), "never renamed");
        std::thread::yield_now();
    }
    {
        let _one = slot::save_backup::exclusive();
        let list = read(d.path(), "Config/favorites.txt");
        std::thread::sleep(Duration::from_millis(200));
        let list = format!("{list}gba/Beta\n");
        put(d.path(), "Config/favorites.txt", list.as_bytes());
    }
    assert_eq!(asked.join().unwrap(), 200);
    assert_eq!(
        read(d.path(), "Config/favorites.txt"),
        "gba/Delta\ngba/Beta\n"
    );
    server.stop();
}

/// Every other writer waits for the rename: a very long list must not make it last. The answer is
/// given up on after five seconds.
#[test]
fn a_rename_with_a_very_long_list_is_soon_over() {
    let (d, server) = start();
    library(d.path());
    let others: String = (0..60_000).map(|i| format!("gba/Game {i:05}\n")).collect();
    let list = format!("gba/Beta\ngba/Alpha\n{others}gba/Delta\n");
    put(d.path(), "Config/favorites.txt", list.as_bytes());
    let target = "/api/games/GBA/0/rename?name=Delta&rom=Alpha.gba";
    let (status, body) = call(server.port(), "POST", target, b"");
    assert_eq!(status, 200, "not over in five seconds: {body}");
    let want = format!("gba/Beta\ngba/Delta\n{others}");
    assert!(
        read(d.path(), "Config/favorites.txt") == want,
        "the list is not in its order"
    );
    server.stop();
}

/// The same for the files kept by name, where one game may be written in very many ways: accents in
/// one letter or two, capitals or not. All go, one line takes their place, the others stay.
#[test]
fn a_rename_with_very_many_spellings_is_soon_over() {
    let (d, server) = start();
    let stem = format!("{}abcdefghijklmno", "\u{e9}".repeat(15));
    put(d.path(), &format!("Games/GBA/{stem}.gba"), b"rom");
    put(d.path(), &format!("Guides/GBA/{stem}.txt"), b"guide");
    let (mut shells, mut spots) = (String::new(), String::new());
    for i in 0..8_000 {
        let two = |bit: usize| i >> bit & 1 == 1;
        let accents: String = (0..15)
            .map(|b| if two(b) { "e\u{301}" } else { "\u{e9}" })
            .collect();
        let letters: String = ('a'..='o')
            .enumerate()
            .map(|(b, c)| if two(b) { c.to_ascii_uppercase() } else { c })
            .collect();
        shells += &format!("{accents}abcdefghijklmno = auto\n");
        spots += &format!("GBA/{}{letters}.txt = 3 4 1\n", "\u{e9}".repeat(15));
    }
    let shells = format!("# mine\r\nBeta = auto\r\n{shells}Gamma = auto");
    let spots = format!("GBA/Beta.txt = 1 2 1\n{spots}\nGBA/Gamma.txt = 5 6 1\n");
    put(d.path(), "Config/cart_shell.txt", shells.as_bytes());
    put(d.path(), "Config/guides.txt", spots.as_bytes());
    let rom = format!("{}abcdefghijklmno.gba", "%C3%A9".repeat(15));
    let target = format!("/api/games/GBA/0/rename?name=Delta&rom={rom}");
    let (status, body) = call(server.port(), "POST", &target, b"");
    assert_eq!(status, 200, "not over in five seconds: {body}");
    assert_eq!(
        read(d.path(), "Config/cart_shell.txt"),
        "# mine\nBeta = auto\nGamma = auto\nDelta = auto\n"
    );
    assert_eq!(
        read(d.path(), "Config/guides.txt"),
        "GBA/Beta.txt = 1 2 1\n\nGBA/Gamma.txt = 5 6 1\nGBA/Delta.txt = 3 4 1\n"
    );
    server.stop();
}

#[test]
fn a_game_from_romm_is_still_that_one_once_renamed_and_not_once_deleted() {
    use slot::romm::links::{load, note, Link};
    let (d, server) = start();
    library(d.path());
    let link = Link {
        rom_id: 7,
        size: 3,
        server: "s".into(),
        platform: Platform::Gba,
        stem: "Alpha".into(),
    };
    note(d.path(), link.clone()).unwrap();
    let p = server.port();
    let rename = "/api/games/GBA/0/rename?name=Gamma.gba&rom=Alpha.gba";
    let (status, body) = call(p, "POST", rename, b"");
    assert_eq!(status, 200, "{body}");
    let renamed = Link {
        stem: "Gamma".into(),
        ..link
    };
    assert_eq!(load(d.path()).unwrap(), [renamed]);
    // Its place in the list may have changed with its name.
    for at in 0..4 {
        let path = format!("/api/games/GBA/{at}?rom=Gamma.gba");
        if call(p, "DELETE", &path, b"").0 == 200 {
            break;
        }
    }
    assert!(!d.path().join("Games/GBA/Gamma.gba").exists());
    assert_eq!(load(d.path()).unwrap(), []);
}
