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

fn call(port: u16, (method, target): (&str, &str), body: &str) -> u16 {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let auth = "Authorization: Basic c2xvdDoxMjM0";
    let size = body.len();
    write!(s, "{method} {target} HTTP/1.1\r\nHost: x\r\n{auth}\r\nContent-Length: {size}\r\n\r\n{body}").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0)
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
fn a_renamed_game_keeps_its_screenshots() {
    let (from, to) = (format!("Screenshots/GBA/Alpha/{SHOT}"), format!("Screenshots/GBA/Zeta/{SHOT}"));
    assert_eq!(after(&from, RENAME, &to), "kept");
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
fn a_rename_is_refused_over_another_card_photo() {
    refused_over("Labels/GBA/Alpha.card.png", "Labels/GBA/Zeta.card.png");
}

#[test]
fn a_rename_is_refused_over_other_screenshots() {
    refused_over(&format!("Screenshots/GBA/Alpha/{SHOT}"), &format!("Screenshots/GBA/Zeta/{SHOT}"));
}

/// A file that does not read, or too long to be one of ours, is left as it is.
fn left_alone(file: &str, whole: &str, damaged: &[u8]) {
    let long = [whole.as_bytes(), &vec![b'\n'; 5 << 20]].concat();
    for (ask, body) in [(RENAME, ""), (MOVE, TO_ZETA), (PURGE, "")] {
        for bytes in [damaged, &long] {
            let (d, server) = start();
            put(d.path(), file, bytes);
            assert_eq!(call(server.port(), ask, body), 200);
            server.stop();
            assert!(std::fs::read(d.path().join(file)).unwrap() == bytes, "{file} {ask:?}");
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
