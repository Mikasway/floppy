//! Nothing the page puts on the card takes the place of a save or a state without a copy of it,
//! and the page can give any copy back.

use slot::server::{Server, UPLOADS_DIR};
use slot_store::{write_slot_state, Core, Platform, SlotState, StateRing};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SAVES: &str = "/api/games/GBA/0/saves?name=Alpha.sav&rom=Alpha.gba";
const COPIES: &str = "/api/games/GBA/0/copies";
const STATES: &str = "States/GBA/mgba/Alpha";
const STAMP: &str = "2026-10-01_10-00-00";

fn start() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "Games/GBA/Alpha.gba", b"rom");
    let server = Server::start(dir.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (dir, server)
}

fn ask(port: u16, pin: bool, method: &str, target: &str, body: &[u8]) -> (u16, serde_json::Value) {
    let auth = match pin {
        true => "Authorization: Basic c2xvdDoxMjM0\r\n",
        false => "",
    };
    let mut raw = format!(
        "{method} {target} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    raw.extend_from_slice(body);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(&raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok());
    let body = text.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    let body = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    (status.unwrap_or(0), body)
}

fn call(s: &Server, method: &str, target: &str, body: &[u8]) -> (u16, serde_json::Value) {
    ask(s.port(), true, method, target, body)
}

/// As the file browser sends one.
fn send(s: &Server, dir: &str, name: &str, body: &[u8]) -> (u16, serde_json::Value) {
    let size = body.len();
    let target = format!("/api/fs/card/{dir}?upload&name={name}&size={size}&offset=0&stamp={size}");
    call(s, "POST", &target, body)
}

fn send_form(s: &Server, dir: &str, name: &str, body: &[u8]) -> (u16, serde_json::Value) {
    let mut form = format!(
        "--xx\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\n"
    )
    .into_bytes();
    form.extend_from_slice(body);
    form.extend_from_slice(b"\r\n--xx--\r\n");
    let mut raw = format!(
        "POST /api/fs/card/{dir} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic c2xvdDoxMjM0\r\nContent-Type: multipart/form-data; boundary=xx\r\nContent-Length: {}\r\n\r\n",
        form.len()
    )
    .into_bytes();
    raw.extend_from_slice(&form);
    let mut c = TcpStream::connect(("127.0.0.1", s.port())).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    c.write_all(&raw).unwrap();
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    let status = out.split_whitespace().nth(1).and_then(|c| c.parse().ok());
    let body = out.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    let body = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    (status.unwrap_or(0), body)
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

fn read(root: &Path, rel: &str) -> Vec<u8> {
    std::fs::read(root.join(rel)).unwrap_or_default()
}

fn files(dir: PathBuf, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.path().is_dir() {
            true => files(e.path(), out),
            false => out.push(e.path()),
        }
    }
}

/// What every copy in `Backups` holds.
fn kept(root: &Path) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    files(root.join("Backups"), &mut all);
    let mut all: Vec<_> = all.iter().map(|p| std::fs::read(p).unwrap()).collect();
    all.sort();
    all
}

fn copies(s: &Server) -> Vec<serde_json::Value> {
    let (status, v) = call(s, "GET", COPIES, b"");
    assert_eq!(status, 200, "{v}");
    v["copies"].as_array().unwrap().clone()
}

fn enc(id: &str) -> String {
    id.bytes()
        .map(|b| match b.is_ascii_alphanumeric() {
            true => (b as char).to_string(),
            false => format!("%{b:02X}"),
        })
        .collect()
}

fn restore(s: &Server, id: &str) -> (u16, serde_json::Value) {
    call(
        s,
        "POST",
        &format!("{COPIES}?id={}&rom=Alpha.gba", enc(id)),
        b"",
    )
}

fn id_of(s: &Server, origin: &str, kind: &str) -> String {
    let all = copies(s);
    let it = all
        .iter()
        .find(|c| c["origin"] == origin && c["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} copy from {origin} in {all:?}"));
    it["id"].as_str().unwrap().to_owned()
}

