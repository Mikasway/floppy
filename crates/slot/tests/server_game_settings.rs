//! What is kept under a game's name follows it when the page renames, moves or deletes it.

mod common;

use slot_store::{Platform, Visibility};
use slot::server::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

const RENAME: (&str, &str) = ("POST", "/api/games/GBA/0/rename?name=Zeta&rom=Alpha.gba");
const PURGE: (&str, &str) = ("DELETE", "/api/games/GBA/0?purge=true&rom=Alpha.gba");
const MOVE: (&str, &str) = ("PATCH", "/api/roms/GBA/Alpha.gba");
const TO_ZETA: &str = r#"{"to":"GBA/Zeta.gba"}"#;
const SHOT: &str = "2026-01-02-03-04-05-678.png";
const HIDDEN: &str = "Config/visibility.txt";
const SCREEN: &str = "Config/game_screen.json";
const CORE: &str = "Config/selected_core.txt";
const PICTURE: &str = "Config/video_mode.txt";

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_default()
}

fn start() -> (tempfile::TempDir, Server) {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "Games/GBA/Alpha.gba", b"alpha-rom");
    put(d.path(), "Games/GBA/Beta.gba", b"beta-rom");
    let server = Server::start(d.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    (d, server)
}

fn call(port: u16, ask: (&str, &str), body: &str) -> u16 {
    answer(port, ask, body).split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0)
}

fn answer(port: u16, (method, target): (&str, &str), body: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let auth = "Authorization: Basic c2xvdDoxMjM0";
    let size = body.len();
    write!(s, "{method} {target} HTTP/1.1\r\nHost: x\r\n{auth}\r\nContent-Length: {size}\r\n\r\n{body}").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

/// The page does `ask` on a card that holds `file`: what is at `then` afterwards.
fn after(file: &str, ask: (&str, &str), then: &str) -> String {
    let (d, server) = start();
    put(d.path(), file, b"kept");
    assert_eq!(call(server.port(), ask, ""), 200);
    server.stop();
    read(d.path(), then)
}

#[test]
fn a_renamed_game_keeps_its_cheats() {
    assert_eq!(after("Cheats/GBA/Alpha.cht", RENAME, "Cheats/GBA/Zeta.cht"), "kept");
}

#[test]
fn a_renamed_game_keeps_its_notes() {
    assert_eq!(after("Notes/GBA/Alpha.txt", RENAME, "Notes/GBA/Zeta.txt"), "kept");
    assert_eq!(after("Notes/GBA/ALPHA.TXT", RENAME, "Notes/GBA/Zeta.txt"), "kept");
}

#[test]
fn a_renamed_game_keeps_its_screenshots() {
    let (from, to) = (format!("Screenshots/GBA/Alpha/{SHOT}"), format!("Screenshots/GBA/Zeta/{SHOT}"));
    assert_eq!(after(&from, RENAME, &to), "kept");
}

/// The folder beside the guide's text, whatever its case.
#[test]
fn a_renamed_game_keeps_its_booklet() {
    let to = "Guides/GBA/Zeta/1.png";
    assert_eq!(after("Guides/GBA/Alpha/1.png", RENAME, to), "kept");
    assert_eq!(after("Guides/GBA/ALPHA/1.png", RENAME, to), "kept");
}

/// Every side, whatever its kind and its case.
#[test]
fn a_renamed_game_keeps_its_box() {
    for side in ["front.jpg", "back.png", "spine.webp", "back.jpeg"] {
        let to = format!("Boxes/GBA/Zeta.{side}");
        assert_eq!(after(&format!("Boxes/GBA/Alpha.{side}"), RENAME, &to), "kept", "{side}");
    }
    assert_eq!(after("Boxes/GBA/ALPHA.Front.JPG", RENAME, "Boxes/GBA/Zeta.front.jpg"), "kept");
    // The box of a game whose name only starts the same stays its own.
    let other = "Boxes/GBA/Alpha 2.front.jpg";
    assert_eq!(after(other, RENAME, other), "kept");
}

#[test]
fn a_renamed_game_keeps_its_previews_and_a_purged_one_leaves_none() {
    for picture in ["title.png", "game.jpg", "game4.webp"] {
        let from = format!("Previews/GBA/Alpha.{picture}");
        assert_eq!(after(&from, RENAME, &format!("Previews/GBA/Zeta.{picture}")), "kept", "{picture}");
        assert_eq!(after(&from, PURGE, &from), "", "{picture}");
    }
}

#[test]
fn a_renamed_game_keeps_its_card_photo() {
    assert_eq!(after("Labels/GBA/Alpha.card.png", RENAME, "Labels/GBA/Zeta.card.png"), "kept");
}

#[test]
fn a_purged_game_leaves_no_cheats() {
    assert_eq!(after("Cheats/GBA/Alpha.cht", PURGE, "Cheats/GBA/Alpha.cht"), "");
}

#[test]
fn a_purged_game_leaves_no_notes() {
    assert_eq!(after("Notes/GBA/Alpha.txt", PURGE, "Notes/GBA/Alpha.txt"), "");
}

#[test]
fn a_purged_game_leaves_no_box() {
    for file in ["Boxes/GBA/Alpha.front.jpg", "Boxes/GBA/Alpha.back.png", "Boxes/GBA/Alpha.spine.webp"] {
        assert_eq!(after(file, PURGE, file), "");
    }
}

/// Without "purge", a deleted game leaves its box like the rest.
#[test]
fn a_game_deleted_alone_leaves_its_box() {
    let file = "Boxes/GBA/Alpha.front.jpg";
    let ask = PURGE.1.replace("purge=true", "purge=false");
    assert_eq!(after(file, (PURGE.0, &ask), file), "kept");
}

#[test]
fn a_purged_game_leaves_no_card_photo() {
    assert_eq!(after("Labels/GBA/Alpha.card.png", PURGE, "Labels/GBA/Alpha.card.png"), "");
}

/// A game deleted long ago left its line: the one that takes its name does not take that.
#[test]
fn a_renamed_game_does_not_take_what_an_old_one_left_under_its_new_name() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Zeta\n");
    assert_eq!(call(server.port(), RENAME, ""), 200);
    server.stop();
    let seen = Visibility::load(d.path());
    assert!(!seen.game_hidden(Platform::Gba, "Zeta"));
}

