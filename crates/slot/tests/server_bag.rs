//! The moving bag, as the page asks for it: out of one card, into another.

use slot::server::{route_with, Measure, Server, Space, RESERVE};
use slot_store::{read_slot_state, write_slot_state, KidMode, Platform, SlotState};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const PIN: &str = "Authorization: Basic c2xvdDoxMjM0\r\n";
const SAV: &str = "Saves/GBA/Alpha.sav";

fn roomy(_: &Path) -> Space {
    Space {
        total: 1 << 40,
        free: 1 << 39,
        largest: None,
    }
}

fn start_on(root: &Path, measure: Measure) -> Server {
    let handler = Arc::new(move |root: &Path, req| route_with(root, req, measure));
    Server::start_with(root.to_path_buf(), 0, "1234".into(), handler).unwrap()
}

fn card(files: &[(&str, &[u8])]) -> (tempfile::TempDir, Server) {
    let d = tempfile::tempdir().unwrap();
    for (path, body) in files {
        let path = d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let server = start_on(d.path(), roomy);
    (d, server)
}

/// Status, head and body. `length` is the size announced.
fn raw(s: &Server, auth: &str, line: &str, length: u64, body: &[u8]) -> (u16, String, Vec<u8>) {
    let head = format!("{line} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: {length}\r\n\r\n");
    let mut c = TcpStream::connect(("127.0.0.1", s.port())).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    c.write_all(&[head.as_bytes(), body].concat()).unwrap();
    c.shutdown(std::net::Shutdown::Write).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(out[..at].to_vec()).unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head, out[at + 4..].to_vec())
}

fn call(s: &Server, line: &str, body: &[u8]) -> (u16, serde_json::Value) {
    let (status, _, body) = raw(s, PIN, line, body.len() as u64, body);
    (status, serde_json::from_slice(&body).unwrap())
}

