use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use serde_json::{json, Value};
use slot_store::{GameStatus, GameStatuses, Platform, SlotState};

use super::{games, on_card, paths, transfer, Body, Measure, Reply, Request};

const MAX_GAMES: usize = 100;
const MAX_BODY: usize = 128 * 1024;

#[derive(Clone, Copy)]
enum Change<'a> {
    Favorite,
    Status(Option<GameStatus>),
    Collection(&'a str),
}

pub(super) fn serve(root: &Path, mut req: Request, measure: Measure) -> Reply {
    if req.path.len() != 2 || !req.query.is_empty() {
        games::drain(&mut req);
        return Reply::error(404, "not found");
    }
    if req.method == "GET" {
        return Reply::json(json!({
            "platforms": Platform::ALL.map(|p| json!({"tag": p.dir_name(), "name": p.name()})),
            "maxGames": MAX_GAMES,
        }));
    }
    if req.method != "POST" {
        games::drain(&mut req);
        return Reply::error(405, "method not allowed");
    }
    if req.body.len() > MAX_BODY as u64 {
        games::drain(&mut req);
        return Reply::error(413, "body too large");
    }
    let json_type = req
        .headers
        .get("content-type")
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"));
    if !json_type {
        games::drain(&mut req);
        return Reply::error(415, "expected application/json");
    }
    let body = std::mem::replace(&mut req.body, Body::from_bytes(Vec::new()));
    let Ok(bytes) = body.read_all(MAX_BODY) else {
        return Reply::error(400, "incomplete body");
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Reply::error(400, "invalid request");
    };
    apply(root, &value, measure)
}

fn change(value: &Value) -> Option<Change<'_>> {
    match value.get("action")?.as_str()? {
        "favorite" => Some(Change::Favorite),
        "status" => {
            let status = match value.get("status")?.as_str()? {
                "try" => Some(GameStatus::ToTry),
                "playing" => Some(GameStatus::Playing),
                "hold" => Some(GameStatus::OnHold),
                "none" => None,
                _ => return None,
            };
            Some(Change::Status(status))
        }
        "collection" => {
            let name = value.get("collection")?.as_str()?;
            slot_store::collection_name_ok(name).then_some(Change::Collection(name))
        }
        _ => None,
    }
}

fn apply(root: &Path, value: &Value, measure: Measure) -> Reply {
    let Some(change) = change(value) else {
        return Reply::error(400, "invalid action");
    };
    let Some(selected) = value.get("games").and_then(Value::as_array) else {
        return Reply::error(400, "games required");
    };
    if selected.is_empty() || selected.len() > MAX_GAMES {
        return Reply::error(400, "invalid number of games");
    }

    let _exclusive = crate::save_backup::exclusive();
    let mut shelves = HashMap::new();
    let mut seen = HashSet::new();
    let mut failed = Vec::new();
    let mut updated = Vec::new();
    let directory = match change {
        Change::Collection(_) => slot_store::COLLECTIONS_DIR,
        _ => slot_store::CONFIG_DIR,
    };
    let card_path = plain_directory(root, directory);
    for (index, game) in selected.iter().enumerate() {
        let validate = || {
            let tag = game.get("tag")?.as_str()?;
            let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == tag)?;
            let id = usize::try_from(game.get("id")?.as_u64()?).ok()?;
            let rom = game.get("rom")?.as_str()?;
            paths::card_name(rom).ok()?;
            Some((platform, id, rom))
        };
        let Some((platform, id, rom)) = validate() else {
            failed.push(json!({"index": index, "code": "invalidGame"}));
            continue;
        };
        let carts = shelves.entry(platform).or_insert_with(|| {
            games::at(root, &["Games", platform.dir_name()])
                .map(|_| games::carts(root, platform))
                .unwrap_or_default()
        });
        let Some(cart) = carts
            .get(id)
            .filter(|cart| cart.rom.file_name().and_then(|n| n.to_str()) == Some(rom))
        else {
            failed.push(json!({"index": index, "code": "staleGame"}));
            continue;
        };
        if !seen.insert((platform, cart.stem.clone())) {
            failed.push(json!({"index": index, "code": "duplicateGame"}));
            continue;
        }
        if games::still_there(cart).is_err() {
            failed.push(json!({"index": index, "code": "staleGame"}));
            continue;
        }
        let result = card_path.as_ref().map_err(|code| *code).and_then(|_| {
            if measure(root)
                .without(super::RESERVE)
                .is_some_and(|free| free == 0)
            {
                return Err("cardFull");
            }
            write_change(root, platform, &cart.stem, change)
        });
        match result {
            Ok(()) => updated.push(index),
            Err(code) => failed.push(json!({"index": index, "code": code})),
        }
    }
    Reply::json(json!({ "updated": updated, "failed": failed }))
        .with_header("Cache-Control", "no-store")
}