/// The picture is kept by name alone: the game of that name on another console keeps its own.
#[test]
fn a_renamed_game_takes_its_picture_and_leaves_the_other_consoles() {
    let (d, server) = start();
    put(d.path(), "Games/SNES/Alpha.sfc", b"other");
    put(d.path(), PICTURE, b"Alpha = stretch\n");
    assert_eq!(call(server.port(), RENAME, ""), 200);
    server.stop();
    let text = read(d.path(), PICTURE);
    assert!(text.contains("Zeta = stretch") && text.contains("Alpha = stretch"), "{text}");
}

/// A game renamed among the files keeps its place in the lists, its shell and its gift paper.
#[test]
fn a_moved_game_keeps_its_place_in_the_lists() {
    for (file, old, new) in [
        ("Config/favorites.txt", "gba/Alpha\n", "gba/Zeta\n"),
        ("Config/finished.txt", "gba/Alpha\n", "gba/Zeta\n"),
        ("Config/recents.txt", "gba/Alpha\n", "gba/Zeta\n"),
        ("Config/cart_shell.txt", "Alpha = auto\n", "Zeta = auto\n"),
        ("Config/romm_gifts.txt", "GBA/Alpha\n", "GBA/Zeta\n"),
    ] {
        let (d, server) = start();
        put(d.path(), file, old.as_bytes());
        assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
        server.stop();
        assert_eq!(read(d.path(), file), new, "{file}");
    }
}

/// At boot, a name with a space before its extension is put right: the same rename.
#[test]
fn a_hidden_game_whose_name_is_put_right_at_boot_stays_hidden() {
    let d = common::tmp_root_with_gb_carts(&[]);
    common::write_gb_cart(&d, "Mario ", "SML");
    put(d.path(), HIDDEN, b"game=gb/Mario \n");
    let a = slot::app::App::boot(d.path());
    assert!(d.path().join("Games/GB/Mario.gb").is_file());
    assert_eq!(a.carts().count(), 0, "a hidden game shows");
}

/// What shows as files among the files is moved by hand there: only the game's own file moves.
fn stays(file: &str) {
    let (d, server) = start();
    put(d.path(), file, b"kept");
    assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
    server.stop();
    assert!(d.path().join("Games/GBA/Zeta.gba").is_file());
    assert_eq!(read(d.path(), file), "kept");
}

#[test]
fn a_moved_game_leaves_its_cheats() {
    stays("Cheats/GBA/Alpha.cht");
}

#[test]
fn a_moved_game_leaves_its_card_photo() {
    stays("Labels/GBA/Alpha.card.png");
}

#[test]
fn a_moved_game_leaves_its_screenshots() {
    stays(&format!("Screenshots/GBA/Alpha/{SHOT}"));
}

#[test]
fn a_purged_game_leaves_the_players_screenshots() {
    let shot = format!("Screenshots/GBA/Alpha/{SHOT}");
    assert_eq!(after(&shot, PURGE, &shot), "kept");
}