/// Unpacks the bag that `seen` told of.
fn apply(s: &Server, seen: &serde_json::Value) -> (u16, serde_json::Value) {
    let id = seen["id"].as_str().unwrap();
    call(s, &format!("POST /api/bag?apply={id}"), b"")
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const MANIFEST: (&str, &[u8]) = ("floppy-bag.json", b"{\"format\":1}");

#[test]
fn a_bag_brings_collections_without_replacing_the_order_or_cover() {
    let local = b"cover=Crepuscule.png\ngba/Aube\ngba/Rivage\n";
    let incoming = b"cover=Autre.png\ngba/RIVAGE\ngb/Les Pins\ngba/Aube\n";
    let new = b"cover=Montagnes.png\ngba/Etoile\n";
    let (_source, from) = card(&[
        ("Collections/RPG du soir.txt", incoming),
        ("Collections/Vacances.txt", new),
        ("Wallpapers/Montagnes.png", b"image"),
        ("Collections/Sous-dossier/Autre.txt", b"gba/Ignore\n"),
    ]);
    let (status, _, bag) = raw(&from, PIN, "GET /api/bag", 0, b"");
    assert_eq!(status, 200);
    let zip = zip::ZipArchive::new(std::io::Cursor::new(&bag)).unwrap();
    let mut names: Vec<_> = zip.file_names().collect();
    names.sort();
    assert_eq!(names, ["Collections/RPG du soir.txt", "Collections/Vacances.txt", MANIFEST.0]);
    let (to, server) = card(&[("Collections/RPG DU SOIR.TXT", local)]);
    let (status, seen) = call(&server, "POST /api/bag", &bag);
    assert_eq!(status, 200);
    let counts = |reply: &serde_json::Value| {
        ["collections_new", "collections_merged", "collection_games_added", "collections_left"]
            .map(|key| reply[key].as_u64().unwrap())
    };
    assert_eq!(counts(&seen), [1, 1, 1, 0]);
    let existing = to.path().join("Collections/RPG DU SOIR.TXT");
    assert_eq!(std::fs::read(&existing).unwrap(), local);
    assert!(!to.path().join("Collections/Vacances.txt").exists());

    let (status, done) = apply(&server, &seen);
    assert_eq!(status, 200);
    assert_eq!(done["files"], 2);
    assert_eq!(counts(&done), counts(&seen));
    let after = std::fs::read_to_string(&existing).unwrap();
    assert_eq!(after, "cover=Crepuscule.png\ngba/Aube\ngba/Rivage\ngb/Les Pins\n");
    assert_eq!(std::fs::read(to.path().join("Collections/Vacances.txt")).unwrap(), new);
    assert!(!to.path().join("Wallpapers/Montagnes.png").exists());
    let copies: Vec<_> = std::fs::read_dir(to.path().join("Backups/web")).unwrap()
        .flatten().filter_map(|day| std::fs::read(day.path().join("Collections/RPG DU SOIR.TXT")).ok()).collect();
    assert_eq!(copies, [local.to_vec()]);
    let (_, again) = call(&server, "POST /api/bag", &bag);
    assert_eq!(counts(&again), [0; 4]);
    if let Some(dir) = std::env::var_os("FLOPPY_BAG_DEMO_DIR") {
        let data = serde_json::json!({ "preview": seen, "done": done, "again": again,
            "before": std::str::from_utf8(local).unwrap(), "after": after,
            "newCollection": std::str::from_utf8(new).unwrap() });
        std::fs::write(Path::new(&dir).join("collections.json"), data.to_string()).unwrap();
    }
}

#[test]
fn the_bag_reports_collections_that_do_not_fit() {
    let (to, server) = card(&[]);
    let dir = to.path().join("Collections");
    std::fs::create_dir(&dir).unwrap();
    for i in 0..slot_store::COLLECTIONS_MAX - 1 {
        std::fs::write(dir.join(format!("Local {i:02}.txt")), b"gba/Alpha\n").unwrap();
    }
    let (_, seen) = call(&server, "POST /api/bag", &zip_of(&[
        MANIFEST, ("Collections/Arrive.txt", b"gba/Bravo\n"),
        ("Collections/Ne rentre pas.txt", b"gba/Charlie\n"),
    ]));
    assert_eq!((&seen["collections_new"], &seen["collections_left"]), (&1.into(), &1.into()));
    let (_, done) = apply(&server, &seen);
    assert_eq!((&done["collections_new"], &done["collections_left"]), (&1.into(), &1.into()));
    assert!(dir.join("Arrive.txt").is_file());
    assert!(!dir.join("Ne rentre pas.txt").exists());
}

#[test]
fn a_bag_goes_from_one_card_to_another() {
    let (from, s) = card(&[
        (SAV, b"alpha"),
        ("Saves/PSP/SAVEDATA/ULUS1/DATA.BIN", b"psp"),
        ("Saves/RetroAchievements/abc/auth.json", b"token"),
        ("States/GBA/mgba/Alpha/resume.state", b"state"),
        ("Config/favorites.txt", b"gba/Alpha\n"),
        ("Config/wifi.conf", b"psk=secret"),
    ]);
    let theirs = SlotState {
        volume: 12,
        ..SlotState::default()
    };
    write_slot_state(
        from.path(),
        &SlotState {
            favorites: read_slot_state(from.path()).favorites,
            ..theirs
        },
    )
    .unwrap();
    let (status, head, bag) = raw(&s, PIN, "GET /api/bag", 0, b"");
    assert_eq!(status, 200);
    assert!(head.contains("filename=\"floppy-bag-2"), "{head}");
    assert!(head.contains("no-store"), "{head}");
    assert!(!bag.windows(6).any(|w| w == b"secret"));

    let (to, s) = card(&[
        (SAV, b"other"),
        ("Games/GBA/Alpha.gba", b"rom"),
        ("Config/favorites.txt", b"gba/Beta\n"),
        ("Config/wifi.conf", b"psk=mine"),
    ]);
    write_slot_state(to.path(), &read_slot_state(to.path())).unwrap();
    let (status, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(status, 200, "{seen}");
    assert_eq!(seen["saves_new"], 1);
    assert_eq!(
        seen["saves_replaced"],
        serde_json::json!([{ "name": "Alpha", "platform": "GBA", "restorable": true }])
    );
    assert_eq!(seen["lists_added"]["favorites"], 1);
    assert_eq!(
        (&seen["settings_replaced"], &seen["ignored"]),
        (&1.into(), &0.into())
    );
    assert_eq!(
        std::fs::read(to.path().join(SAV)).unwrap(),
        b"other",
        "only looked at"
    );

    let (status, done) = apply(&s, &seen);
    assert_eq!(
        (status, &done["ok"], &done["files"]),
        (200, &true.into(), &4.into()),
        "{done}"
    );
    let has = |path: &str| std::fs::read(to.path().join(path)).unwrap();
    assert_eq!(has(SAV), b"alpha");
    assert_eq!(has("Saves/PSP/SAVEDATA/ULUS1/DATA.BIN"), b"psp");
    assert_eq!(has("Config/wifi.conf"), b"psk=mine");
    let state = read_slot_state(to.path());
    assert_eq!((state.volume, state.favorites.len()), (12, 2));
    assert!(!to.path().join("States").exists());
    assert!(!to.path().join("Saves/RetroAchievements").exists());

    // The old save is one the game's page can give back.
    let (_, copies) = call(&s, "GET /api/games/GBA/0/copies", b"");
    assert_eq!(copies["copies"][0]["origin"], "web", "{copies}");
    assert_eq!(copies["copies"][0]["file"], "Alpha.sav");

    // It waits no more, and the same one has nothing left to change.
    assert_eq!(call(&s, "POST /api/bag?apply", b"").0, 409);
    let (_, again) = call(&s, "POST /api/bag", &bag);
    assert_eq!(
        (&again["saves_new"], &again["saves_same"]),
        (&0.into(), &2.into())
    );
    assert_eq!(
        (&again["saves_replaced"], &again["settings_replaced"]),
        (&serde_json::json!([]), &0.into())
    );
    assert_eq!(again["lists_added"]["favorites"], 0);
}

/// Its format stays the one an older Floppy takes: to that one, the play list is a file it does not
/// know, which `check` counts and leaves.
#[test]
fn a_bag_carries_what_was_played_in_the_same_format() {
    const PLAYED: &str = "Config/played.txt";
    let (_from, s) = card(&[(PLAYED, b"3600 9 gba/Alpha\n"), ("Config/added.txt", b"9 gba/Alpha\n")]);
    let (status, _, bag) = raw(&s, PIN, "GET /api/bag", 0, b"");
    assert_eq!(status, 200);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bag)).unwrap();
    let mut names: Vec<_> = zip.file_names().map(String::from).collect();
    names.sort();
    assert_eq!(names, [PLAYED, MANIFEST.0]);
    let manifest: serde_json::Value = serde_json::from_reader(zip.by_name(MANIFEST.0).unwrap()).unwrap();
    assert_eq!(manifest["format"], 1);

    let (to, s) = card(&[(PLAYED, b"60 5 gba/Beta\n")]);
    let (status, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!((status, &seen["ignored"], &seen["played"]), (200, &0.into(), &true.into()), "{seen}");
    let done = apply(&s, &seen).1;
    assert_eq!((&done["files"], &done["played"]), (&1.into(), &true.into()));
    let there = std::fs::read_to_string(to.path().join(PLAYED)).unwrap();
    assert_eq!(there, "3600 9 gba/Alpha\n60 5 gba/Beta\n");
    let (_, again) = call(&s, "POST /api/bag", &bag);
    assert_eq!(again["played"], false, "{again}");
}

/// The same of the statuses: one file more, in the same format. An older bag has none.
#[test]
fn a_bag_carries_the_statuses_in_the_same_format() {
    const STATUS: &str = "Config/status.txt";
    let (_from, s) = card(&[(STATUS, b"playing gba/Alpha\nhold gba/Beta\n")]);
    let (status, _, bag) = raw(&s, PIN, "GET /api/bag", 0, b"");
    assert_eq!(status, 200);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bag)).unwrap();
    let mut names: Vec<_> = zip.file_names().map(String::from).collect();
    names.sort();
    assert_eq!(names, [STATUS, MANIFEST.0]);
    let manifest: serde_json::Value = serde_json::from_reader(zip.by_name(MANIFEST.0).unwrap()).unwrap();
    assert_eq!(manifest["format"], 1);

    let (to, s) = card(&[(STATUS, b"try gba/Beta\n")]);
    let (status, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!((status, &seen["ignored"], &seen["statuses_added"]), (200, &0.into(), &1.into()), "{seen}");
    let done = apply(&s, &seen).1;
    assert_eq!((&done["files"], &done["statuses_added"]), (&1.into(), &1.into()));
    let there = || std::fs::read_to_string(to.path().join(STATUS)).unwrap();
    assert_eq!(there(), "try gba/Beta\nplaying gba/Alpha\n");
    let (_, again) = call(&s, "POST /api/bag", &bag);
    assert_eq!(again["statuses_added"], 0, "{again}");

    let (_older, s2) = card(&[("Config/favorites.txt", b"gba/Alpha\n")]);
    let (_, _, old) = raw(&s2, PIN, "GET /api/bag", 0, b"");
    let (_, seen) = call(&s, "POST /api/bag", &old);
    assert_eq!((&seen["statuses_added"], &seen["lists_added"]["favorites"]), (&0.into(), &1.into()));
    apply(&s, &seen);
    assert_eq!(there(), "try gba/Beta\nplaying gba/Alpha\n");
}

