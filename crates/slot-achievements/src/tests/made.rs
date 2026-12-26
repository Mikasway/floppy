//! A game made for a patch: followed by its own fingerprint, under a key no file is at.
use super::*;

const ORIGINAL: &[u8] = b"the original";
const MADE: &[u8] = b"the original, translated";
/// The fields each request has always had, besides who asks (`r`, `u`, `t`, `p`).
const FIELDS: [(&str, &[&str]); 6] = [
    ("gameid", &["m"]),
    ("patch", &["g"]),
    ("unlocks", &["g", "h"]),
    ("startsession", &["g", "h", "l", "m"]),
    ("ping", &["g", "h", "m", "x"]),
    ("awardachievement", &["a", "h", "m", "o", "v"]),
];

fn md5_of(bytes: &[u8]) -> String {
    format!("{:x}", md5::compute(bytes))
}

type Calls = Arc<Mutex<Vec<BTreeMap<String, String>>>>;

/// A server that knows some games by their fingerprint, each with one achievement: the number
/// of the game.
struct Knows {
    games: Vec<(String, u32)>,
    calls: Calls,
}

impl network::Transport for Knows {
    fn badge(&mut self, _: &str) -> Result<Vec<u8>, network::Failure> {
        Ok(badge_png())
    }
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
        let sent: BTreeMap<String, String> = fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        self.calls.lock().unwrap().push(sent.clone());
        Ok(match sent["r"].as_str() {
            "login2" => json!({"Success":true,"User":"Player","Token":"fixture-token"}),
            "gameid" => {
                let known = self.games.iter().find(|(hash, _)| *hash == sent["m"]);
                json!({"Success":true,"GameID":known.map_or(0, |(_, id)| *id)})
            }
            "patch" => {
                let mut game = game();
                game.id = sent["g"].parse().unwrap();
                game.title = format!("Game {}", game.id);
                game.achievements[0].id = game.id;
                json!({"Success":true,"PatchData":game})
            }
            "unlocks" => json!({"Success":true,"UserUnlocks":[]}),
            "startsession" => json!({"Success":true,"Unlocks":[],"HardcoreUnlocks":[]}),
            "ping" | "awardachievement" => json!({"Success":true}),
            other => panic!("unexpected API {other}"),
        })
    }
}

/// A card with an original on it, and what the console makes of it, away from the card.
struct Card {
    root: tempfile::TempDir,
    away: tempfile::TempDir,
    calls: Calls,
}

impl Card {
    fn new() -> Card {
        let root = configured();
        std::fs::write(root.path().join("Games/GBA/Emerald.gba"), ORIGINAL).unwrap();
        let away = tempfile::tempdir().unwrap();
        Card {
            root,
            away,
            calls: Calls::default(),
        }
    }

    fn rom(&self) -> PathBuf {
        self.root.path().join("Games/GBA/Emerald.gba")
    }

    fn key(&self) -> PathBuf {
        self.root.path().join("Games/GBA/Emerald [FR]")
    }

    fn dir(&self) -> PathBuf {
        Store::open(self.root.path(), "Player").unwrap().dir
    }

    fn unlocks(&self) -> BTreeMap<u32, Unlock> {
        Store::open(self.root.path(), "Player").unwrap().unlocks
    }

    fn prepared(&self, bytes: &[u8]) -> bool {
        self.dir().join(format!("{}.json", md5_of(bytes))).exists()
    }

    /// The service on the shelf, online, once the original is prepared.
    fn on_shelf(&self, made: &[(&[u8], u32)]) -> Service {
        let mut games = vec![(md5_of(ORIGINAL), 1)];
        games.extend(made.iter().map(|(bytes, id)| (md5_of(bytes), *id)));
        let service = started(
            self.root.path().into(),
            Knows {
                games,
                calls: self.calls.clone(),
            },
        );
        wait_for(|| service.progress(&self.rom()).is_some());
        service
    }

    /// The game made of `bytes` started, once it is identified; `None` when it is not there.
    fn starts(&self, service: &Service, bytes: Option<&[u8]>) -> Box<dyn RetroCore> {
        let file = self.away.path().join("Emerald [FR].gba");
        match bytes {
            Some(bytes) => std::fs::write(&file, bytes).unwrap(),
            None => drop(std::fs::remove_file(&file)),
        }
        while service.take_notice().is_some() {}
        let mut core = service.wrap_made(Box::<TestCore>::default(), 5, self.key());
        core.load(&file).unwrap();
        if let Some(bytes) = bytes {
            wait_for(|| library::hashes(&self.dir()).get(&self.key()) == Some(&md5_of(bytes)));
        }
        core
    }

    fn sent(&self, request: &str, field: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let of = calls.iter().filter(|c| c["r"] == request);
        of.map(|c| c[field].clone()).collect()
    }
}

/// Wi-Fi goes with the game and comes back on the shelf, as on the console.
fn offline_play(card: &Card, service: &Service, bytes: &[u8], followed: Option<&str>) {
    service.set_online(false);
    let mut core = card.starts(service, Some(bytes));
    match followed {
        Some(title) => wait_for(|| service.take_notice().is_some_and(|n| n.title == title)),
        None => std::thread::sleep(Duration::from_millis(300)),
    }
    core.run_frame(ButtonMask(0));
    core.run_frame(ButtonMask(1));
    drop(core);
    if followed.is_none() {
        // Time for an award that must not come.
        std::thread::sleep(Duration::from_millis(200));
    }
}

static SAID: Mutex<String> = Mutex::new(String::new());