/// To another console, a hidden game stays hidden; what was set for the first one means nothing.
#[test]
fn a_game_moved_to_another_console_stays_hidden_and_takes_nothing_else() {
    let (d, server) = start();
    let screen = r#"{"GBA":{"Alpha":["dot",""]}}"#;
    put(d.path(), HIDDEN, b"game=gba/Alpha\n");
    put(d.path(), SCREEN, screen.as_bytes());
    put(d.path(), CORE, b"GBA/Alpha = gpsp\n");
    put(d.path(), "Config/favorites.txt", b"gba/Alpha\n");
    let ask = ("PATCH", "/api/fs/card/Games/GBA/Alpha.gba");
    assert_eq!(call(server.port(), ask, r#"{"to":"Games/GBC/Zeta.gbc"}"#), 200);
    server.stop();
    assert_eq!(read(d.path(), HIDDEN), "game=gbc/Zeta\n");
    assert_eq!(read(d.path(), SCREEN), screen);
    assert_eq!(read(d.path(), CORE), "GBA/Alpha = gpsp\n");
    assert_eq!(read(d.path(), "Config/favorites.txt"), "gba/Alpha\n");
}

/// The page may ask with other capitals than the card's: it is the same file there.
#[cfg(windows)]
#[test]
fn a_hidden_game_moved_under_other_capitals_stays_hidden() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Alpha\n");
    let ask = ("PATCH", "/api/roms/gba/alpha.GBA");
    assert_eq!(call(server.port(), ask, r#"{"to":"gba/Zeta.gba"}"#), 200);
    server.stop();
    assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n");
}

/// Two files of one name are one line in the settings: the one that stays keeps them too.
#[test]
fn a_game_moved_away_from_another_of_its_name_leaves_it_the_settings() {
    let (d, server) = start();
    put(d.path(), "Games/GBA/Alpha.zip", b"zip");
    put(d.path(), HIDDEN, b"game=gba/Alpha\n");
    put(d.path(), CORE, b"GBA/Alpha = gpsp\n");
    put(d.path(), "Config/favorites.txt", b"gba/Alpha\n");
    assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
    server.stop();
    let seen = Visibility::load(d.path());
    assert!(seen.game_hidden(Platform::Gba, "Alpha") && seen.game_hidden(Platform::Gba, "Zeta"));
    assert_eq!(read(d.path(), CORE), "GBA/Alpha = gpsp\nGBA/Zeta = gpsp\n");
    assert_eq!(read(d.path(), "Config/favorites.txt"), "gba/Alpha\n");
}

/// It takes the name of a hidden game that is there under another extension: that one stays so.
#[test]
fn a_game_renamed_beside_a_hidden_one_does_not_show_it() {
    let (d, server) = start();
    put(d.path(), "Games/GBA/Zeta.zip", b"zip");
    put(d.path(), HIDDEN, b"game=gba/Zeta\n");
    assert_eq!(call(server.port(), RENAME, ""), 200);
    server.stop();
    assert!(Visibility::load(d.path()).game_hidden(Platform::Gba, "Zeta"));
}

/// The lines from before the console was in them.
#[test]
fn a_renamed_game_takes_an_old_line_of_its_core() {
    for (other, want) in [(false, "GBA/Zeta = gpsp\n"), (true, "Alpha = gpsp\nGBA/Zeta = gpsp\n")] {
        let (d, server) = start();
        if other {
            put(d.path(), "Games/SNES/Alpha.sfc", b"other");
        }
        put(d.path(), CORE, b"Alpha = gpsp\n");
        assert_eq!(call(server.port(), RENAME, ""), 200);
        server.stop();
        assert_eq!(read(d.path(), CORE), want);
    }
}

#[test]
fn a_purged_game_leaves_the_picture_of_another_consoles() {
    let (d, server) = start();
    put(d.path(), "Games/SNES/Alpha.sfc", b"other");
    put(d.path(), PICTURE, b"Alpha = stretch\n");
    assert_eq!(call(server.port(), PURGE, ""), 200);
    server.stop();
    assert_eq!(read(d.path(), PICTURE), "Alpha = stretch\n");
}

/// A rename that would write over what is there already is refused, and moves nothing.
fn refused_over(from: &str, there: &str) {
    let (d, server) = start();
    put(d.path(), from, b"mine");
    put(d.path(), there, b"other");
    assert_eq!(call(server.port(), RENAME, ""), 409);
    server.stop();
    assert!(d.path().join("Games/GBA/Alpha.gba").is_file());
    assert_eq!(read(d.path(), from), "mine");
    assert_eq!(read(d.path(), there), "other");
}

#[test]
fn a_rename_is_refused_over_other_cheats() {
    refused_over("Cheats/GBA/Alpha.cht", "Cheats/GBA/Zeta.cht");
}

#[test]
fn a_rename_is_refused_over_other_notes() {
    refused_over("Notes/GBA/Alpha.txt", "Notes/GBA/Zeta.txt");
}

#[test]
fn a_rename_is_refused_over_another_box() {
    refused_over("Boxes/GBA/Alpha.back.png", "Boxes/GBA/Zeta.back.png");
}

#[test]
fn a_rename_is_refused_over_another_card_photo() {
    refused_over("Labels/GBA/Alpha.card.png", "Labels/GBA/Zeta.card.png");
}

#[test]
fn a_rename_is_refused_over_other_screenshots() {
    refused_over(&format!("Screenshots/GBA/Alpha/{SHOT}"), &format!("Screenshots/GBA/Zeta/{SHOT}"));
}

#[test]
fn a_rename_is_refused_over_another_booklet() {
    refused_over("Guides/GBA/Alpha/1.png", "Guides/GBA/Zeta/1.png");
}

/// An empty folder is no booklet: it neither moves nor stops a rename.
#[test]
fn an_empty_folder_of_a_booklet_does_not_count() {
    let (from, to) = ("Guides/GBA/Alpha/1.png", "Guides/GBA/Zeta/1.png");
    for (full, empty) in [(from, "Guides/GBA/Zeta"), (to, "Guides/GBA/Alpha")] {
        let (d, server) = start();
        put(d.path(), full, b"page");
        std::fs::create_dir_all(d.path().join(empty)).unwrap();
        assert_eq!(call(server.port(), RENAME, ""), 200, "{empty} is empty");
        server.stop();
        assert_eq!(read(d.path(), to), "page");
    }
}

/// Its patches are found by its name: renamed, it would lose the cartridges they make.
#[test]
fn a_game_that_has_patches_is_not_renamed() {
    for (file, status) in [
        ("Patches/GBA/Alpha/FR.bps", 409),
        ("Patches/GBA/ALPHA/FR.ips", 409),
        ("Patches/GBA/Alpha/readme.txt", 200),
        ("Patches/GBA/Beta/FR.bps", 200),
        ("Patches/GBC/Alpha/FR.bps", 200),
    ] {
        let (d, server) = start();
        put(d.path(), file, b"patch");
        put(d.path(), "Saves/GBA/Alpha.sav", b"save");
        let said = answer(server.port(), RENAME, "");
        server.stop();
        assert!(said.starts_with(&format!("HTTP/1.1 {status}")), "{file}: {said}");
        assert_eq!(said.contains("this game has patches, it was not renamed"), status == 409);
        let name = if status == 409 { "Alpha" } else { "Zeta" };
        assert_eq!(read(d.path(), &format!("Games/GBA/{name}.gba")), "alpha-rom", "{file}");
        assert_eq!(read(d.path(), &format!("Saves/GBA/{name}.sav")), "save", "{file}");
        assert_eq!(read(d.path(), file), "patch");
    }
}

/// A file that does not read, or too long to be one of ours, is left as it is. A game keeps its
/// name when it is the hidden ones that do not read: it might be one of them.
fn left_alone(file: &str, whole: &str, damaged: &[u8]) {
    let long = [whole.as_bytes(), &vec![b'\n'; 5 << 20]].concat();
    for (ask, body) in [(RENAME, ""), (MOVE, TO_ZETA), (PURGE, "")] {
        for bytes in [damaged, &long] {
            let (d, server) = start();
            put(d.path(), file, bytes);
            let stays = file == HIDDEN && ask != PURGE;
            assert_eq!(call(server.port(), ask, body), if stays { 500 } else { 200 }, "{file} {ask:?}");
            server.stop();
            assert!(std::fs::read(d.path().join(file)).unwrap() == bytes, "{file} {ask:?}");
            assert_eq!(d.path().join("Games/GBA/Alpha.gba").is_file(), stays, "{file} {ask:?}");
        }
    }
}

#[test]
fn hidden_games_that_do_not_read_are_left_alone() {
    left_alone(HIDDEN, "game=gba/Alpha\n", b"game=gba/Alpha\ngame=gba/Pok\xe9mon\n");
}

#[test]
fn filters_that_do_not_read_are_left_alone() {
    left_alone(SCREEN, r#"{"GBA":{"Alpha":["dot",""]}}"#, br#"{"GBA":{"Alpha":["dot",""],"#);
}

#[test]
fn cores_that_do_not_read_are_left_alone() {
    left_alone(CORE, "GBA/Alpha = gpsp\n", b"GBA/Alpha = gpsp\nGBA/Pok\xe9mon = mgba\n");
}

#[test]
fn pictures_that_do_not_read_are_left_alone() {
    left_alone(PICTURE, "Alpha = stretch\n", b"Alpha = stretch\nPok\xe9mon = stretch\n");
}

/// The file reads, and nothing moves it nor takes its place while this is held.
struct Held {
    #[cfg(windows)]
    _open: std::fs::File,
    #[cfg(unix)]
    dir: std::path::PathBuf,
}

impl Held {
    #[cfg(windows)]
    fn new(path: &Path) -> Held {
        use std::os::windows::fs::OpenOptionsExt;
        Held { _open: std::fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap() }
    }

    #[cfg(unix)]
    fn new(path: &Path) -> Held {
        let dir = path.parent().unwrap().to_path_buf();
        mode(&dir, 0o555);
        Held { dir }
    }
}

#[cfg(unix)]
impl Drop for Held {
    fn drop(&mut self) {
        mode(&self.dir, 0o755);
    }
}

#[cfg(unix)]
fn mode(dir: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A full card, say: the game would show under its new name.
#[test]
fn a_hidden_game_does_not_move_when_that_cannot_be_written() {
    for (ask, body) in [(RENAME, ""), (MOVE, TO_ZETA)] {
        let (d, server) = start();
        put(d.path(), HIDDEN, b"game=gba/Alpha\n");
        put(d.path(), "Saves/GBA/Alpha.sav", b"save");
        let held = Held::new(&d.path().join(HIDDEN));
        assert_eq!(call(server.port(), ask, body), 500, "{ask:?}");
        drop(held);
        server.stop();
        assert!(d.path().join("Games/GBA/Alpha.gba").is_file(), "{ask:?}");
        assert!(!d.path().join("Games/GBA/Zeta.gba").exists(), "{ask:?}");
        assert_eq!(read(d.path(), "Saves/GBA/Alpha.sav"), "save");
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n");
    }
}

/// Past what the page reads, the console would not see the new line either.
#[test]
fn a_hidden_game_does_not_move_when_the_list_would_be_too_long() {
    const MOST: usize = 4 << 20;
    let line = b"game=gba/Alpha\n";
    for (ask, body) in [(RENAME, ""), (MOVE, TO_ZETA)] {
        for (size, status) in [(MOST - 1, 500), (MOST - "game=gba/Zeta\n".len(), 200)] {
            let (d, server) = start();
            let bytes = [line.to_vec(), vec![b'#'; size - line.len() - 1], b"\n".to_vec()].concat();
            put(d.path(), HIDDEN, &bytes);
            assert_eq!(call(server.port(), ask, body), status, "{ask:?} {size}");
            server.stop();
            let stayed = d.path().join("Games/GBA/Alpha.gba").is_file();
            assert_eq!(stayed, status == 500, "{ask:?} {size}");
            assert_eq!(read(d.path(), HIDDEN).as_bytes() == bytes, stayed, "{ask:?} {size}");
        }
    }
}

#[test]
fn at_boot_a_name_stays_when_the_hidden_games_cannot_be_kept() {
    let long = [b"game=gb/Mario \n".to_vec(), vec![b'\n'; 5 << 20]].concat();
    let line = b"game=gb/Mario \n".to_vec();
    let damaged = b"game=gb/Mario \ngame=gb/Pok\xe9mon\n".to_vec();
    for (bytes, hold) in [(line, true), (long, false), (damaged, false)] {
        let d = common::tmp_root_with_gb_carts(&[]);
        common::write_gb_cart(&d, "Mario ", "SML");
        put(d.path(), HIDDEN, &bytes);
        let held = hold.then(|| Held::new(&d.path().join(HIDDEN)));
        slot::server::sweep_names(d.path());
        drop(held);
        assert!(d.path().join("Games/GB/Mario .gb").is_file());
        assert!(std::fs::read(d.path().join(HIDDEN)).unwrap() == bytes);
    }
}

/// The new name was hidden first: the game kept its old one, and that line goes.
#[test]
fn a_hidden_game_that_could_not_move_leaves_no_line_for_the_new_name() {
    for (ask, body) in [(RENAME, ""), (MOVE, TO_ZETA)] {
        let (d, server) = start();
        put(d.path(), HIDDEN, b"game=gba/Alpha\n");
        let held = Held::new(&d.path().join("Games/GBA/Alpha.gba"));
        assert_eq!(call(server.port(), ask, body), 500, "{ask:?}");
        drop(held);
        server.stop();
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n", "{ask:?}");
    }
}

/// Beta is purged while Alpha takes the name Zeta: the purge writes neither line back.
#[test]
fn a_purge_waits_before_it_writes_the_settings() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Alpha\ngame=gba/Beta\n");
    let renaming = slot::save_backup::exclusive();
    let port = server.port();
    let purge = std::thread::spawn(move || {
        call(port, ("DELETE", "/api/games/GBA/1?purge=true&rom=Beta.gba"), "")
    });
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while d.path().join("Games/GBA/Beta.gba").exists() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    // Time enough for a purge that does not wait to be through.
    std::thread::sleep(Duration::from_millis(500));
    put(d.path(), HIDDEN, b"game=gba/Beta\ngame=gba/Zeta\n");
    drop(renaming);
    assert_eq!(purge.join().unwrap(), 200);
    server.stop();
    assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n");
}

/// Each step is one move among the files of the card, with what it answers.
fn moves(steps: &[(&str, &str, u16)]) -> tempfile::TempDir {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Alpha\n");
    for (from, to, status) in steps {
        let ask = format!("/api/fs/card/{from}");
        let body = format!(r#"{{"to":"{to}"}}"#);
        assert_eq!(call(server.port(), ("PATCH", &ask), &body), *status, "{from} to {to}");
        let at = if *status == 200 { to } else { from };
        assert!(d.path().join(at).exists(), "{at}");
    }
    server.stop();
    d
}

#[test]
fn a_hidden_game_stays_hidden_by_way_of_another_extension() {
    for by in ["Alpha.old", "Other.old", "Other"] {
        let by = format!("Games/GBA/{by}");
        let d = moves(&[
            ("Games/GBA/Alpha.gba", &by, 200),
            (&by, "Games/GBA/Zeta.gba", 200),
        ]);
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n", "{by}");
    }
}

#[test]
fn a_hidden_game_stays_hidden_by_way_of_a_folder() {
    for by in ["Alpha.gba", "Other.gba"] {
        let by = format!("Games/GBA/sub/{by}");
        let d = moves(&[
            ("Games/GBA/Alpha.gba", &by, 200),
            ("Games/GBA/sub", "Games/GBA/deep", 200),
            (&by.replace("/sub/", "/deep/"), "Games/GBA/Zeta.gba", 200),
        ]);
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n", "{by}");
    }
}

/// The one in the folder may be the hidden one: it keeps the line when the other leaves.
#[test]
fn a_hidden_game_in_a_folder_keeps_its_line() {
    let d = moves(&[("Games/GBA/Alpha.gba", "Games/GBA/sub/Alpha.gba", 200)]);
    put(d.path(), "Games/GBA/Alpha.gba", b"new");
    let server = Server::start(d.path().to_path_buf(), 0, "1234".to_string()).unwrap();
    assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
    server.stop();
    assert!(Visibility::load(d.path()).game_hidden(Platform::Gba, "Alpha"));
}

/// The same, when a game takes the name of the one put aside, or the last game of that name goes.
#[test]
fn a_hidden_game_put_aside_stays_hidden_whatever_the_others_do() {
    for aside in ["Games/GBA/sub/Zeta.gba", "Games/GBA/Zeta.old"] {
        let (d, server) = start();
        put(d.path(), aside, b"rom");
        put(d.path(), HIDDEN, b"game=gba/Zeta\n");
        assert_eq!(call(server.port(), RENAME, ""), 200);
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n", "{aside}");
        let purge = [0, 1].map(|id| format!("/api/games/GBA/{id}?purge=true&rom=Zeta.gba"));
        assert!(purge.iter().any(|ask| call(server.port(), ("DELETE", ask), "") == 200));
        server.stop();
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Zeta\n", "{aside}");
    }
}

/// The card finds the cheats whatever the capitals: so does the other game.
#[test]
fn a_purged_game_leaves_the_cheats_of_a_twin_in_other_capitals() {
    let (d, server) = start();
    put(d.path(), "Games/GBA/ALPHA.zip", b"twin");
    put(d.path(), "Cheats/GBA/Alpha.cht", b"cheats");
    let sent = [0, 1, 2].map(|id| {
        call(server.port(), ("DELETE", &format!("/api/games/GBA/{id}?purge=true&rom=Alpha.gba")), "")
    });
    assert!(sent.contains(&200), "{sent:?}");
    server.stop();
    assert_eq!(read(d.path(), "Cheats/GBA/Alpha.cht"), "cheats");
}

/// Out of its console, nothing says it is hidden any more.
#[test]
fn a_hidden_game_does_not_leave_the_consoles() {
    for to in ["Games/Alpha.gba", "Games/Old/Alpha.gba", "Saves/Alpha.gba"] {
        let d = moves(&[("Games/GBA/Alpha.gba", to, 409), ("Games/GBA/Beta.gba", to, 200)]);
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n");
        assert!(!d.path().join("Games/Old/GBA").exists());
    }
}

/// A save beside a hidden game is no game: it may go where the saves are, or stay with the console.
#[test]
fn a_save_beside_a_hidden_game_goes_to_the_saves() {
    for save in ["Alpha.sav", "Alpha.SRM"] {
        let (d, server) = start();
        put(d.path(), HIDDEN, b"game=gba/Alpha\n");
        put(d.path(), &format!("Games/GBA/{save}"), b"save");
        for (to, status) in [
            (format!("Games/{save}"), 409),
            (format!("Games/Old/{save}"), 409),
            ("Saves/GBA/Alpha.gba".to_string(), 409),
            (format!("Saves/GBA/{save}"), 200),
        ] {
            let ask = format!("/api/fs/card/Games/GBA/{save}");
            let body = format!(r#"{{"to":"{to}"}}"#);
            assert_eq!(call(server.port(), ("PATCH", &ask), &body), status, "{save} to {to}");
        }
        put(d.path(), &format!("Games/GBA/{save}"), b"other");
        let ask = format!("/api/fs/card/Games/GBA/{save}");
        let body = format!(r#"{{"to":"Games/GBA/sub/{save}"}}"#);
        assert_eq!(call(server.port(), ("PATCH", &ask), &body), 200, "{save} to a folder");
        server.stop();
        assert_eq!(read(d.path(), &format!("Saves/GBA/{save}")), "save");
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n");
    }
}

/// Else it would leave as a save, and come back under a name nobody hid.
#[test]
fn a_hidden_game_does_not_pass_for_a_save() {
    let d = moves(&[
        ("Games/GBA/Alpha.gba", "Games/GBA/Alpha.sav", 409),
        ("Games/GBA/Alpha.gba", "Games/GBA/sub/Other.SRM", 409),
        ("Games/GBA/Alpha.gba", "Games/GBC/Alpha.srm", 409),
        ("Games/GBA/Alpha.gba", "Games/GBA/Alpha.old", 200),
        ("Games/GBA/Alpha.old", "Games/GBA/Alpha.sav", 409),
        ("Games/GBA/Alpha.old", "Saves/GBA/Alpha.sav", 409),
        ("Games/GBA/Beta.gba", "Games/GBA/Beta.sav", 200),
    ]);
    assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n");
}

/// The file may be a save that was put aside: nothing would show, and the page does not say so.
#[test]
fn a_file_named_like_a_hidden_game_is_told_why_it_cannot_be_a_save() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Alpha\n");
    put(d.path(), "Games/GBA/Alpha.bak", b"save");
    let ask = ("PATCH", "/api/fs/card/Games/GBA/Alpha.bak");
    let said = answer(server.port(), ask, r#"{"to":"Games/GBA/Alpha.sav"}"#);
    assert!(said.contains(" 409 "), "{said}");
    assert!(said.contains("a file named like a hidden game cannot become a save, nothing was moved"), "{said}");
    let said = answer(server.port(), ask, r#"{"to":"Games/Old/Alpha.bak"}"#);
    assert!(said.contains("a hidden game would show there, nothing was moved"), "{said}");
    server.stop();
}

/// The parent did not hide the game whose name the save takes.
#[test]
fn a_save_that_takes_the_name_of_a_game_does_not_hide_it() {
    for to in ["Games/GBA/Beta.sav", "Games/GBA/sub/Beta.SRM", "Games/GBC/Beta.sav", "Games/GBA/Beta.bak"] {
        let (d, server) = start();
        put(d.path(), HIDDEN, b"game=gba/Alpha\n");
        put(d.path(), "Games/GBA/Alpha.sav", b"save");
        let ask = ("PATCH", "/api/fs/card/Games/GBA/Alpha.sav");
        assert_eq!(call(server.port(), ask, &format!(r#"{{"to":"{to}"}}"#)), 200, "{to}");
        server.stop();
        assert_eq!(read(d.path(), to), "save");
        assert_eq!(read(d.path(), HIDDEN), "game=gba/Alpha\n", "{to}");
    }
}

/// What it hides is not known: nothing leaves the consoles.
#[test]
fn nothing_leaves_the_consoles_when_the_hidden_games_do_not_read() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Alpha\ngame=gba/Pok\xe9mon\n");
    for (from, to) in [
        ("Games/GBA", "Games/Old"),
        ("Games/GBA/Alpha.gba", "Games/Alpha.gba"),
        ("Games/GBA/Alpha.gba", "Games/GBA/Alpha.sav"),
    ] {
        let ask = format!("/api/fs/card/{from}");
        let body = format!(r#"{{"to":"{to}"}}"#);
        assert_eq!(call(server.port(), ("PATCH", &ask), &body), 500, "{from}");
        assert!(d.path().join("Games/GBA/Alpha.gba").is_file(), "{from}");
    }
    server.stop();
}

#[test]
fn a_folder_does_not_take_a_hidden_game_to_another_console() {
    let d = moves(&[
        ("Games/GBA/Alpha.gba", "Games/GBA/sub/Alpha.gba", 200),
        ("Games/GBA", "Games/GBAV", 409),
        ("Games/GBA", "Games/Old", 409),
        ("Games/GBA", "Saves/Old", 409),
        ("Games/GBA/sub", "Games/GBAV", 409),
        ("Games/GBA/sub/Alpha.gba", "Games/GBC/Alpha.gba", 200),
        ("Games/GBA", "Games/GBAV", 200),
    ]);
    assert_eq!(read(d.path(), HIDDEN), "game=gbc/Alpha\n");
}

/// The list of hidden games is no reason to refuse what has no game in it.
#[test]
fn other_files_move_when_the_hidden_games_do_not_read() {
    let (d, server) = start();
    put(d.path(), HIDDEN, b"game=gba/Pok\xe9mon\n");
    put(d.path(), "Saves/GBA/Old.sav", b"save");
    let ask = ("PATCH", "/api/fs/card/Saves/GBA/Old.sav");
    assert_eq!(call(server.port(), ask, r#"{"to":"Saves/GBA/New.sav"}"#), 200);
    server.stop();
}

/// Alpha.gb and Alpha.gbc are two games on the shelf, and one name on the card.
fn beside_its_twin(ask: &str) {
    let (d, server) = start();
    let r = d.path();
    let kept = [
        ("Games/GB/Alpha.gbc", "twin"),
        ("Cheats/GB/Alpha.cht", "cheats"),
        ("Notes/GB/Alpha.txt", "notes"),
        ("Guides/GB/Alpha/1.png", "page"),
        ("Labels/GB/Alpha.card.png", "photo"),
        ("Boxes/GB/Alpha.front.jpg", "front"),
        (HIDDEN, "game=gb/Alpha\n"),
        (SCREEN, r#"{"GB":{"Alpha":["dot",""]}}"#),
        (CORE, "GB/Alpha = mgba\n"),
        (PICTURE, "Alpha = stretch\n"),
    ];
    for (file, text) in kept.into_iter().chain([("Games/GB/Alpha.gb", "game")]) {
        put(r, file, text.as_bytes());
    }
    let shot = format!("Screenshots/GB/Alpha/{SHOT}");
    put(r, &shot, b"shot");
    // Whichever of the two comes first: the other place is refused, and does nothing.
    let method = if ask.starts_with('/') { "POST" } else { "DELETE" };
    let sent = [0, 1].map(|id| {
        call(server.port(), (method, &format!("/api/games/GB/{id}{ask}&rom=Alpha.gb")), "")
    });
    assert!(sent.contains(&200), "{sent:?}");
    server.stop();
    assert!(!r.join("Games/GB/Alpha.gb").exists());
    for (file, text) in kept {
        if [SCREEN, CORE, PICTURE, HIDDEN].contains(&file) && method == "POST" {
            assert!(read(r, file).contains("Alpha"), "{file}");
        } else {
            assert_eq!(read(r, file), text, "{file}");
        }
    }
    assert_eq!(read(r, &shot), "shot");
}

#[test]
fn a_purged_game_leaves_what_its_twin_still_uses() {
    beside_its_twin("?purge=true");
}

#[test]
fn a_renamed_game_leaves_what_its_twin_still_uses() {
    beside_its_twin("/rename?name=Zeta");
}

/// The shells are kept by name alone too.
#[test]
fn a_moved_game_leaves_the_shells_of_another_consoles() {
    for file in ["Config/cart_shell.txt", "Labels/cart_shell.txt"] {
        let (d, server) = start();
        put(d.path(), "Games/SNES/Alpha.sfc", b"other");
        put(d.path(), file, b"Alpha = auto ff0000 solid\n");
        assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
        server.stop();
        let text = read(d.path(), file);
        assert_eq!(text, "Alpha = auto ff0000 solid\nZeta = auto ff0000 solid\n", "{file}");
        let (d, server) = start();
        put(d.path(), "Games/SNES/Zeta.sfc", b"other");
        put(d.path(), file, b"Alpha = auto ff0000 solid\nZeta = auto 00ff00 solid\n");
        assert_eq!(call(server.port(), MOVE, TO_ZETA), 200);
        server.stop();
        assert_eq!(read(d.path(), file), "Zeta = auto 00ff00 solid\n", "{file}");
    }
}

/// The folder stays when its last picture goes: it is no screenshot.
#[test]
fn an_empty_folder_of_screenshots_does_not_count() {
    let (from, to) = (format!("Screenshots/GBA/Alpha/{SHOT}"), format!("Screenshots/GBA/Zeta/{SHOT}"));
    for (full, empty) in [(&from, "Screenshots/GBA/Zeta"), (&to, "Screenshots/GBA/Alpha")] {
        let (d, server) = start();
        put(d.path(), full, b"shot");
        std::fs::create_dir_all(d.path().join(empty)).unwrap();
        assert_eq!(call(server.port(), RENAME, ""), 200, "{empty} is empty");
        server.stop();
        assert_eq!(read(d.path(), &to), "shot");
    }
}

/// No folder may have such a name, and this game asks for none.
#[test]
fn a_game_without_screenshots_takes_a_name_with_a_dot_at_its_end() {
    let (d, server) = start();
    let ask = ("POST", "/api/games/GBA/0/rename?name=Zeta..gba&rom=Alpha.gba");
    assert_eq!(call(server.port(), ask, ""), 200);
    server.stop();
    assert!(d.path().join("Games/GBA/Zeta..gba").is_file());
}

/// One accented name may be written two ways: it is one shell, and one line.
#[test]
fn a_shell_is_not_kept_twice_under_one_name() {
    let (d, server) = start();
    put(d.path(), "Games/GBA/Cafe\u{301}.gba", b"rom");
    put(d.path(), "Config/cart_shell.txt", "Cafe\u{301} = auto\n".as_bytes());
    let ask = ("PATCH", "/api/roms/GBA/Cafe%CC%81.gba");
    assert_eq!(call(server.port(), ask, "{\"to\":\"GBA/Caf\u{e9}.gba\"}"), 200);
    server.stop();
    assert_eq!(read(d.path(), "Config/cart_shell.txt"), "Caf\u{e9} = auto\n");
}

/// What an old game left under that name on the other console is not for the one that comes.
#[test]
fn a_game_moved_to_another_console_does_not_take_what_an_old_one_left() {
    let ask = ("PATCH", "/api/fs/card/Games/GBA/Alpha.gba");
    let (d, server) = start();
    put(d.path(), SCREEN, br#"{"GBC":{"Zeta":["dot",""]}}"#);
    put(d.path(), CORE, b"GBC/Zeta = gambatte\nZeta = gambatte\n");
    put(d.path(), PICTURE, b"Zeta = stretch\n");
    assert_eq!(call(server.port(), ask, r#"{"to":"Games/GBC/Zeta.gbc"}"#), 200);
    server.stop();
    assert_eq!(read(d.path(), SCREEN), "{}");
    assert_eq!((read(d.path(), CORE), read(d.path(), PICTURE)), Default::default());
    // Its own name: the picture kept under it alone is its own.
    let (d, server) = start();
    put(d.path(), CORE, b"GBC/Alpha = gambatte\n");
    put(d.path(), PICTURE, b"Alpha = stretch\n");
    assert_eq!(call(server.port(), ask, r#"{"to":"Games/GBC/Alpha.gbc"}"#), 200);
    server.stop();
    assert_eq!(read(d.path(), CORE), "");
    assert_eq!(read(d.path(), PICTURE), "Alpha = stretch\n");
    // Another game there goes by that name: they stay.
    let (d, server) = start();
    put(d.path(), "Games/GBC/Zeta.gb", b"other");
    put(d.path(), CORE, b"GBC/Zeta = gambatte\n");
    assert_eq!(call(server.port(), ask, r#"{"to":"Games/GBC/Zeta.gbc"}"#), 200);
    server.stop();
    assert_eq!(read(d.path(), CORE), "GBC/Zeta = gambatte\n");
}

#[test]
fn game_controls_follow_the_cartridge_and_keep_console_defaults() {
    let (d, server) = start();
    let file = "Config/game_controls.json";
    put(d.path(), file, br#"{"GBA":{"":{"rumble":"on"},"Alpha":{"a":"x","rumble":"off"}},"GB":{"Alpha":{"a":"y"}}}"#);
    assert_eq!(call(server.port(), RENAME, ""), 200);
    let controls: serde_json::Value = serde_json::from_str(&read(d.path(), file)).unwrap();
    assert_eq!(controls["GBA"]["Zeta"]["a"], "x");
    assert_eq!(controls["GBA"]["Zeta"]["rumble"], "off");
    assert!(controls["GBA"]["Alpha"].is_null());
    assert_eq!(controls["GBA"][""]["rumble"], "on");
    assert_eq!(controls["GB"]["Alpha"]["a"], "y");
}