fn play(root: &Path, stem: &str) {
    let seated = SlotState {
        cart: Some(stem.into()),
        cart_platform: Some(Platform::Gba),
        ..Default::default()
    };
    std::fs::create_dir_all(root.join("Config")).unwrap();
    write_slot_state(root, &seated).unwrap();
}

#[test]
fn a_save_the_page_replaces_is_kept_first() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"played for hours");
    assert_eq!(call(&s, "POST", SAVES, b"from the page").0, 200);
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"from the page");
    assert_eq!(kept(d.path()), vec![b"played for hours".to_vec()]);
}

#[test]
fn so_is_one_the_file_browser_replaces_either_way() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"one");
    assert_eq!(send(&s, "Saves/GBA", "Alpha.sav", b"two").0, 200);
    assert_eq!(kept(d.path()), vec![b"one".to_vec()]);
    assert_eq!(send_form(&s, "Saves/GBA", "Alpha.sav", b"three").0, 200);
    assert_eq!(kept(d.path()), vec![b"one".to_vec(), b"two".to_vec()]);
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"three");
}

#[test]
fn a_state_the_page_replaces_is_kept_first() {
    let (d, s) = start();
    put(d.path(), &format!("{STATES}/resume.state"), b"last night");
    put(d.path(), &format!("{STATES}/{STAMP}.state"), b"the boss");
    assert_eq!(send(&s, STATES, "resume.state", b"older").0, 200);
    let stamped = format!("{STAMP}.state");
    assert_eq!(send(&s, STATES, &stamped, b"other").0, 200);
    let both = vec![b"last night".to_vec(), b"the boss".to_vec()];
    assert_eq!(kept(d.path()), both);
}

#[test]
fn the_same_content_makes_no_copy_nor_does_a_first_save_or_another_file() {
    let (d, s) = start();
    assert_eq!(call(&s, "POST", SAVES, b"first").0, 200);
    assert_eq!(call(&s, "POST", SAVES, b"first").0, 200);
    put(d.path(), "Guides/GBA/Alpha.txt", b"a");
    assert_eq!(send(&s, "Guides/GBA", "Alpha.txt", b"b").0, 200);
    // A token of the player's account: the page leaves it alone, and no copy of it is made, that
    // a sign-out would leave behind.
    let account = "Saves/RetroAchievements/me";
    put(d.path(), &format!("{account}/auth.json"), b"secret");
    assert_eq!(send(&s, account, "auth.json", b"other").0, 403);
    assert_eq!(send_form(&s, account, "auth.json", b"other").0, 403);
    assert_eq!(read(d.path(), &format!("{account}/auth.json")), b"secret");
    assert!(!d.path().join("Backups").exists());
}

/// What a card that takes no copy does: the old save stays, and the page is told why.
#[test]
fn with_no_copy_the_page_replaces_nothing() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"played for hours");
    put(d.path(), "Backups", b"a file where the folder should be");
    let said = "the file on the card could not be copied first, nothing was replaced";
    for (status, v) in [
        call(&s, "POST", SAVES, b"new"),
        send(&s, "Saves/GBA", "Alpha.sav", b"new"),
        send_form(&s, "Saves/GBA", "Alpha.sav", b"new"),
    ] {
        assert_eq!((status, v["error"].as_str()), (500, Some(said)));
    }
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"played for hours");
    let mut left = Vec::new();
    files(d.path().join(UPLOADS_DIR), &mut left);
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn copies_from_the_page_stay_within_the_bounds() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"the good one");
    for n in 0..15u8 {
        assert_eq!(call(&s, "POST", SAVES, &[n + 1; 8]).0, 200);
    }
    let all = kept(d.path());
    // The ten newest, and the first of the day.
    assert_eq!(all.len(), 11);
    assert!(all.contains(&b"the good one".to_vec()));
}