/// The first game teaches the console the fingerprint, the shelf prepares it, the next game
/// earns: to the made game, and never to its original.
#[test]
fn a_made_game_earns_from_its_second_play_by_its_own_fingerprint() {
    journal_to(|line| SAID.lock().unwrap().push_str(line));
    let card = Card::new();
    let service = card.on_shelf(&[(MADE, 2)]);
    offline_play(&card, &service, MADE, None);
    assert!(card.unlocks().is_empty(), "nothing is known of it yet");
    assert!(!card.prepared(MADE));
    service.set_online(true);
    // Far sooner than the five minutes between two looks at the library.
    wait_for(|| service.progress(&card.key()).is_some());
    assert_eq!(
        card.sent("startsession", "m"),
        [""; 0],
        "preparing is not playing"
    );

    offline_play(&card, &service, MADE, Some("Game 2"));
    wait_for(|| card.unlocks().contains_key(&2));
    assert_eq!(card.unlocks()[&2].hash, md5_of(MADE));
    service.set_online(true);
    wait_for(|| card.unlocks()[&2].synced);
    assert_eq!(card.sent("awardachievement", "m"), [md5_of(MADE)]);
    let count = |unlocked| Some(Progress { unlocked, total: 1 });
    wait_for(|| service.progress(&card.key()) == count(1));
    assert_eq!(
        service.progress(&card.rom()),
        count(0),
        "the original's count"
    );
    assert_eq!(service.sheet(&card.key()).unwrap().title, "Game 2");
    assert_eq!(service.sheet(&card.rom()).unwrap().title, "Game 1");

    // The same fields as ever, and nothing of the card in them.
    for call in card.calls.lock().unwrap().iter() {
        if let Some((_, known)) = FIELDS.iter().find(|(r, _)| *r == call["r"]) {
            let who = ["r", "u", "t"];
            let odd = |k: &&String| !known.contains(&k.as_str()) && !who.contains(&k.as_str());
            assert_eq!(call.keys().find(odd), None, "{}", call["r"]);
        }
        for (field, value) in call {
            let card_word = ["Emerald", "[FR]", "Games", ".gba", "/", "\\"];
            assert!(
                !card_word.iter().any(|w| value.contains(w)),
                "{field}={value}"
            );
        }
    }
    let said = SAID.lock().unwrap();
    assert!(said.contains("cart identified"), "the journal was not read");
    for secret in ["fixture-token", &md5_of(MADE), &md5_of(ORIGINAL)] {
        assert!(!said.contains(secret), "in the journal");
    }
}

/// Online in the game too: the server is asked for the made game, not for its original.
#[test]
fn a_made_game_online_is_asked_for_by_its_own_fingerprint() {
    let card = Card::new();
    let service = card.on_shelf(&[(MADE, 2)]);
    let core = card.starts(&service, Some(MADE));
    wait_for(|| service.take_notice().is_some_and(|n| n.title == "Game 2"));
    drop(core);
    assert_eq!(card.sent("startsession", "m"), [md5_of(MADE)]);
}

#[test]
fn a_made_game_the_server_does_not_know_shows_nothing() {
    let card = Card::new();
    let service = card.on_shelf(&[]);
    offline_play(&card, &service, MADE, None);
    service.set_online(true);
    wait_for(|| card.prepared(MADE));
    offline_play(&card, &service, MADE, None);
    assert_eq!(service.progress(&card.key()), None);
    assert!(service.sheet(&card.key()).is_none());
    assert!(card.unlocks().is_empty());
}

/// No fingerprint, no achievements: not the original's, nor those it had the time before.
#[test]
fn a_made_game_that_cannot_be_identified_is_not_followed() {
    let card = Card::new();
    let service = card.on_shelf(&[(MADE, 2)]);
    offline_play(&card, &service, MADE, None);
    service.set_online(true);
    wait_for(|| service.progress(&card.key()).is_some());
    let mut core = card.starts(&service, None);
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        core.run_frame(ButtonMask(0));
        core.run_frame(ButtonMask(1));
        assert!(service.take_notice().is_none_or(|n| n.generation == 0));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(core);
    assert!(card.unlocks().is_empty());
    assert_eq!(card.sent("startsession", "m"), [""; 0]);
}

/// Another patch put under the same name: the old fingerprint serves no more.
#[test]
fn a_patch_replaced_under_its_name_is_another_game() {
    const NEWER: &[u8] = b"the original, translated better";
    let card = Card::new();
    let service = card.on_shelf(&[(MADE, 2), (NEWER, 3)]);
    offline_play(&card, &service, MADE, None);
    service.set_online(true);
    wait_for(|| service.progress(&card.key()).is_some());
    service.set_online(false);
    let core = card.starts(&service, Some(NEWER));
    wait_for(|| service.progress(&card.key()).is_none());
    drop(core);
    offline_play(&card, &service, NEWER, None);
    assert!(card.unlocks().is_empty(), "earned by the old fingerprint");
    service.set_online(true);
    wait_for(|| card.prepared(NEWER));
    offline_play(&card, &service, NEWER, Some("Game 3"));
    wait_for(|| card.unlocks().contains_key(&3));
    assert_eq!(card.unlocks().len(), 1);
    assert_eq!(card.unlocks()[&3].hash, md5_of(NEWER));
}

/// Turned off before Wi-Fi came back: the next start prepares it.
#[test]
fn a_made_game_is_prepared_at_the_next_start() {
    let card = Card::new();
    let service = card.on_shelf(&[(MADE, 2)]);
    offline_play(&card, &service, MADE, None);
    drop(service);
    assert!(!card.prepared(MADE));
    let service = card.on_shelf(&[(MADE, 2)]);
    wait_for(|| service.progress(&card.key()).is_some());
}