fn plain_directory(root: &Path, name: &str) -> Result<(), &'static str> {
    let path = on_card(root, &[name]).map_err(|_| "cardBlocked")?;
    let meta = std::fs::symlink_metadata(root.join(name)).map_err(|_| "cardBlocked")?;
    if meta.is_dir() && path.is_dir() {
        Ok(())
    } else {
        Err("cardBlocked")
    }
}

fn write_change(
    root: &Path,
    platform: Platform,
    stem: &str,
    change: Change<'_>,
) -> Result<(), &'static str> {
    let result = match change {
        Change::Favorite => {
            let _lists = SlotState::hold_lists();
            let mut state = slot_store::read_slot_state(root);
            if state.unread.favorites {
                return Err("cardBlocked");
            }
            if !state.is_favorite(platform, stem) {
                state.toggle_favorite(platform, stem);
                if !state.write_refused_lists(root)[1] {
                    return Err("cardBlocked");
                }
            }
            return Ok(());
        }
        Change::Status(status) => GameStatuses::give(root, platform, stem, status).map(|_| ()),
        Change::Collection(name) => {
            slot_store::put_in_collection(root, name, platform, stem, true).map(|_| ())
        }
    };
    result.map_err(|error| {
        if matches!(change, Change::Collection(_)) && error.kind() == io::ErrorKind::NotFound {
            "missingCollection"
        } else if transfer::write_failed(&error).status == 507 {
            "cardFull"
        } else {
            "cardBlocked"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::Space;
    use super::*;
    use std::fs;

    fn card() -> tempfile::TempDir {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir(card.path().join("Config")).unwrap();
        fs::create_dir_all(card.path().join("Games/GBA")).unwrap();
        fs::write(card.path().join("Games/GBA/Alpha.gba"), b"fixture").unwrap();
        fs::write(card.path().join("Games/GBA/Beta.gba"), b"fixture").unwrap();
        card
    }

    fn unknown(_: &Path) -> Space {
        Space {
            total: 0,
            free: 0,
            largest: None,
        }
    }

    fn full(_: &Path) -> Space {
        Space {
            total: 100,
            free: 0,
            largest: None,
        }
    }

    fn game(id: usize, rom: &str) -> Value {
        json!({ "tag": "GBA", "id": id, "rom": rom })
    }

    fn value(reply: Reply) -> Value {
        match reply {
            Reply::Headed(_, reply) => value(*reply),
            Reply::Json(_, text) => serde_json::from_str(&text).unwrap(),
            _ => panic!("expected JSON reply"),
        }
    }

    #[test]
    fn only_a_current_game_can_be_written() {
        let card = card();
        let reply = value(apply(
            card.path(),
            &json!({
                "action": "status",
                "status": "playing",
                "games": [game(0, "Alpha.gba"), game(0, "Beta.gba"), game(1, "../Beta.gba")],
            }),
            unknown,
        ));
        assert_eq!(reply["updated"], json!([0]));
        assert_eq!(
            reply["failed"],
            json!([
                { "index": 1, "code": "staleGame" },
                { "index": 2, "code": "invalidGame" },
            ])
        );
        let statuses = GameStatuses::read(card.path());
        assert_eq!(
            statuses.of(Platform::Gba, "Alpha"),
            Some(GameStatus::Playing)
        );
        assert_eq!(statuses.of(Platform::Gba, "Beta"), None);
    }

    #[test]
    fn the_server_requires_a_pin_before_batch_writes() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::time::Duration;

        let card = card();
        let server =
            super::super::Server::start(card.path().to_path_buf(), 0, "1234".into()).unwrap();
        let body = json!({"action": "favorite", "games": [game(0, "Alpha.gba")]}).to_string();
        let post = |authorization: &str| {
            let mut socket = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            write!(socket, "POST /api/game-batch HTTP/1.1\r\nHost: localhost\r\n{authorization}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut result = String::new();
            socket.read_to_string(&mut result).unwrap();
            result
        };
        assert!(post("").starts_with("HTTP/1.1 401 "));
        assert!(!card.path().join("Config/favorites.txt").exists());
        assert!(post("Authorization: Basic c2xvdDoxMjM0\r\n").starts_with("HTTP/1.1 200 "));
        assert!(slot_store::read_slot_state(card.path()).is_favorite(Platform::Gba, "Alpha"));
    }

    #[test]
    fn bounds_the_request_body_and_game_count() {
        let card = card();
        let req = Request {
            method: "POST".into(),
            path: vec!["api".into(), "game-batch".into()],
            query: HashMap::new(),
            headers: HashMap::from([("content-type".into(), "application/json".into())]),
            body: Body::from_bytes(vec![0; MAX_BODY + 1]),
            stop: Default::default(),
        };
        assert!(matches!(
            serve(card.path(), req, unknown),
            Reply::Json(413, _)
        ));
        assert!(matches!(
            apply(
                card.path(),
                &json!({
                    "action": "favorite", "games": vec![game(0, "Alpha.gba"); MAX_GAMES + 1],
                }),
                unknown
            ),
            Reply::Json(400, _)
        ));
        assert!(!card.path().join("Config/favorites.txt").exists());
    }

    #[test]
    fn favorites_are_additive_and_survive_the_consoles_pending_list_write() {
        let card = card();
        let mut memory = slot_store::read_slot_state(card.path());
        memory.toggle_favorite(Platform::Gba, "Beta");
        let body = json!({"action": "favorite", "games": [game(0, "Alpha.gba")]});
        for _ in 0..2 {
            let response = value(apply(card.path(), &body, unknown));
            assert_eq!(response["updated"], json!([0]));
        }
        memory.write_refused_lists(card.path());
        let disk = slot_store::read_slot_state(card.path());
        assert!(disk.is_favorite(Platform::Gba, "Alpha"));
        assert!(disk.is_favorite(Platform::Gba, "Beta"));
        assert_eq!(disk.favorites.len(), 2);
    }

    #[test]
    fn only_existing_manual_collections_receive_games() {
        let card = card();
        slot_store::make_collection(card.path(), "Weekend", Platform::Gba, "Alpha").unwrap();
        let reply = value(apply(
            card.path(),
            &json!({
                "action": "collection", "collection": "Weekend", "games": [game(1, "Beta.gba")],
            }),
            unknown,
        ));
        assert_eq!(reply["updated"], json!([0]));
        assert_eq!(
            slot_store::read_collection(card.path(), "Weekend")
                .unwrap()
                .games
                .len(),
            2
        );
        let invalid = apply(
            card.path(),
            &json!({
                "action": "collection", "collection": "Finished Games", "games": [game(1, "Beta.gba")],
            }),
            unknown,
        );
        assert!(matches!(invalid, Reply::Json(400, _)));
    }

    #[test]
    fn full_or_blocked_cards_report_each_failure_without_overwriting_data() {
        let card = card();
        let path = card.path().join("Config/status.txt");
        fs::create_dir(&path).unwrap();
        let body = json!({
            "action": "status", "status": "playing",
            "games": [game(0, "Alpha.gba"), game(1, "Beta.gba")],
        });
        let response = value(apply(card.path(), &body, full));
        assert_eq!(
            response["failed"],
            json!([
                { "index": 0, "code": "cardFull" },
                { "index": 1, "code": "cardFull" },
            ])
        );
        let response = value(apply(card.path(), &body, unknown));
        assert_eq!(response["updated"], json!([]));
        assert_eq!(
            response["failed"],
            json!([
                { "index": 0, "code": "cardBlocked" },
                { "index": 1, "code": "cardBlocked" },
            ])
        );
        assert!(path.is_dir());
        assert_eq!(
            fs::read(card.path().join("Games/GBA/Alpha.gba")).unwrap(),
            b"fixture"
        );
    }
}