/// Two pages send at once: whichever comes last, the other one is somewhere.
#[test]
fn saves_sent_at_once_are_all_somewhere() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", &[99; 8]);
    let port = s.port();
    let sent: Vec<_> = (0..6u8)
        .map(|n| std::thread::spawn(move || ask(port, true, "POST", SAVES, &[n; 8]).0))
        .collect();
    for one in sent {
        assert_eq!(one.join().unwrap(), 200);
    }
    let mut all = kept(d.path());
    all.push(read(d.path(), "Saves/GBA/Alpha.sav"));
    for n in [0, 1, 2, 3, 4, 5, 99] {
        assert!(all.contains(&vec![n; 8]), "{n} is nowhere");
    }
}

#[test]
fn a_copy_is_listed_with_its_date_size_and_origin() {
    let (d, s) = start();
    assert!(copies(&s).is_empty());
    put(d.path(), "Saves/GBA/Alpha.sav", b"played for hours");
    call(&s, "POST", SAVES, b"new");
    put(
        d.path(),
        "Backups/sync/2026-01-02/Saves/GBA/Alpha.sav",
        b"abc",
    );
    put(
        d.path(),
        "Backups/saves/2026-01-03/Saves/GBA/Alpha.sav",
        b"ab",
    );
    let late = "Backups/before-load/2026-01-04/Saves/GBA/Alpha.sav.1767484900";
    put(d.path(), late, b"a");
    // Another game's, a day that is none, and what is no save.
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alphabet.sav",
        b"no",
    );
    put(d.path(), "Backups/web/mine/Saves/GBA/Alpha.sav", b"no");
    let all = copies(&s);
    let of = |key: &str| -> Vec<String> {
        all.iter()
            .map(|c| c[key].to_string().trim_matches('"').to_owned())
            .collect()
    };
    assert_eq!(of("origin"), ["web", "load", "console", "sync"]);
    assert_eq!(of("size"), ["16", "1", "2", "3"]);
    assert_eq!(of("file"), ["Alpha.sav"; 4]);
    assert_eq!(of("kind"), ["save"; 4]);
    assert_eq!(all[1]["time"], 1_767_484_900u64);
}

#[test]
fn a_copy_given_back_is_the_save_again_and_that_can_be_undone() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"played for hours");
    call(&s, "POST", SAVES, b"a mistake");
    let (status, v) = restore(&s, &id_of(&s, "web", "save"));
    assert_eq!((status, &v["changed"]), (200, &true.into()), "{v}");
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"played for hours");
    let undo = id_of(&s, "restore", "save");
    assert_eq!(restore(&s, &undo).0, 200);
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"a mistake");
    // Already the save: nothing is written, nothing copied.
    let before = kept(d.path());
    let (status, v) = restore(&s, &undo);
    assert_eq!((status, &v["changed"]), (200, &false.into()));
    assert_eq!(kept(d.path()), before);
}

/// Back and forth between two saves must not push the third one out.
#[test]
fn going_back_and_forth_costs_no_other_copy() {
    let (d, s) = start();
    for one in [b"aaaa", b"bbbb"] {
        put(d.path(), "Backups/web/2026-01-02/Saves/GBA/Alpha.sav", one);
        put(d.path(), "Saves/GBA/Alpha.sav", b"zzzz");
        assert_eq!(restore(&s, &id_of(&s, "web", "save")).0, 200);
    }
    put(
        d.path(),
        "Backups/web/2026-01-03/Saves/GBA/Alpha.sav",
        b"cccc",
    );
    let two = ["2026-01-02", "2026-01-03"];
    for n in 0..30 {
        let id = format!("web/{}/Saves/GBA/Alpha.sav", two[n % 2]);
        assert_eq!(restore(&s, &id).0, 200);
    }
    assert!(kept(d.path()).contains(&b"zzzz".to_vec()));
}