/// A bag that sets `kid_mode` and hides Beta, unpacked on a card in `mine` that hides Alpha: the
/// mode and its shelf, the hidden games, the volume the bag brought, then how many files it left out
/// as unknown and as the hidden games of the bag.
fn unpacked_on(mine: Option<KidMode>, theirs: KidMode) -> (KidMode, String, String, u8, [u64; 2]) {
    let (d, s) = card(&[("Config/visibility.txt", b"game=gba/Alpha\n")]);
    match mine {
        Some(kid_mode) => write_slot_state(d.path(), &SlotState { kid_mode, kid_shelf: "gba".into(), ..SlotState::default() }).unwrap(),
        None => std::fs::write(d.path().join("Config/slot.state"), b"\xff").unwrap(),
    }
    let state = {
        let from = tempfile::tempdir().unwrap();
        std::fs::create_dir(from.path().join("Config")).unwrap();
        let state = SlotState { kid_mode: theirs, volume: 12, ..SlotState::default() };
        write_slot_state(from.path(), &state).unwrap();
        std::fs::read(from.path().join("Config/slot.state")).unwrap()
    };
    let bag = zip_of(&[
        MANIFEST,
        ("Config/slot.state", &state),
        ("Config/visibility.txt", b"game=gba/Beta\n"),
        ("Config/series.txt", b"Finished Games\n"),
    ]);
    let (status, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(status, 200, "{seen}");
    assert_eq!(apply(&s, &seen).0, 200);
    assert!(!d.path().join("Config/series.txt").exists(), "nothing reads it any more");
    let hidden = std::fs::read_to_string(d.path().join("Config/visibility.txt")).unwrap();
    let state = read_slot_state(d.path());
    let left = ["ignored", "hidden_kept"].map(|n| seen[n].as_u64().expect(n));
    (state.kid_mode, state.kid_shelf, hidden, state.volume, left)
}

#[test]
fn a_bag_leaves_kid_mode_and_what_it_hides() {
    for mine in [KidMode::Shelves, KidMode::OneShelf] {
        let (mode, shelf, hidden, volume, left) = unpacked_on(Some(mine), KidMode::Off);
        assert_eq!((mode, shelf.as_str(), hidden.as_str(), volume), (mine, "gba", "game=gba/Alpha\n", 12));
        assert_eq!(left, [0, 1]);
    }
    // Off, the hidden games come with the bag, and the mode stays off.
    let (mode, shelf, hidden, volume, left) = unpacked_on(Some(KidMode::Off), KidMode::Shelves);
    assert_eq!((mode, shelf.as_str(), hidden.as_str(), volume), (KidMode::Off, "gba", "game=gba/Beta\n", 12));
    assert_eq!(left, [0, 0]);
}

/// The games picked for the child on this card are not added to by a bag, unless the mode is off.
#[test]
fn a_bag_leaves_the_games_picked_for_the_child() {
    // The second name starts with the Kelvin sign: in small letters, it is the same.
    for (kid_mode, theirs, list) in [
        (KidMode::OneShelf, "kid games", "gba/Alpha\n"),
        (KidMode::OneShelf, "\u{212A}id Games", "gba/Alpha\n"),
        (KidMode::Off, "kid games", "gba/Alpha\ngba/Beta\n"),
    ] {
        let (d, s) = card(&[("Collections/Kid Games.txt", b"gba/Alpha\n"), ("Config/visibility.txt", b"")]);
        write_slot_state(d.path(), &SlotState { kid_mode, kid_shelf: "picked".into(), ..SlotState::default() }).unwrap();
        let (status, seen) = call(&s, "POST /api/bag", &zip_of(&[MANIFEST, (&format!("Collections/{theirs}.txt"), b"gba/Beta\n")]));
        assert_eq!(status, 200, "{seen}");
        assert_eq!(apply(&s, &seen).0, 200);
        assert_eq!(std::fs::read_to_string(d.path().join("Collections/Kid Games.txt")).unwrap(), list, "{kid_mode:?}");
        assert_eq!(seen["collections_left"], u64::from(kid_mode != KidMode::Off));
    }
}

/// Whether the mode is on is not known.
#[test]
fn a_bag_leaves_the_hidden_games_when_the_settings_do_not_read() {
    assert_eq!(unpacked_on(None, KidMode::Off).2, "game=gba/Alpha\n");
}

#[test]
fn a_bag_with_secrets_put_in_by_hand_leaves_them_out() {
    let (d, s) = card(&[("Config/wifi.conf", b"mine")]);
    let secrets = [
        "wifi.conf",
        "sync.conf",
        "romm.conf",
        "retroachievements.toml",
        "card-id.txt",
    ];
    let names: Vec<String> = secrets.iter().map(|n| format!("Config/{n}")).collect();
    let mut files = vec![
        MANIFEST,
        ("Saves/RetroAchievements/abc/auth.json", &b"x"[..]),
    ];
    files.extend(names.iter().map(|n| (n.as_str(), &b"theirs"[..])));
    files.push((SAV, b"new"));
    let (status, seen) = call(&s, "POST /api/bag", &zip_of(&files));
    assert_eq!(
        (status, &seen["ignored"], &seen["saves_new"]),
        (200, &6.into(), &1.into())
    );
    assert_eq!(apply(&s, &seen).1["files"], 1);
    assert_eq!(
        std::fs::read(d.path().join("Config/wifi.conf")).unwrap(),
        b"mine"
    );
    for name in &names[1..] {
        assert!(!d.path().join(name).exists(), "{name}");
    }
    assert!(!d.path().join("Saves/RetroAchievements").exists());
}

#[test]
fn each_refusal_of_a_bag_has_its_own_code() {
    let (d, s) = card(&[]);
    let code = |line: &str, body: &[u8]| {
        let (status, v) = call(&s, line, body);
        assert!(v["error"].is_string(), "{v}");
        (status, v["code"].as_str().unwrap_or_default().to_owned())
    };
    let is = |status: u16, code: &str| (status, code.to_owned());
    assert_eq!(code("POST /api/bag", b"no zip"), is(400, "not_a_bag"));
    let newer = zip_of(&[("floppy-bag.json", b"{\"format\":2}")]);
    assert_eq!(code("POST /api/bag", &newer), is(400, "newer"));
    let damaged = zip_of(&[MANIFEST, ("../x", b"")]);
    assert_eq!(code("POST /api/bag", &damaged), is(400, "damaged"));
    assert_eq!(code("POST /api/bag?apply", b""), is(409, "no_bag"));
    let (status, _, body) = raw(&s, PIN, "POST /api/bag", (1 << 30) + 1, b"x");
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((status, &body["code"]), (413, &"too_big".into()));
    let cart = SlotState {
        cart: Some("Alpha".into()),
        cart_platform: Some(Platform::Gba),
        ..SlotState::default()
    };
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    write_slot_state(d.path(), &cart).unwrap();
    let good = zip_of(&[MANIFEST, (SAV, b"x")]);
    assert_eq!(code("POST /api/bag", &good), is(409, "game_seated"));
    assert_eq!(code("POST /api/bag?apply", b""), is(409, "game_seated"));
    assert!(!d.path().join(SAV).exists());
    assert_eq!(call(&s, "PUT /api/bag", b"").0, 405);
    assert_eq!(call(&s, "GET /api/bag/x", b"").0, 404);
}

#[test]
fn a_bag_the_card_has_no_room_for_says_how_much() {
    let d = tempfile::tempdir().unwrap();
    // Room for the zip, not for what it unpacks to.
    let s = start_on(d.path(), |_| Space {
        total: 1 << 30,
        free: RESERVE + 100_000,
        largest: None,
    });
    let bag = zip_of(&[MANIFEST, (SAV, &[0; 90_000])]);
    let (status, v) = call(&s, "POST /api/bag", &bag);
    assert_eq!(
        (status, &v["code"], &v["free"]),
        (507, &"no_room".into(), &100_000.into()),
        "{v}"
    );
    assert!(v["need"].as_u64().unwrap() > 90_000);
    assert_eq!(
        call(&s, "POST /api/bag?apply", b"").0,
        409,
        "it does not wait"
    );
}

#[test]
fn a_bag_stopped_half_way_says_where() {
    let (d, s) = card(&[("Backups", b""), (SAV, b"old")]);
    let bag = zip_of(&[MANIFEST, ("Saves/GBA/Aaa.sav", b"x"), (SAV, b"new")]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    let (status, v) = apply(&s, &seen);
    assert_eq!(
        (status, &v["code"], &v["reason"]),
        (500, &"stopped".into(), &"card".into())
    );
    assert_eq!(
        (&v["files"], &v["at"]["name"]),
        (&1.into(), &"Alpha".into())
    );
    assert_eq!(v["mixed"], false);
    assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"old");
}

/// A bag looks at a whole game, then writes it: a save moved meanwhile to a name still to be
/// written would be replaced without a copy. The move waits, and finds the name taken.
#[test]
fn a_save_moved_into_a_game_being_unpacked_is_not_lost() {
    const MINE: &str = "Saves/PORTS/other/mine";
    let (to, s) = card(&[(MINE, b"mine")]);
    let names: Vec<String> = (0..250).map(|i| format!("Saves/PORTS/x/{i:03}")).collect();
    let mut files: Vec<(&str, &[u8])> = vec![MANIFEST];
    files.extend(names.iter().map(|name| (name.as_str(), &b"bag"[..])));
    let (status, seen) = call(&s, "POST /api/bag", &zip_of(&files));
    assert_eq!(status, 200, "{seen}");
    let at = |path: &str| to.path().join(path);
    let last = names.last().unwrap();
    let ((status, done), moved) = std::thread::scope(|scope| {
        let unpacked = scope.spawn(|| apply(&s, &seen));
        while !at(&names[0]).exists() && !unpacked.is_finished() {
            std::thread::yield_now();
        }
        let body = serde_json::json!({ "to": last }).to_string();
        let moved = call(&s, &format!("PATCH /api/fs/card/{MINE}"), body.as_bytes());
        (unpacked.join().unwrap(), moved)
    });
    assert_eq!(status, 200, "{done}");
    assert_eq!(moved.0, 409, "{}", moved.1);
    assert_eq!(std::fs::read(at(MINE)).unwrap(), b"mine");
    assert_eq!(std::fs::read(at(last)).unwrap(), b"bag");
}

/// Its files take their places one by one: the save they replace is kept whole before the first.
#[test]
fn a_bag_keeps_the_whole_save_it_replaces() {
    const DIR: &str = "Saves/PSP/SAVEDATA/ULES00001DATA";
    let [new, one, two] = ["0.BIN", "A.BIN", "B.BIN"].map(|name| format!("{DIR}/{name}"));
    let (to, s) = card(&[(&one, b"mine"), (&two, b"mine")]);
    let bag = zip_of(&[MANIFEST, (&new, b"bag"), (&one, b"bag"), (&two, b"bag")]);
    let (status, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(status, 200, "{seen}");
    assert_eq!(apply(&s, &seen).0, 200);
    assert_eq!(std::fs::read(to.path().join(&two)).unwrap(), b"bag");
    let kept = slot::save_backup::whole::copies(to.path(), "Saves/PSP/SAVEDATA/ULES00001").unwrap();
    assert_eq!(kept.len(), 1);
    assert!(!to.path().join(&kept[0].dir).join("open.txt").exists(), "still under way");
    let files: Vec<&str> = kept[0].files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(files, [&one, &two]);
    assert!(files.iter().all(|f| std::fs::read(to.path().join(&kept[0].dir).join(f)).unwrap() == b"mine"));
}

#[test]
fn a_bag_waits_until_it_is_thrown_away_or_the_page_closes() {
    let (d, s) = card(&[]);
    let bag = zip_of(&[MANIFEST, (SAV, b"x")]);
    let waiting = d.path().join("Cache/bag/in.zip");
    assert_eq!(call(&s, "POST /api/bag", &bag).0, 200);
    assert!(waiting.exists());
    assert_eq!(call(&s, "DELETE /api/bag", b"").0, 200);
    assert!(!waiting.exists());
    assert_eq!(call(&s, "POST /api/bag", &bag).0, 200);
    assert_eq!(raw(&s, PIN, "GET /api/bag", 0, b"").0, 200);
    s.stop();
    assert_eq!(
        std::fs::read_dir(d.path().join("Cache/bag"))
            .unwrap()
            .count(),
        0
    );
    // One a cut left there goes when the page opens.
    std::fs::write(&waiting, &bag).unwrap();
    let s = start_on(d.path(), roomy);
    assert_eq!(call(&s, "POST /api/bag?apply", b"").0, 409);
}

#[test]
fn only_the_bag_that_was_looked_at_is_thrown_away() {
    let (d, s) = card(&[]);
    let waiting = d.path().join("Cache/bag/in.zip");
    let send = |save: &[u8]| {
        let (_, seen) = call(&s, "POST /api/bag", &zip_of(&[MANIFEST, (SAV, save)]));
        seen["id"].as_str().unwrap().to_owned()
    };
    let (one, two) = (send(b"first"), send(b"second"));
    assert_eq!(call(&s, &format!("DELETE /api/bag?id={one}"), b"").0, 200);
    assert!(waiting.exists());
    assert_eq!(call(&s, &format!("DELETE /api/bag?id={two}"), b"").0, 200);
    assert!(!waiting.exists());
}

#[test]
fn a_bag_asks_for_the_pin() {
    let (_d, s) = card(&[(SAV, b"x")]);
    for line in [
        "GET /api/bag",
        "POST /api/bag",
        "POST /api/bag?apply",
        "DELETE /api/bag",
    ] {
        assert_eq!(raw(&s, "", line, 0, b"").0, 401, "{line}");
    }
}

#[test]
fn no_bag_is_made_with_a_save_still_to_be_written() {
    let (d, s) = card(&[(SAV, b"old")]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let seated = SlotState {
        cart: Some("Alpha".into()),
        cart_platform: Some(Platform::Gba),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &seated).unwrap();
    let (status, v) = call(&s, "GET /api/bag", b"");
    assert_eq!((status, &v["code"]), (409, &"game_seated".into()));
}

#[test]
fn what_could_not_be_packed_is_told_on_both_sides() {
    let (_from, s) = card(&[(SAV, b"x"), ("Config/controls.txt", b"\xff")]);
    let (status, head, bag) = raw(&s, PIN, "GET /api/bag", 0, b"");
    assert_eq!(status, 200);
    assert!(head.contains("X-Floppy-Skipped: 1"), "{head}");
    let (_to, s) = card(&[]);
    assert_eq!(call(&s, "POST /api/bag", &bag).1["skipped"], 1);
}

#[test]
fn achievements_stay_with_their_card_even_put_in_by_hand() {
    let unlocks = "Saves/RetroAchievements/abc/unlocks.json";
    let (d, s) = card(&[(unlocks, b"mine"), (SAV, b"x")]);
    let (_, _, bag) = raw(&s, PIN, "GET /api/bag", 0, b"");
    assert!(!bag.windows(12).any(|w| w == b"unlocks.json"));
    let by_hand = zip_of(&[MANIFEST, (unlocks, b"theirs")]);
    let (_, seen) = call(&s, "POST /api/bag", &by_hand);
    assert_eq!(
        (&seen["ignored"], &seen["saves_replaced"]),
        (&1.into(), &serde_json::json!([]))
    );
    assert_eq!(apply(&s, &seen).1["files"], 0);
    assert_eq!(std::fs::read(d.path().join(unlocks)).unwrap(), b"mine");
}

/// Bytes no zip makes smaller.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x as u8
    };
    (0..n).map(|_| next()).collect()
}

/// A bag got short would be all the player leaves a card with.
#[test]
fn two_bags_asked_for_at_once_are_both_whole() {
    let body = noise(200_000);
    let (_d, s) = card(&[(SAV, &body)]);
    let (_to, there) = card(&[]);
    let bags: Vec<_> = std::thread::scope(|scope| {
        let ask = || {
            (0..5)
                .map(|_| raw(&s, PIN, "GET /api/bag", 0, b""))
                .collect()
        };
        let all: Vec<_> = (0..4).map(|_| scope.spawn(ask)).collect();
        all.into_iter()
            .flat_map(|h| -> Vec<(u16, String, Vec<u8>)> { h.join().unwrap() })
            .collect()
    });
    for (status, head, bag) in &bags {
        assert_eq!(*status, 200, "{head}");
        assert!(
            head.contains(&format!("Content-Length: {}", bag.len())),
            "{head}"
        );
        assert_eq!(call(&there, "POST /api/bag", bag).0, 200);
    }
}

/// Eight gigabytes chosen by mistake would keep the page waiting for half an hour.
#[test]
fn a_refused_bag_is_neither_read_to_its_end_nor_in_the_way() {
    let (_d, s) = card(&[]);
    let connect = || {
        let mut c = TcpStream::connect(("127.0.0.1", s.port())).unwrap();
        let head = format!(
            "POST /api/bag HTTP/1.1\r\nHost: x\r\n{PIN}Content-Length: {}\r\n\r\n",
            8u64 << 30
        );
        c.write_all(head.as_bytes()).unwrap();
        c
    };
    let mut quiet = connect();
    std::thread::sleep(Duration::from_millis(500));
    let asked = std::time::Instant::now();
    assert_eq!(call(&s, "DELETE /api/bag", b"").0, 200);
    assert!(
        asked.elapsed() < Duration::from_secs(15),
        "{:?}",
        asked.elapsed()
    );
    quiet.write_all(b"x").unwrap();
    drop(quiet);
    let mut c = connect();
    c.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
    let chunk = vec![0; 1 << 20];
    let sent = (0..512).take_while(|_| c.write_all(&chunk).is_ok()).count();
    assert!(sent < 200, "{sent} MiB read");
}

#[test]
fn only_the_bag_that_was_looked_at_is_unpacked() {
    let (d, s) = card(&[]);
    let first = zip_of(&[MANIFEST, (SAV, b"first")]);
    let second = zip_of(&[MANIFEST, (SAV, b"second")]);
    let (_, one) = call(&s, "POST /api/bag", &first);
    let (_, two) = call(&s, "POST /api/bag", &second);
    let id = |v: &serde_json::Value| v["id"].as_str().unwrap_or_default().to_owned();
    for asked in ["?apply".into(), format!("?apply={}", id(&one))] {
        let (status, v) = call(&s, &format!("POST /api/bag{asked}"), b"");
        assert_eq!((status, &v["code"]), (409, &"other_bag".into()), "{asked}");
        assert!(!d.path().join(SAV).exists());
    }
    // The one that waits still does.
    let (status, v) = call(&s, &format!("POST /api/bag?apply={}", id(&two)), b"");
    assert_eq!(status, 200, "{v}");
    assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"second");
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
fn a_bag_answers_the_choice_of_the_games_it_brings_and_no_other() {
    let beta = "Saves/GBA/Beta.sav";
    let (d, s) = card(&[(SAV, b"in place"), (beta, b"in place")]);
    waits(d.path(), SAV);
    waits(d.path(), beta);
    let bag = zip_of(&[MANIFEST, (SAV, b"from the bag")]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(waiting(d.path()).len(), 2, "only looked at");
    let (status, done) = apply(&s, &seen);
    assert_eq!(status, 200, "{done}");
    assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"from the bag");
    assert_eq!(waiting(d.path()), [beta]);
}

/// Unpacks the bag that `seen` told of, but for the games with another save on the card.
fn apply_keep(s: &Server, seen: &serde_json::Value) -> (u16, serde_json::Value) {
    let id = seen["id"].as_str().unwrap();
    call(s, &format!("POST /api/bag?apply={id}&keep"), b"")
}

#[test]
fn a_bag_can_leave_the_saves_of_the_card_as_they_are() {
    const RESUME: &str = "States/GBA/mgba/Alpha/resume.state";
    const PSP: &str = "Saves/PSP/SAVEDATA/ULUS1";
    // Only its state would go aside.
    const ASIDE: &str = "States/GBA/mgba/Gamma/resume.state";
    let (d, s) = card(&[
        (SAV, b"mine"),
        (RESUME, b"state"),
        (ASIDE, b"gamma"),
        ("Saves/PSP/SAVEDATA/ULUS1/DATA.BIN", b"mine"),
        ("Saves/SNES/Delta.srm", b"mine"),
        ("Config/favorites.txt", b"gba/Alpha\n"),
    ]);
    let bag = zip_of(&[
        MANIFEST,
        (SAV, b"old"),
        ("Saves/GBA/Beta.sav", b"beta"),
        ("Saves/GBA/Gamma.sav", b"old"),
        ("Saves/PSP/SAVEDATA/ULUS1/DATA.BIN", b"old"),
        ("Saves/PSP/SAVEDATA/ULUS1/ICON0.PNG", b"old"),
        ("Saves/PSP/SAVEDATA/ULUS2/DATA.BIN", b"two"),
        ("Saves/SNES/Delta.sav", b"old"),
        ("Config/favorites.txt", b"gba/Beta\n"),
    ]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(seen["saves_replaced"].as_array().unwrap().len(), 4);
    assert_eq!(seen["saves_new"], 2);
    let (status, done) = apply_keep(&s, &seen);
    // Beta, the other folder and the list.
    assert_eq!((status, &done["files"]), (200, &3.into()), "{done}");
    assert_eq!(done["saves_replaced"], serde_json::json!([]));
    assert_eq!(done["saves_new"], 2);
    let has = |path: &str| std::fs::read(d.path().join(path)).unwrap_or_default();
    assert_eq!((has(SAV), has(RESUME)), (b"mine".into(), b"state".into()));
    assert_eq!(has(ASIDE), b"gamma");
    assert!(!d.path().join("Saves/GBA/Gamma.sav").exists());
    assert_eq!(has(&format!("{PSP}/DATA.BIN")), b"mine");
    assert!(!d.path().join(PSP).join("ICON0.PNG").exists());
    assert_eq!(has("Saves/SNES/Delta.srm"), b"mine");
    assert!(!d.path().join("Saves/SNES/Delta.sav").exists());
    assert_eq!(has("Saves/GBA/Beta.sav"), b"beta");
    assert_eq!(has("Saves/PSP/SAVEDATA/ULUS2/DATA.BIN"), b"two");
    assert_eq!(has("Config/favorites.txt"), b"gba/Alpha\ngba/Beta\n");
    assert!(!d.path().join("Backups").exists(), "nothing to copy");
}

#[test]
fn no_room_is_asked_for_the_saves_that_are_left() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FREE: AtomicU64 = AtomicU64::new(1 << 39);
    let (d, _) = card(&[(SAV, b"mine")]);
    let s = start_on(d.path(), |_| Space {
        total: 1 << 40,
        free: FREE.load(Ordering::SeqCst),
        largest: None,
    });
    let big = vec![7; 2 << 20];
    let bag = zip_of(&[MANIFEST, (SAV, &big), ("Saves/GBA/Beta.sav", b"beta")]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    FREE.store(RESERVE + (1 << 20), Ordering::SeqCst);
    assert_eq!(apply(&s, &seen).0, 507);
    let (status, done) = apply_keep(&s, &seen);
    assert_eq!((status, &done["files"]), (200, &1.into()), "{done}");
    assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"mine");
}

/// Keeping its own saves is how a card nearly full takes a bag at all.
#[test]
fn a_card_with_room_for_what_it_lacks_takes_a_bag_when_it_keeps_its_saves() {
    let (d, _) = card(&[(SAV, b"mine")]);
    let s = start_on(d.path(), |_| Space {
        total: 1 << 40,
        free: RESERVE + (1 << 20),
        largest: None,
    });
    let big = vec![7; 2 << 20];
    let bag = zip_of(&[MANIFEST, (SAV, &big), ("Saves/GBA/Beta.sav", b"beta")]);
    let (status, v) = call(&s, "POST /api/bag", &bag);
    assert_eq!((status, &v["code"]), (507, &"no_room".into()), "{v}");
    let (status, seen) = call(&s, "POST /api/bag?keep", &bag);
    assert_eq!(status, 200, "{seen}");
    // All of it is shown, and that not all of it can be taken.
    assert_eq!(seen["saves_replaced"][0]["name"], "Alpha");
    assert_eq!(
        (&seen["saves_new"], &seen["room_for_all"]),
        (&1.into(), &false.into())
    );
    // The other choice is refused before the first file, and this one is still open.
    let (status, v) = apply(&s, &seen);
    assert_eq!((status, &v["code"]), (507, &"no_room".into()), "{v}");
    assert!(!d.path().join("Saves/GBA/Beta.sav").exists());
    assert!(!d.path().join("Backups").exists());
    let (status, done) = apply_keep(&s, &seen);
    assert_eq!((status, &done["files"]), (200, &1.into()), "{done}");
    assert_eq!(done["saves_kept"][0]["name"], "Alpha");
    assert_eq!(std::fs::read(d.path().join(SAV)).unwrap(), b"mine");
    // Nor is it taken without room for what the card lacks.
    let bag = zip_of(&[MANIFEST, ("Saves/GBA/Gamma.sav", &big)]);
    let (status, v) = call(&s, "POST /api/bag?keep", &bag);
    assert_eq!((status, &v["code"]), (507, &"no_room".into()), "{v}");
    assert_eq!(
        call(&s, "POST /api/bag?apply", b"").0,
        409,
        "it does not wait"
    );
}

#[test]
fn a_bag_there_is_room_for_says_so() {
    let (_d, s) = card(&[(SAV, b"mine")]);
    let bag = zip_of(&[MANIFEST, (SAV, b"old")]);
    for line in ["POST /api/bag", "POST /api/bag?keep"] {
        let (_, seen) = call(&s, line, &bag);
        assert_eq!(seen["room_for_all"], true, "{line}");
        assert_eq!(seen["saves_replaced"].as_array().unwrap().len(), 1);
        assert_eq!(seen["saves_kept"], serde_json::json!([]));
    }
}

/// From a card whose Floppy runs more consoles than this one: nothing shows them here.
#[test]
fn the_saves_of_a_console_unknown_here_have_no_game() {
    let (_d, s) = card(&[]);
    let bag = zip_of(&[
        MANIFEST,
        ("Saves/XYZ/Mario.sav", b"x"),
        ("Saves/XYZ/folder/one.bin", b"x"),
    ]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(
        (&seen["saves_new"], &seen["saves_without_game"]),
        (&2.into(), &1.into()),
        "{seen}"
    );
}

#[test]
fn the_saves_whose_game_is_not_on_the_card_are_counted() {
    let (_d, s) = card(&[
        ("Games/GBA/Alpha.gba", b"rom"),
        ("Games/SNES/Delta.sfc", b"rom"),
        (SAV, b"mine"),
        ("Saves/GBA/Same.sav", b"same"),
        ("Saves/GBA/Gone.sav", b"mine"),
    ]);
    let bag = zip_of(&[
        MANIFEST,
        // Their games are there.
        (SAV, b"old"),
        ("Saves/SNES/Delta.srm", b"x"),
        // Nothing is brought of this one.
        ("Saves/GBA/Same.sav", b"same"),
        // These two have none, whether the save is new or not. The first is two files.
        ("Saves/GBA/Beta.sav", b"x"),
        ("Saves/GBA/Beta.srm", b"x"),
        ("Saves/GBA/Gone.sav", b"old"),
        // A folder does not say which game it is of.
        ("Saves/PSP/SAVEDATA/ULUS1/DATA.BIN", b"x"),
        ("Saves/PORTS/doom/doom.cfg", b"x"),
        ("Saves/PORTS/loose.sav", b"x"),
    ]);
    let (_, seen) = call(&s, "POST /api/bag", &bag);
    assert_eq!(seen["saves_without_game"], 2, "{seen}");
    // Of what was done: Gone stays as it is.
    assert_eq!(apply_keep(&s, &seen).1["saves_without_game"], 1);
}