/// The save from before a link: what was traded since is on both consoles.
#[test]
fn the_save_from_before_a_link_is_given_back_too() {
    let (d, s) = start();
    let sav = "Saves/GBA/Alpha.sav";
    put(d.path(), sav, b"traded");
    put(
        d.path(),
        &format!("Backups/link/2026-01-02/{sav}"),
        b"before",
    );
    assert_eq!(copies(&s)[0]["origin"], "link");
    let id = id_of(&s, "link", "save");
    play(d.path(), "Alpha");
    assert_eq!(restore(&s, &id).0, 409);
    play(d.path(), "Other");
    assert_eq!(restore(&s, &id).0, 200);
    assert_eq!(read(d.path(), sav), b"before");
    assert_eq!(restore(&s, &id_of(&s, "restore", "save")).0, 200);
    assert_eq!(read(d.path(), sav), b"traded");
    assert!(kept(d.path()).contains(&b"before".to_vec()));
}

#[test]
fn a_save_deleted_since_comes_back() {
    let (d, s) = start();
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    let (status, v) = restore(&s, &id_of(&s, "web", "save"));
    assert_eq!((status, &v["changed"]), (200, &true.into()));
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"old");
}

/// The game reads the `.sav`, and the `.srm` only without one.
#[test]
fn a_copy_given_back_takes_the_place_of_the_file_the_game_reads() {
    let read_by_game = |root: &Path| {
        slot::persist::read_sav(root, Platform::Gba, "Alpha")
            .unwrap()
            .unwrap()
    };
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(d.path(), "Saves/GBA/Alpha.srm", b"unread");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.srm",
        b"old",
    );
    assert_eq!(restore(&s, &id_of(&s, "web", "save")).0, 200);
    assert_eq!(read_by_game(d.path()), b"old");
    assert_eq!(restore(&s, &id_of(&s, "restore", "save")).0, 200);
    assert_eq!(read_by_game(d.path()), b"now");

    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.srm", b"now");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    assert_eq!(restore(&s, &id_of(&s, "web", "save")).0, 200);
    assert_eq!(read_by_game(d.path()), b"old");
    assert_eq!(restore(&s, &id_of(&s, "restore", "save")).0, 200);
    assert_eq!(read_by_game(d.path()), b"now");
}

/// The resume state would put the replaced save back at the next start.
#[test]
fn the_resume_state_does_not_undo_a_save_given_back() {
    let (d, s) = start();
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha");
    ring.write_resume(b"with the save inside").unwrap();
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    let (status, v) = restore(&s, &id_of(&s, "web", "save"));
    assert_eq!((status, &v["resumeCores"][0]), (200, &"mGBA".into()), "{v}");
    assert!(!ring.has_resume());
    // Kept as well, so that this too can be undone.
    let back = id_of(&s, "restore", "state");
    assert_eq!(restore(&s, &back).0, 200);
    assert_eq!(
        ring.read_resume().unwrap().unwrap(),
        b"with the save inside"
    );
}

#[test]
fn a_state_is_given_back_too() {
    let (d, s) = start();
    let path = format!("{STATES}/{STAMP}.state");
    put(d.path(), &path, b"the boss");
    send(&s, STATES, &format!("{STAMP}.state"), b"other");
    let all = copies(&s);
    assert_eq!(all[0]["core"], "mGBA");
    assert_eq!(all[0]["stamp"], STAMP);
    assert_eq!(restore(&s, all[0]["id"].as_str().unwrap()).0, 200);
    assert_eq!(read(d.path(), &path), b"the boss");
}

#[test]
fn nothing_is_given_back_under_a_running_game() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    let id = id_of(&s, "web", "save");
    play(d.path(), "Alpha");
    let (status, v) = restore(&s, &id);
    assert_eq!((status, &v["error"]), (409, &"the game is running".into()));
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"now");
    play(d.path(), "Another");
    assert_eq!(restore(&s, &id).0, 200);
}

#[test]
fn with_no_copy_of_the_current_save_nothing_is_given_back() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    put(
        d.path(),
        "Backups/restore",
        b"a file where the folder should be",
    );
    let (status, v) = restore(&s, &id_of(&s, "web", "save"));
    let said = "the file on the card could not be copied first, nothing was replaced";
    assert_eq!((status, v["error"].as_str()), (500, Some(said)));
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"now");
}

/// The write itself fails once the copy is made: the save and its resume state are both there.
/// The copy lands under a name the card has for another file: written, and never found again.
#[test]
fn with_a_copy_that_would_not_be_found_again_nothing_is_given_back() {
    let (d, s) = start();
    let sav = "Saves/GBA/Alpha.sav";
    put(d.path(), sav, b"now");
    put(d.path(), &format!("Backups/web/2026-01-02/{sav}"), b"before");
    // The clock went back since: the next copy is one second after this one.
    put(d.path(), &format!("Backups/restore/2030-01-01/{sav}.1893456100"), b"other");
    put(d.path(), &format!("{sav}.1893456101"), b"its own");
    let (status, _) = restore(&s, &id_of(&s, "web", "save"));
    assert_ne!(status, 200);
    assert_eq!(read(d.path(), sav), b"now");
}

#[test]
fn a_write_cut_short_leaves_the_save_its_resume_state_and_the_copy() {
    let (d, s) = start();
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Alpha");
    ring.write_resume(b"resume").unwrap();
    // A folder by the name of the save: nothing can take its place.
    std::fs::create_dir_all(d.path().join("Saves/GBA/Alpha.sav/x")).unwrap();
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    let (status, _) = restore(&s, &id_of(&s, "web", "save"));
    assert_eq!(status, 500);
    assert!(ring.has_resume());
    assert!(kept(d.path()).contains(&b"old".to_vec()));
}

#[test]
fn only_a_listed_copy_of_that_game_is_given_back() {
    let (d, s) = start();
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Beta.sav",
        b"beta",
    );
    put(
        d.path(),
        "Backups/web/2026-01-02/Saves/GBA/Alpha.sav",
        b"old",
    );
    put(d.path(), "System/secret.sav", b"secret");
    for id in [
        "",
        "web/2026-01-02/Saves/GBA/Beta.sav",
        "web/2026-01-02/Saves/GBA/../GBA/Alpha.sav",
        "../System/secret.sav",
        "web/../../System/secret.sav",
        "/etc/passwd",
        "C:/Windows/win.ini",
        "web\\2026-01-02\\Saves\\GBA\\Alpha.sav",
    ] {
        let (status, v) = restore(&s, id);
        assert_eq!(
            (status, &v["error"]),
            (404, &"copy not found".into()),
            "{id}"
        );
    }
    let (status, v) = call(&s, "POST", &format!("{COPIES}?rom=Alpha.gba"), b"");
    assert_eq!((status, &v["error"]), (400, &"id param required".into()));
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"now");
}

/// Asks for the copy with `rom` added to the request: the answer, once nothing is seen to move.
fn refused_with(rom: &str) -> (u16, serde_json::Value) {
    let (d, s) = start();
    let copy = "web/2026-01-02/Saves/GBA/Alpha.sav";
    put(d.path(), "Games/GBA/Beta.gba", b"rom");
    put(d.path(), "Saves/GBA/Alpha.sav", b"now");
    put(d.path(), "Saves/GBA/Beta.sav", b"beta");
    put(d.path(), &format!("Backups/{copy}"), b"old");
    let answer = call(&s, "POST", &format!("{COPIES}?id={}{rom}", enc(copy)), b"");
    assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), b"now");
    assert_eq!(read(d.path(), "Saves/GBA/Beta.sav"), b"beta");
    assert_eq!(kept(d.path()), vec![b"old".to_vec()]);
    answer
}

#[test]
fn nothing_is_given_back_without_the_name_of_the_game() {
    let (status, v) = refused_with("");
    assert_eq!((status, &v["error"]), (400, &"rom param required".into()));
}

/// The list moved since the page read it: that place is another game's now.
#[test]
fn nothing_is_given_back_when_the_place_is_another_game_s() {
    let (status, v) = refused_with("&rom=Beta.gba");
    let said = "the game at that id has changed";
    assert_eq!((status, &v["error"]), (409, &said.into()));
}

#[test]
fn the_pin_is_asked_and_no_copy_can_be_deleted_there() {
    let (d, s) = start();
    let copy = "web/2026-01-02/Saves/GBA/Alpha.sav";
    put(d.path(), &format!("Backups/{copy}"), b"old");
    let target = format!("{COPIES}?id={}&rom=Alpha.gba", enc(copy));
    assert_eq!(ask(s.port(), false, "GET", COPIES, b"").0, 401);
    assert_eq!(ask(s.port(), false, "POST", &target, b"").0, 401);
    for method in ["DELETE", "PUT", "PATCH"] {
        assert_eq!(call(&s, method, &target, b"").0, 405);
    }
    assert_eq!(kept(d.path()), vec![b"old".to_vec()]);
    assert!(!d.path().join("Saves/GBA/Alpha.sav").exists());
}

/// A link that leaves the card is neither listed nor followed.
#[cfg(unix)]
#[test]
fn a_link_out_of_the_card_is_not_followed() {
    let (d, s) = start();
    let out = tempfile::tempdir().unwrap();
    put(out.path(), "2026-01-02/Saves/GBA/Alpha.sav", b"outside");
    std::fs::create_dir_all(d.path().join("Backups")).unwrap();
    std::os::unix::fs::symlink(out.path(), d.path().join("Backups/web")).unwrap();
    assert!(copies(&s).is_empty());
    assert_eq!(restore(&s, "web/2026-01-02/Saves/GBA/Alpha.sav").0, 404);
}

/// Notes a choice waiting for the save at `path`, with the copy it is about.
fn waits(root: &Path, path: &str) {
    use slot::save_choice::{store, Aside, Choice};
    let copy = format!("Backups/sync/2026-12-25/{path}");
    std::fs::create_dir_all(root.join(&copy).parent().unwrap()).unwrap();
    std::fs::write(root.join(&copy), b"from here").unwrap();
    let mut all = store::load(root);
    all.push(Choice {
        game: path.to_string(),
        from: "bbbb0002".to_string(),
        files: vec![Aside {
            path: path.to_string(),
            copy,
        }],
        ..Choice::default()
    });
    store::save(root, &all).unwrap();
}

fn waiting(root: &Path) -> Vec<String> {
    let all = slot::save_choice::store::load(root);
    all.into_iter().map(|c| c.game).collect()
}

#[test]
fn a_save_sent_or_given_back_answers_the_choice_of_its_game_only() {
    let (d, s) = start();
    let (alpha, beta) = ("Saves/GBA/Alpha.sav", "Saves/GBA/Beta.sav");
    put(d.path(), alpha, b"in place");
    put(d.path(), beta, b"in place");
    waits(d.path(), alpha);
    waits(d.path(), beta);
    assert_eq!(send(&s, "Saves/GBA", "Alpha.sav", b"sent").0, 200);
    assert_eq!(waiting(d.path()), [beta]);
    waits(d.path(), alpha);
    let (status, done) = restore(&s, &id_of(&s, "sync", "save"));
    assert_eq!(status, 200, "{done}");
    assert_eq!(read(d.path(), alpha), b"from here");
    assert_eq!(waiting(d.path()), [beta]);
    // A save the card did not have, under the other name of the same one.
    std::fs::remove_file(d.path().join(beta)).unwrap();
    assert_eq!(send(&s, "Saves/GBA", "Beta.srm", b"sent").0, 200);
    assert!(waiting(d.path()).is_empty());
}
