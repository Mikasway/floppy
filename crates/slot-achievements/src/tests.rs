use super::*;
use serde_json::{json, Value};
use slot_retro::{AvInfo, ButtonMask, CoreError};
use std::collections::BTreeSet;
use std::path::Path;
use storage::{Achievement, Auth, Game};

mod direct;
mod disc;
mod made;
mod made_disc;
mod psp;

fn achievement(definition: &str) -> Achievement {
    Achievement {
        badge: "12345".into(),
        id: 7,
        title: "Test unlocked".into(),
        description: "A real runtime trigger".into(),
        points: 5,
        flags: 3,
        definition: definition.into(),
    }
}

fn game() -> Game {
    Game {
        presence: String::new(),
        id: 1,
        console: 5,
        title: "Test game".into(),
        image_icon: String::new(),
        achievements: vec![achievement("0xH000000=1")],
    }
}

fn configured() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("Config")).unwrap();
    std::fs::create_dir_all(root.path().join("Games/GBA")).unwrap();
    std::fs::write(
        root.path().join("Config/retroachievements.toml"),
        "enabled = true\nusername = 'Player'\ntoken = 'fixture-token'\n",
    )
    .unwrap();
    root
}

/// The server slips its own warnings among a game's achievements, under one id every game shares.
/// They award themselves after a few seconds: counted, they gave every game one too many, and an
/// unrecognized version its trophy.
#[test]
fn the_servers_own_warnings_are_not_achievements() {
    let warning = |title: &str| {
        serde_json::json!({"BadgeName": "00000", "ID": 101000001, "Title": title,
            "Description": "", "Points": 0, "Flags": 3, "MemAddr": "1=1.300."})
    };
    let real = serde_json::to_value(achievement("0xH000000=1")).unwrap();
    let read = |achievements: Vec<serde_json::Value>| -> Game {
        serde_json::from_value(
            serde_json::json!({"ID": 1, "ConsoleID": 3, "Title": "Demon's Crest",
            "Achievements": achievements}),
        )
        .unwrap()
    };
    let known = read(vec![warning("Warning: Unknown Emulator"), real]);
    assert_eq!(
        known.achievements.iter().map(|a| a.id).collect::<Vec<_>>(),
        [7]
    );
    let unknown = read(vec![
        warning("Warning: Unknown Emulator"),
        warning("Unsupported Game Version"),
    ]);
    assert!(unknown.achievements.is_empty());
}

/// A service whose console is online, as on the shelf.
fn started(root: PathBuf, transport: impl network::Transport + Send + 'static) -> Service {
    let service = Service::start_with(root, transport);
    service.set_online(true);
    service
}

fn wait_for(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "worker did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn toml_config_accepts_comments_and_literal_credentials_without_leaking_errors() {
    let root = configured();
    let path = root.path().join("Config/retroachievements.toml");
    std::fs::write(
        &path,
        "# Account\nenabled = true\nusername = 'Player'\npassword = 'secret\\with#characters'\n",
    )
    .unwrap();
    let config = Config::read(&path).unwrap();
    assert!(config.enabled);
    assert_eq!(config.password, "secret\\with#characters");
    assert!(config.token.is_empty());
    std::fs::write(&path, "password = 'secret'\nenabeld = true\n").unwrap();
    assert!(matches!(
        Config::read(&path),
        Err("Invalid achievement config")
    ));
    let service = started(root.path().into(), Offline);
    wait_for(|| service.sync_status() == SyncStatus::Attention);
    assert!(!service.enabled.load(Ordering::Acquire));
}

#[test]
fn f10_wakeup_coalesces_without_blocking_frame_or_ui_thread() {
    let (sender, receiver) = mpsc::sync_channel::<()>(1);
    for _ in 0..1_000 {
        wake_evaluator(&sender);
    }
    // Sending a thousand notifications cannot accumulate work or block.
    assert_eq!(receiver.try_recv(), Ok(()));
    assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Empty));
    wake_evaluator(&sender);
    assert_eq!(receiver.try_recv(), Ok(()));
}

#[test]
fn f10_disconnected_wakeup_never_panics_or_blocks() {
    let (sender, receiver) = mpsc::sync_channel::<()>(1);
    drop(receiver);
    wake_evaluator(&sender);
}

#[test]
fn f10_only_real_frames_trigger_nonblocking_evaluator_wakeup() {
    let (controls, control_rx) = mpsc::channel();
    let (frames, frame_rx) = mpsc::sync_channel(QUEUE_SIZE);
    let (wake, wake_rx) = mpsc::sync_channel(1);
    let (_, notices) = mpsc::channel();
    let service = Service {
        controls,
        frames,
        wake,
        notices,
        enabled: Arc::new(AtomicBool::new(true)),
        current: Arc::new(AtomicU64::new(0)),
        flushing: AtomicBool::new(false),
        flushed: Arc::new(AtomicBool::new(false)),
        status: Arc::new(Status::default()),
        stopping: AtomicBool::new(false),
        evaluator_stopped: Arc::new(AtomicBool::new(false)),
        http_shutdown: Arc::new(AtomicBool::new(false)),
        http_stopped: Arc::new(AtomicBool::new(false)),
    };
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    core.load(Path::new("test.gba")).unwrap();
    assert_eq!(wake_rx.try_recv(), Ok(()), "load must wake");
    assert!(matches!(control_rx.try_recv(), Ok(Control::Load(..))));
    assert_eq!(wake_rx.try_recv(), Err(mpsc::TryRecvError::Empty));
    assert!(matches!(
        frame_rx.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    core.run_frame(ButtonMask(1));
    assert_eq!(wake_rx.try_recv(), Ok(()), "real frame must wake");
    assert!(
        frame_rx.try_recv().is_ok(),
        "real frame must enter bounded queue"
    );
    // A second pad on this console is still its player's own game: heard, and tracked.
    core.set_second_pad(Some(ButtonMask(1)));
    core.run_frame(ButtonMask(0));
    assert_eq!(core.serialize().unwrap(), [1], "player 2's buttons stopped at the wrapper");
    assert_eq!(wake_rx.try_recv(), Ok(()));
    assert!(frame_rx.try_recv().is_ok_and(|frame| frame.timeline == 0));
    drop(core);
    assert_eq!(wake_rx.try_recv(), Ok(()), "unload must wake");
    assert!(matches!(control_rx.try_recv(), Ok(Control::Unload(_))));
}

#[test]
fn f10_online_and_cached_game_preparation_wakes_immediately_without_frames() {
    let (prepared_tx, prepared_rx) = mpsc::channel();
    let (wake_tx, wake_rx) = mpsc::sync_channel(1);
    let prepared = network::Prepared {
        generation: 42,
        hash: "0123456789abcdef0123456789abcdef".into(),
        game: game(),
        unlocked: Default::default(),
    };
    network::signal_prepared(&prepared_tx, &wake_tx, prepared);
    assert_eq!(
        wake_rx.try_recv(),
        Ok(()),
        "online game metadata must wake immediately"
    );
    let got = prepared_rx
        .try_recv()
        .expect("network definitions must be available");
    assert_eq!(got.generation, 42);
    assert_eq!(got.game.achievements.len(), 1);
    let cached = network::Prepared {
        generation: 43,
        hash: "fedcba9876543210fedcba9876543210".into(),
        game: game(),
        unlocked: Default::default(),
    };
    network::signal_prepared(&prepared_tx, &wake_tx, cached);
    assert_eq!(
        wake_rx.try_recv(),
        Ok(()),
        "cached HTTP metadata must wake immediately"
    );
    assert_eq!(prepared_rx.try_recv().unwrap().generation, 43);
}

#[test]
fn f10_control_flush_still_completes_when_no_frames_arrive() {
    let root = configured();
    let service = started(root.path().into(), Offline);
    wait_for(|| service.enabled.load(Ordering::Acquire));
    // No core or frame ever exists in this test. The worker must consume the
    // Flush control using the wake channel, without a gameplay event.
    wait_for(|| service.flush_ready());
    assert!(!service.has_unsaved_awards());
}

struct Offline;
impl network::Transport for Offline {
    fn call(&mut self, _: &[(&str, String)]) -> Result<Value, network::Failure> {
        Err(network::Failure::Network)
    }
}

struct Server {
    calls: mpsc::Sender<String>,
}

#[test]
fn exhausted_smart_cache_does_not_delay_foreground_awards_or_badges() {
    let root = configured();
    // Use a ROM outside the legacy directory; exercise the Android hash queue.
    let rom = root.path().join("active.gba");
    std::fs::write(&rom, b"active ROM").unwrap();
    let store = Store::open(root.path(), "Player").unwrap();
    storage::write(
        &store.dir.join("smart-prefetch-budget.json"),
        &json!({"attempts": vec![network::now(); 100]}),
    )
    .unwrap();
    let (calls, requests) = mpsc::channel();
    let service = started(root.path().into(), Server { calls });
    assert!(service.prefetch_rom_hash("0123456789abcdef0123456789abcdef"));
    wait_for(|| service.sync_pending() && service.sync_detail() == SyncDetail::Games);
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    core.load(&rom).unwrap();
    wait_for(|| {
        service
            .take_notice()
            .is_some_and(|n| n.title == "Test game")
    });
    // rcheevos needs a false -> true transition. Keep driving real
    // frames until the evaluator has finished its initial queue drain and
    // recorded the award, without ejecting or reconnecting the game.
    wait_for(|| {
        core.run_frame(ButtonMask(0));
        core.run_frame(ButtonMask(1));
        Store::open(root.path(), "Player").is_ok_and(|s| s.unlocks.contains_key(&7))
    });
    // The old scheduler slept for up to 30 minutes after setting up the
    // session. The award must reach the server with the game still active.
    wait_for(|| {
        Store::open(root.path(), "Player")
            .is_ok_and(|s| s.unlocks.get(&7).is_some_and(|u| u.synced))
    });
    wait_for(|| badges::path(&store.dir, "12345").unwrap().is_file());
    let calls: Vec<_> = requests.try_iter().collect();
    assert!(calls.iter().any(|r| r == "startsession"));
    assert!(calls.iter().any(|r| r == "awardachievement"));
    assert!(
        !calls.iter().any(|r| r == "unlocks"),
        "bulk quota must still be enforced"
    );
    let budget: Value = storage::read(&store.dir.join("smart-prefetch-budget.json")).unwrap();
    assert_eq!(budget["attempts"].as_array().unwrap().len(), 100);
}

#[test]
fn an_expired_account_stops_smart_cache_after_one_game() {
    // The first login works; then the token is refused everywhere.
    struct Expired {
        calls: mpsc::Sender<String>,
        logins: usize,
    }
    impl network::Transport for Expired {
        fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
            let request = fields.iter().find(|(k, _)| *k == "r").unwrap().1.as_str();
            let _ = self.calls.send(request.into());
            Ok(match request {
                "login2" => {
                    self.logins += 1;
                    if self.logins == 1 {
                        json!({"Success":true,"User":"Player","Token":"fixture-token"})
                    } else {
                        json!({"Success":false,"Error":"Invalid user/token combination."})
                    }
                }
                _ => json!({"Success":false,"Error":"Invalid user/token combination."}),
            })
        }
    }
    let root = configured();
    let store = Store::open(root.path(), "Player").unwrap();
    let (calls, requests) = mpsc::channel();
    let service = started(root.path().into(), Expired { calls, logins: 0 });
    for i in 0..5u32 {
        assert!(service.prefetch_rom_hash(&format!("{i:032x}")));
    }
    wait_for(|| service.sync_detail() == SyncDetail::Login);
    std::thread::sleep(Duration::from_millis(300));
    let calls: Vec<String> = requests.try_iter().collect();
    // One refused game, then a fresh login that fails: the rest wait.
    assert_eq!(
        calls.iter().filter(|r| *r == "gameid").count(),
        1,
        "{calls:?}"
    );
    assert_eq!(
        calls.iter().filter(|r| *r == "login2").count(),
        2,
        "{calls:?}"
    );
    let budget: Value = storage::read(&store.dir.join("smart-prefetch-budget.json")).unwrap();
    assert_eq!(budget["attempts"].as_array().unwrap().len(), 1);
}

#[test]
fn active_game_badges_jump_ahead_of_the_existing_backlog() {
    let root = configured();
    let store = Store::open(root.path(), "Player").unwrap();
    let mut queue = badges::Queue::new(&store.dir);
    let mut background = game();
    background.achievements[0].badge = "11111".into();
    queue.enqueue(&background);
    queue.enqueue(&game());
    queue.prioritize(&game());
    let (calls, requests) = mpsc::channel();
    let mut server = Server { calls };
    queue.step(&mut server);
    assert_eq!(requests.try_recv().unwrap(), "badge:12345");
    queue.step(&mut server);
    assert_eq!(requests.try_recv().unwrap(), "badge:11111");
}

#[test]
fn wifi_reconnect_wakes_offline_sync_without_restarting_or_opening_a_game() {
    struct Reconnect {
        online: Arc<AtomicBool>,
        server: Server,
    }
    impl network::Transport for Reconnect {
        fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
            if self.online.load(Ordering::Acquire) {
                self.server.call(fields)
            } else {
                Err(network::Failure::Network)
            }
        }
    }
    let root = configured();
    let mut store = Store::open(root.path(), "Player").unwrap();
    store
        .record(Unlock {
            id: 7,
            hash: "abcdef".into(),
            earned_at: network::now(),
            synced: false,
        })
        .unwrap();
    let online = Arc::new(AtomicBool::new(false));
    let (calls, _) = mpsc::channel();
    let service = started(
        root.path().into(),
        Reconnect {
            online: online.clone(),
            server: Server { calls },
        },
    );
    wait_for(|| service.sync_status() == SyncStatus::Offline);
    online.store(true, Ordering::Release);
    service.network_available();
    // wait_for's five-second deadline is much shorter than the thirty-second backoff.
    wait_for(|| service.sync_status() == SyncStatus::Ready);
    assert!(Store::open(root.path(), "Player").unwrap().unlocks[&7].synced);
}
impl network::Transport for Server {
    fn badge(&mut self, name: &str) -> Result<Vec<u8>, network::Failure> {
        let _ = self.calls.send(format!("badge:{name}"));
        Ok(badge_png())
    }
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
        let request = fields.iter().find(|(k, _)| *k == "r").unwrap().1.as_str();
        let _ = self.calls.send(request.into());
        Ok(match request {
            "login2" => json!({"Success":true,"User":"Player","Token":"fixture-token"}),
            "gameid" => json!({"Success":true,"GameID":1}),
            "patch" => json!({"Success":true,"PatchData":game()}),
            "unlocks" => json!({"Success":true,"UserUnlocks":[]}),
            "startsession" => json!({"Success":true,"Unlocks":[],"HardcoreUnlocks":[]}),
            "ping" => {
                assert!(fields
                    .iter()
                    .any(|(k, v)| *k == "m" && v == "Playing Test game"));
                assert!(fields.iter().any(|(k, v)| *k == "x" && v.len() == 32));
                json!({"Success":true})
            }
            "awardachievement" => json!({"Success":true}),
            _ => panic!("unexpected API {request}"),
        })
    }
}

fn badge_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[40, 120, 200, 255].repeat(4))
            .unwrap();
    }
    bytes
}

#[test]
fn badge_cache_survives_restart_and_repairs_corrupt_images() {
    let root = configured();
    let store = Store::open(root.path(), "Player").unwrap();
    let path = badges::path(&store.dir, "12345").unwrap();
    let (calls, requests) = mpsc::channel();
    let mut http = Server { calls };
    let mut queue = badges::Queue::new(&store.dir);
    queue.enqueue(&game());
    queue.enqueue(&game());
    queue.step(&mut http);
    assert!(!queue.pending());
    assert_eq!(requests.try_iter().count(), 1);
    let mut restarted = badges::Queue::new(&store.dir);
    restarted.enqueue(&game());
    assert!(!restarted.pending());
    // Notifications carry a local path even offline, with no network dependency.
    assert_eq!(load_badge(&path).unwrap().width, 2);
    std::fs::write(&path, b"corrupted PNG").unwrap();
    restarted.enqueue(&game());
    restarted.step(&mut http);
    assert!(load_badge(&path).is_some());
    assert!(badges::path(&store.dir, "../../auth").is_none());
    assert!(badges::path(&store.dir, "https://example.org/badge").is_none());
}

#[test]
fn a_badge_failure_does_not_hold_up_awards_or_cached_game_data() {
    struct NoBadges(Server);
    impl network::Transport for NoBadges {
        fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
            self.0.call(fields)
        }
    }
    let root = configured();
    std::fs::write(root.path().join("Games/GBA/Test.gba"), b"fixture").unwrap();
    let mut store = Store::open(root.path(), "Player").unwrap();
    store
        .record(Unlock {
            id: 7,
            hash: "abcdef".into(),
            earned_at: network::now(),
            synced: false,
        })
        .unwrap();
    let (calls, _) = mpsc::channel();
    let service = started(root.path().into(), NoBadges(Server { calls }));
    let hash = format!("{:x}", md5::compute(b"fixture"));
    wait_for(|| {
        Store::open(root.path(), "Player").is_ok_and(|store| {
            store.unlocks[&7].synced && store.dir.join(format!("{hash}.json")).exists()
        })
    });
    // A badge that cannot be fetched is retried on its own; it is not an
    // account problem, so the status says what is being cached instead.
    wait_for(|| service.sync_detail() == SyncDetail::Badges);
    assert_eq!(service.sync_status(), SyncStatus::Syncing);
    // After a few tries it is skipped, and the cache is done.
    wait_for(|| service.sync_status() == SyncStatus::Ready);
    let store = Store::open(root.path(), "Player").unwrap();
    assert!(load_badge(&badges::path(&store.dir, "12345").unwrap()).is_none());
}

#[test]
fn a_missing_badge_is_skipped_and_a_network_failure_waits() {
    struct Missing;
    impl network::Transport for Missing {
        fn call(&mut self, _: &[(&str, String)]) -> Result<Value, network::Failure> {
            Err(network::Failure::Network)
        }
        fn badge(&mut self, _: &str) -> Result<Vec<u8>, network::Failure> {
            Err(network::Failure::Rejected)
        }
    }
    struct Unreachable;
    impl network::Transport for Unreachable {
        fn call(&mut self, _: &[(&str, String)]) -> Result<Value, network::Failure> {
            Err(network::Failure::Network)
        }
        fn badge(&mut self, _: &str) -> Result<Vec<u8>, network::Failure> {
            Err(network::Failure::Network)
        }
    }
    let root = configured();
    let store = Store::open(root.path(), "Player").unwrap();
    let mut game = game();
    game.image_icon = String::new();
    let mut queue = badges::Queue::new(&store.dir);
    queue.enqueue(&game);
    for _ in 0..3 {
        assert!(queue.pending());
        queue.step(&mut Missing);
        assert!(!queue.waiting);
    }
    assert!(
        !queue.pending(),
        "a badge the server lacks must not block the cache"
    );
    // A rescan does not queue it again during this run.
    queue.scan();
    queue.enqueue(&game);
    assert!(!queue.pending());

    let mut queue = badges::Queue::new(&store.dir);
    queue.enqueue(&game);
    for _ in 0..5 {
        queue.step(&mut Unreachable);
    }
    assert!(
        queue.pending() && queue.waiting,
        "offline is retried, never skipped"
    );
}

#[derive(Default)]
struct TestCore {
    value: u8,
    second: u16,
}
impl RetroCore for TestCore {
    fn load(&mut self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.value = u8::from(input.0 | self.second != 0);
    }
    fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
        self.second = pad.unwrap_or_default().0;
    }
    fn option_cheats(&self) -> Vec<(String, String, Vec<String>)> {
        vec![("lives".into(), "Lives".into(), vec!["Off".into(), "On".into()])]
    }
    fn video_xrgb8888(&self) -> &[u8] {
        &[]
    }
    fn take_audio(&mut self) -> Vec<i16> {
        vec![]
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(vec![self.value])
    }
    fn unserialize(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn av_info(&self) -> AvInfo {
        AvInfo {
            fps: 60.0,
            sample_rate: 48000.0,
        }
    }
    fn achievement_memory(&self, ram: &mut [u8]) -> [usize; 3] {
        ram[0] = self.value;
        [0x8000, 0x40000, 0]
    }
}

/// FinalBurn Neo's cheats, in a game followed for its achievements.
#[test]
fn the_cheats_a_core_offers_go_through() {
    let root = tempfile::tempdir().unwrap();
    let service = Service::start(root.path().to_path_buf(), "0");
    let core = service.wrap(Box::<TestCore>::default(), 27, None);
    assert_eq!(core.option_cheats(), TestCore::default().option_cheats());
}

#[test]
fn runtime_evaluates_real_definitions_and_never_awards_missing_memory() {
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate(7, "0xH000000=1"));
    assert!(runtime.activate(8, "0xH048000=1"));
    assert!(!runtime.activate(9, "not a definition"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    assert!(runtime.frame(&ram, &[0x8000, 0x40000, 0], 5).is_empty());
    ram[0] = 1;
    ram[0x48000] = 1;
    assert_eq!(runtime.frame(&ram, &[0x8000, 0x40000, 0], 5), &[7]);
    assert!(runtime.frame(&ram, &[0x8000, 0x40000, 0], 5).is_empty());
}

#[test]
fn game_boy_wram_is_tracked_but_unmapped_echo_ram_never_awards() {
    // rcheevos triggers on a transition, not on first seeing an already-true
    // condition. Keep a valid and an invalid definition in separate runtimes:
    // missing memory must never suppress legitimate awards in other sets.
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate(121, "0xH00C001=7"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    ram[RAM_SIZE + 0xc001] = 1;
    assert!(runtime.frame(&ram, &[1, 0, 0], 4).is_empty());
    ram[0xc001] = 7;
    assert_eq!(runtime.frame(&ram, &[1, 0, 0], 4), &[121]);
    assert!(runtime.frame(&ram, &[1, 0, 0], 4).is_empty());

    let mut invalid = runtime::Runtime::new().unwrap();
    assert!(invalid.activate(122, "0xH00E000=0"));
    for _ in 0..3 {
        assert!(invalid.frame(&ram, &[1, 0, 0], 4).is_empty());
    }
}

#[test]
fn game_boy_color_extended_bank_is_valid_only_when_core_exposes_it() {
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate(123, "0xH010100=9"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    ram[RAM_SIZE + 0x10100] = 1;
    assert!(runtime.frame(&ram, &[1, 0, 0], 6).is_empty());
    ram[0x10100] = 9;
    assert_eq!(runtime.frame(&ram, &[1, 0, 0], 6), &[123]);
    assert!(runtime.frame(&ram, &[1, 0, 0], 6).is_empty());
}

#[test]
fn offline_unlock_is_durable_then_syncs_without_reopening_the_game() {
    let root = configured();
    let rom = root.path().join("Games/GBA/Test.gba");
    std::fs::write(&rom, b"fixture ROM").unwrap();
    let store = Store::open(root.path(), "Player").unwrap();
    let hash = library::hash(&store.dir, &rom, 5).unwrap();
    storage::write(
        &store.dir.join("auth.json"),
        &Auth {
            username: "Player".into(),
            token: "fixture-token".into(),
        },
    )
    .unwrap();
    storage::write(
        &store.dir.join(format!("{hash}.json")),
        &(game(), std::collections::BTreeSet::<u32>::new()),
    )
    .unwrap();
    let service = started(root.path().into(), Offline);
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    core.load(&rom).unwrap();
    wait_for(|| {
        service
            .take_notice()
            .is_some_and(|n| n.title == "Test game" && n.detail.contains(" achievements unlocked"))
    });
    core.run_frame(ButtonMask(0));
    core.run_frame(ButtonMask(1));
    // Eject immediately: queued final frames must be evaluated before Unload retires them.
    drop(core);
    wait_for(|| {
        service
            .take_notice()
            .is_some_and(|n| n.kind == NoticeKind::Earned)
    });
    let saved = Store::open(root.path(), "Player").unwrap();
    assert!(!saved.unlocks[&7].synced);
    assert_eq!(saved.unlocks[&7].hash, hash);
    wait_for(|| service.sync_status() == SyncStatus::Offline);
    drop(service);

    let restarted = started(root.path().into(), Offline);
    let mut core = restarted.wrap(Box::<TestCore>::default(), 5, None);
    core.load(&rom).unwrap();
    wait_for(|| {
        restarted
            .take_notice()
            .is_some_and(|n| n.title == "Test game" && n.detail.contains(" achievements unlocked"))
    });
    core.run_frame(ButtonMask(0));
    core.run_frame(ButtonMask(1));
    drop(core);
    // A reconnect uses the same persistent account ledger without needing a running core.
    drop(restarted);
    let (calls, requests) = mpsc::channel();
    let online = started(root.path().into(), Server { calls });
    wait_for(|| {
        online
            .take_notice()
            .is_some_and(|n| n.title == "Achievements synced")
    });
    assert!(Store::open(root.path(), "Player").unwrap().unlocks[&7].synced);
    assert_eq!(
        requests
            .try_iter()
            .filter(|r| r == "awardachievement")
            .count(),
        1
    );
    assert!(Store::open(root.path(), "OtherPlayer")
        .unwrap()
        .unlocks
        .is_empty());
}

#[test]
fn an_unopened_library_is_prepared_automatically_without_starting_sessions() {
    let root = configured();
    let rom = root.path().join("Games/GBA/Unopened.gba");
    std::fs::write(&rom, b"unopened ROM").unwrap();
    let (calls, requests) = mpsc::channel();
    let service = started(root.path().into(), Server { calls });
    let store = Store::open(root.path(), "Player").unwrap();
    let hash = format!("{:x}", md5::compute(b"unopened ROM"));
    wait_for(|| store.dir.join(format!("{hash}.json")).exists());
    wait_for(|| service.sync_status() == SyncStatus::Ready);
    let badge = badges::path(&store.dir, "12345").unwrap();
    assert_eq!(
        load_badge(&badge).unwrap().rgba,
        [40, 120, 200, 255].repeat(4)
    );
    let (cached, _): (Game, std::collections::BTreeSet<u32>) =
        storage::read(&store.dir.join(format!("{hash}.json"))).unwrap();
    assert_eq!(cached.achievements[0].id, 7);
    let calls: Vec<_> = requests.try_iter().collect();
    assert!(calls.iter().any(|c| c == "unlocks"));
    assert!(!calls.iter().any(|c| c == "startsession"));
    wait_for(|| library::pending(root.path(), &store.dir, network::now()).is_empty());
    std::fs::write(&rom, b"changed content, different size").unwrap();
    assert_eq!(
        library::pending(root.path(), &store.dir, network::now()).len(),
        1
    );
    assert_ne!(library::hash(&store.dir, &rom, 5).unwrap(), hash);
}

#[test]
fn sign_out_never_returns_ready_before_local_flush_and_both_workers_stop() {
    let (controls, controls_rx) = mpsc::channel();
    let (frames, _frame_rx) = mpsc::sync_channel(QUEUE_SIZE);
    let (wake, _wake_rx) = mpsc::sync_channel(1);
    let (_, notices) = mpsc::channel();
    let evaluator_stopped = Arc::new(AtomicBool::new(false));
    let http_stopped = Arc::new(AtomicBool::new(false));
    let http_shutdown = Arc::new(AtomicBool::new(false));
    let flushed = Arc::new(AtomicBool::new(false));
    let service = Service {
        controls,
        frames,
        wake,
        notices,
        enabled: Arc::new(AtomicBool::new(true)),
        current: Arc::new(AtomicU64::new(0)),
        flushing: AtomicBool::new(false),
        flushed: flushed.clone(),
        status: Arc::new(Status::default()),
        stopping: AtomicBool::new(false),
        evaluator_stopped: evaluator_stopped.clone(),
        http_shutdown: http_shutdown.clone(),
        http_stopped: http_stopped.clone(),
    };
    assert!(!service.shutdown_ready());
    assert!(!http_shutdown.load(Ordering::Acquire));
    flushed.store(true, Ordering::Release);
    assert!(!service.shutdown_ready());
    assert!(http_shutdown.load(Ordering::Acquire));
    assert!(matches!(controls_rx.try_recv(), Ok(Control::Shutdown)));
    evaluator_stopped.store(true, Ordering::Release);
    assert!(!service.shutdown_ready());
    http_stopped.store(true, Ordering::Release);
    assert!(service.shutdown_ready());
}

#[test]
fn a_full_worker_queue_cannot_block_the_emulator() {
    let (controls, _controls_rx) = mpsc::channel();
    let (frames, _frames_rx) = mpsc::sync_channel(QUEUE_SIZE);
    let (wake, _wake_rx) = mpsc::sync_channel(1);
    let (_, notices) = mpsc::channel();
    let service = Service {
        controls,
        frames,
        wake,
        notices,
        enabled: Arc::new(AtomicBool::new(true)),
        current: Arc::new(AtomicU64::new(1)),
        flushing: AtomicBool::new(false),
        flushed: Arc::new(AtomicBool::new(false)),
        status: Arc::new(Status::default()),
        stopping: AtomicBool::new(false),
        evaluator_stopped: Arc::new(AtomicBool::new(false)),
        http_shutdown: Arc::new(AtomicBool::new(false)),
        http_stopped: Arc::new(AtomicBool::new(false)),
    };
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    let (done, completed) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        for _ in 0..1000 {
            core.run_frame(ButtonMask(1));
        }
        done.send(()).unwrap();
    });
    let result = completed.recv_timeout(Duration::from_secs(2));
    // Release the receiver even on failure, so a regressed blocking send can unwind.
    drop(_frames_rx);
    worker.join().unwrap();
    result.expect("emulation waited for the achievement worker");
}

#[test]
fn damaged_ledger_is_preserved_and_failed_writes_are_not_acknowledged() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path(), "Player").unwrap();
    let unlock = Unlock {
        id: 7,
        hash: "hash".into(),
        earned_at: 1000,
        synced: false,
    };
    store.record(unlock.clone()).unwrap();
    assert!(!store.record(unlock).unwrap());
    let path = store.dir.join("unlocks.json");
    std::fs::write(&path, b"broken").unwrap();
    assert!(Store::open(root.path(), "Player").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"broken");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(store.ack(7).is_err());
    assert!(!store.unlocks[&7].synced);
}

fn frame(sequence: u64, timeline: u64, value: u8) -> Frame {
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    ram[0] = value;
    let (recycle, _) = mpsc::sync_channel(1);
    Frame {
        generation: 1,
        sequence,
        timeline,
        earned_at: 1000,
        ram,
        valid: [0x8000, 0x40000, 0],
        console: 5,
        recycle,
    }
}

#[test]
fn measured_progress_is_formatted_by_rcheevos() {
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate(7, "M:0xH000000=10"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    let valid = [0x8000, 0x40000, 0];
    assert!(runtime.frame(&ram, &valid, 5).is_empty());
    ram[0] = 3;
    assert!(runtime.frame(&ram, &valid, 5).is_empty());
    ram[0] = 7;
    assert!(runtime.frame(&ram, &valid, 5).is_empty());
    assert_eq!(runtime.measured(), Some((7, "7/10")));
    runtime.reset();
    assert!(runtime.measured().is_none());
}

#[test]
fn indicators_clear_on_reset_and_deactivation_without_awarding() {
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate(7, "0xH000000=1_T:0xH000001=1"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    let valid = [0x8000, 0x40000, 0];
    assert!(runtime.frame(&ram, &valid, 5).is_empty());
    ram[0] = 1;
    assert!(runtime.frame(&ram, &valid, 5).is_empty());
    assert_eq!(runtime.challenges().collect::<Vec<_>>(), vec![7]);
    runtime.reset();
    assert!(runtime.challenges().next().is_none());
    assert!(runtime.measured().is_none());
    runtime.deactivate(7);
    assert!(runtime.challenges().next().is_none());
}

#[test]
fn dropped_frames_and_rewinds_reset_partial_hit_counts() {
    for timeline in [0, 1] {
        let root = tempfile::tempdir().unwrap();
        let store = Arc::new(Mutex::new(Store::open(root.path(), "Player").unwrap()));
        let mut runtime = runtime::Runtime::new().unwrap();
        let a = achievement("0xH000000=1.2.");
        assert!(runtime.activate(a.id, &a.definition));
        let mut playing = Some(Playing {
            generation: 1,
            hash: "hash".into(),
            console: 5,
            runtime,
            achievements: [(7, a)].into(),
            previous: None,
            warned_gap: false,
            left: Default::default(),
            completion: None,
            remote: None,
        });
        let (notices, _) = mpsc::channel();
        let mut unsaved = BTreeMap::new();
        evaluate(frame(1, 0, 0), &mut playing, &store, &notices, &mut unsaved);
        evaluate(frame(2, 0, 1), &mut playing, &store, &notices, &mut unsaved);
        evaluate(
            frame(if timeline == 0 { 4 } else { 3 }, timeline, 1),
            &mut playing,
            &store,
            &notices,
            &mut unsaved,
        );
        assert!(store.lock().unwrap().unlocks.is_empty());
        evaluate(
            frame(5, timeline, 0),
            &mut playing,
            &store,
            &notices,
            &mut unsaved,
        );
        evaluate(
            frame(6, timeline, 1),
            &mut playing,
            &store,
            &notices,
            &mut unsaved,
        );
        evaluate(
            frame(7, timeline, 1),
            &mut playing,
            &store,
            &notices,
            &mut unsaved,
        );
        assert!(store.lock().unwrap().unlocks.contains_key(&7));
    }
}

#[test]
fn a_cached_game_can_earn_and_flush_while_https_is_stalled() {
    struct Stalled {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }
    impl network::Transport for Stalled {
        fn call(&mut self, _: &[(&str, String)]) -> Result<Value, network::Failure> {
            let _ = self.entered.send(());
            let _ = self.release.recv();
            Err(network::Failure::Network)
        }
    }
    let root = configured();
    let rom = root.path().join("Games/GBA/Test.gba");
    std::fs::write(&rom, b"fixture ROM").unwrap();
    let store = Store::open(root.path(), "Player").unwrap();
    let hash = library::hash(&store.dir, &rom, 5).unwrap();
    storage::write(
        &store.dir.join("auth.json"),
        &Auth {
            username: "Player".into(),
            token: "fixture-token".into(),
        },
    )
    .unwrap();
    storage::write(
        &store.dir.join(format!("{hash}.json")),
        &(game(), std::collections::BTreeSet::<u32>::new()),
    )
    .unwrap();
    let (entered, blocked) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let service = started(
        root.path().into(),
        Stalled {
            entered,
            release: wait,
        },
    );
    blocked.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(service.sync_status(), SyncStatus::Syncing);
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    core.load(&rom).unwrap();
    wait_for(|| {
        service
            .take_notice()
            .is_some_and(|n| n.title == "Test game" && n.detail.contains(" achievements unlocked"))
    });
    core.run_frame(ButtonMask(0));
    core.run_frame(ButtonMask(1));
    wait_for(|| service.flush_ready());
    assert!(Store::open(root.path(), "Player")
        .unwrap()
        .unlocks
        .contains_key(&7));
    // No HTTPS response was needed for preparation, evaluation, notification, or flushing.
    drop(release);
}

#[test]
fn disabling_achievements_cannot_hold_up_poweroff() {
    let root = tempfile::tempdir().unwrap();
    let service = started(root.path().into(), Offline);
    wait_for(|| service.flush_ready());
    assert_eq!(service.sync_status(), SyncStatus::Disabled);
}

#[test]
fn unsaved_unlocks_retry_with_the_original_time_after_storage_recovers() {
    let root = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(Store::open(root.path(), "Player").unwrap()));
    let path = store.lock().unwrap().dir.join("unlocks.json");
    std::fs::create_dir(&path).unwrap();
    let mut runtime = runtime::Runtime::new().unwrap();
    let a = achievement("0xH000000=1");
    runtime.activate(a.id, &a.definition);
    let mut playing = Some(Playing {
        generation: 1,
        hash: "hash".into(),
        console: 5,
        runtime,
        achievements: [(7, a)].into(),
        previous: None,
        warned_gap: false,
        left: Default::default(),
        completion: None,
        remote: None,
    });
    let (notices, received) = mpsc::channel();
    let mut unsaved = BTreeMap::new();
    evaluate(frame(1, 0, 0), &mut playing, &store, &notices, &mut unsaved);
    evaluate(frame(2, 0, 1), &mut playing, &store, &notices, &mut unsaved);
    assert_eq!(unsaved.len(), 1);
    assert!(store.lock().unwrap().unlocks.is_empty());
    assert!(!received.try_iter().any(|n| n.kind == NoticeKind::Earned));
    std::fs::remove_dir(path).unwrap();
    retry_unsaved(&mut unsaved, &store, &notices);
    assert!(unsaved.is_empty());
    assert_eq!(
        Store::open(root.path(), "Player").unwrap().unlocks[&7].earned_at,
        1000
    );
    assert!(received.try_iter().any(|n| n.kind == NoticeKind::Earned));
}

#[test]
fn cache_percentage_counts_unique_badges_and_resumes_from_disk() {
    let root = configured();
    let store = Store::open(root.path(), "Player").unwrap();
    let mut data = game();
    let mut second = achievement("0xH000000=2");
    second.id = 8;
    second.badge = "00002".into();
    data.achievements.push(second);
    let (calls, _) = mpsc::channel();
    let mut http = Server { calls };
    let mut queue = badges::Queue::new(&store.dir);
    queue.enqueue(&data);
    queue.enqueue(&data);
    assert_eq!(queue.percent(), 0);
    queue.step(&mut http);
    assert_eq!(queue.percent(), 50);
    queue.step(&mut Offline);
    assert_eq!(queue.percent(), 50); // Failures never count as completed downloads.
    let mut restarted = badges::Queue::new(&store.dir);
    restarted.enqueue(&data);
    assert_eq!(restarted.percent(), 50);
    restarted.step(&mut http);
    assert_eq!(restarted.percent(), 100);
    assert!(!restarted.pending());
}

#[test]
fn rich_presence_tracks_memory_and_clears_invalid_replacements() {
    let mut runtime = runtime::Runtime::new().unwrap();
    assert!(runtime.activate_presence("Display:\n?0xH000000=1?In the castle\nOn the map"));
    let mut ram = vec![0; RAM_SIZE + COVERAGE_SIZE];
    runtime.frame(&ram, &[0x8000, 0x40000, 0x10000], 5);
    assert_eq!(runtime.presence(), "On the map");
    ram[0] = 1;
    runtime.frame(&ram, &[0x8000, 0x40000, 0x10000], 5);
    assert_eq!(runtime.presence(), "In the castle");
    assert!(!runtime.activate_presence("not a valid script"));
    runtime.frame(&ram, &[0x8000, 0x40000, 0x10000], 5);
    assert!(runtime.presence().is_empty());
}

#[test]
fn rich_presence_cache_accepts_old_data_and_retains_new_scripts() {
    let mut value = serde_json::to_value(game()).unwrap();
    value.as_object_mut().unwrap().remove("RichPresencePatch");
    assert!(serde_json::from_value::<Game>(value)
        .unwrap()
        .presence
        .is_empty());
    let mut data = game();
    data.presence = "Display:\nOn the map".into();
    let root = configured();
    let path = root.path().join("game.json");
    storage::write(&path, &data).unwrap();
    assert_eq!(
        storage::read::<Game>(&path).unwrap().presence,
        data.presence
    );
}

#[test]
fn loading_a_game_sends_presence_without_waiting_for_heartbeat() {
    let root = configured();
    let rom = root.path().join("Games/GBA/Test.gba");
    std::fs::write(&rom, b"fixture ROM").unwrap();
    let (calls, requests) = mpsc::channel();
    let service = started(root.path().into(), Server { calls });
    wait_for(|| service.enabled.load(Ordering::Acquire));
    let mut core = service.wrap(Box::<TestCore>::default(), 5, None);
    core.load(&rom).unwrap();
    wait_for(|| requests.try_iter().any(|request| request == "ping"));
}

#[test]
fn null_rich_presence_from_the_service_is_an_empty_script() {
    let mut value = serde_json::to_value(game()).unwrap();
    value["RichPresencePatch"] = Value::Null;
    let parsed = serde_json::from_value::<Game>(value.clone()).unwrap();
    assert!(parsed.presence.is_empty());
    assert_eq!(parsed.achievements.len(), 1);
    value["RichPresencePatch"] = json!(42);
    assert!(serde_json::from_value::<Game>(value).is_err());
}

#[test]
fn unlocking_the_last_achievement_shows_the_game_completed() {
    let root = tempfile::tempdir().unwrap();
    let store = Arc::new(Mutex::new(Store::open(root.path(), "Player").unwrap()));
    let mut runtime = runtime::Runtime::new().unwrap();
    let a = achievement("0xH000000=1");
    runtime.activate(a.id, &a.definition);
    let mut playing = Some(Playing {
        generation: 1,
        hash: "hash".into(),
        console: 5,
        runtime,
        achievements: [(7, a)].into(),
        previous: None,
        warned_gap: false,
        left: [7].into(),
        completion: Some(("Game".into(), None, 1)),
        remote: None,
    });
    let (notices, received) = mpsc::channel();
    let mut unsaved = BTreeMap::new();
    evaluate(frame(1, 0, 0), &mut playing, &store, &notices, &mut unsaved);
    evaluate(frame(2, 0, 1), &mut playing, &store, &notices, &mut unsaved);
    let kinds: Vec<NoticeKind> = received.try_iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [NoticeKind::Earned, NoticeKind::Completed]);
}

#[test]
fn home_console_hashes_skip_dump_headers_like_rcheevos() {
    let root = tempfile::tempdir().unwrap();
    let body: Vec<u8> = (0..0x4000u32).map(|i| (i * 7) as u8).collect();
    let digest = format!("{:x}", md5::compute(&body));
    let mut nes = b"NES\x1a".to_vec();
    nes.resize(16, 0);
    nes.extend_from_slice(&body);
    std::fs::write(root.path().join("a.nes"), &nes).unwrap();
    assert_eq!(
        library::content_hash(&root.path().join("a.nes"), 7).unwrap(),
        digest
    );
    let mut snes = vec![0u8; 512];
    snes.extend_from_slice(&body);
    std::fs::write(root.path().join("a.smc"), &snes).unwrap();
    assert_eq!(
        library::content_hash(&root.path().join("a.smc"), 3).unwrap(),
        digest
    );
    // Mega Drive, Master System and Game Gear carts are hashed whole.
    for (ext, console) in [("md", 1), ("sms", 11), ("gg", 15)] {
        let path = root.path().join(format!("a.{ext}"));
        std::fs::write(&path, &snes).unwrap();
        assert_eq!(
            library::content_hash(&path, console).unwrap(),
            format!("{:x}", md5::compute(&snes)),
            "{ext}"
        );
    }
    for console in [1, 3, 4, 5, 6, 7, 11, 12, 15, 18, 27, 40, 41, 65] {
        assert!(supported_console(console), "{console}");
    }
    assert!(!supported_console(2) && !supported_console(78));
    // A Neo Geo set by its name; a Geolith .neo by its ROM data after the 4 KiB header.
    std::fs::write(root.path().join("mslug.zip"), b"PK").unwrap();
    assert_eq!(
        library::content_hash(&root.path().join("mslug.zip"), 27).unwrap(),
        format!("{:x}", md5::compute(b"mslug"))
    );
    let mut neo = b"NEO\x01".to_vec();
    neo.resize(4096, 0x55);
    neo.extend_from_slice(&body);
    std::fs::write(root.path().join("mslug.neo"), &neo).unwrap();
    assert_eq!(
        library::content_hash(&root.path().join("mslug.neo"), 27).unwrap(),
        digest
    );
    std::fs::write(root.path().join("bad.neo"), &body).unwrap();
    assert!(library::content_hash(&root.path().join("bad.neo"), 27).is_err());
}

struct LoginServer(Value);
impl network::Transport for LoginServer {
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
        assert!(fields.contains(&("r", "login2".into())));
        Ok(self.0.clone())
    }
}

#[test]
fn a_login_keeps_the_token_and_never_the_password() {
    let root = tempfile::tempdir().unwrap();
    let mut server = LoginServer(json!({"Success": true, "User": "Player", "Token": "tok\"en"}));
    login_with(root.path(), &mut server, " Player ", "hunter2").unwrap();
    let path = root.path().join("Config/retroachievements.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("hunter2"), "the password is never written");
    let config = Config::read(&path).unwrap();
    assert!(config.enabled && config.password.is_empty());
    assert_eq!(
        (config.username.as_str(), config.token.as_str()),
        ("Player", "tok\"en")
    );
    let auth: Auth =
        storage::read(&storage::account_dir(root.path(), "player").join("auth.json")).unwrap();
    assert_eq!(auth.token, "tok\"en");
    assert_eq!(account(root.path()).as_deref(), Some("Player"));

    let mut refused = LoginServer(json!({"Success": false, "Error": "Invalid user/password"}));
    assert_eq!(
        login_with(root.path(), &mut refused, "Player", "nope"),
        Err(LoginError::Refused)
    );
    assert_eq!(
        login_with(root.path(), &mut refused, "", "x"),
        Err(LoginError::Refused)
    );
}

#[test]
fn sign_out_removes_every_copy_of_the_token_and_keeps_the_unlocks() {
    let root = tempfile::tempdir().unwrap();
    let mut server = LoginServer(json!({"Success": true, "User": "Player", "Token": "tok"}));
    login_with(root.path(), &mut server, "Player", "hunter2").unwrap();
    let dir = storage::account_dir(root.path(), "Player");
    std::fs::write(dir.join("unlocks.json"), "{}").unwrap();
    assert!(sign_out(root.path()));
    assert!(!root.path().join("Config/retroachievements.toml").exists());
    assert!(!dir.join("auth.json").exists(), "the cached token goes too");
    assert!(
        dir.join("unlocks.json").exists(),
        "unlocks wait for the next sign-in"
    );
    assert_eq!(account(root.path()), None);
    assert!(sign_out(root.path()), "signing out twice is fine");
}

#[test]
fn sign_out_sweeps_every_cached_token_when_the_config_names_none() {
    let root = tempfile::tempdir().unwrap();
    let dir = storage::account_dir(root.path(), " Player ");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("auth.json"), "{}").unwrap();
    std::fs::create_dir_all(root.path().join("Config")).unwrap();
    std::fs::write(
        root.path().join("Config/retroachievements.toml"),
        "not toml [",
    )
    .unwrap();
    assert!(sign_out(root.path()));
    assert!(!dir.join("auth.json").exists());
    assert!(!root.path().join("Config/retroachievements.toml").exists());
}

/// A server whose login answers only once the test lets it.
struct HeldLogin {
    asked: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
}

impl network::Transport for HeldLogin {
    fn call(&mut self, fields: &[(&str, String)]) -> Result<Value, network::Failure> {
        if !fields.contains(&("r", "login2".into())) {
            return Err(network::Failure::Network);
        }
        self.asked.store(true, Ordering::Release);
        while self.held.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(json!({"Success": true, "User": "Player", "Token": "renewed"}))
    }
}

#[test]
fn signing_out_waits_for_the_old_workers_so_none_writes_the_token_back() {
    let root = configured();
    let config = root.path().join("Config/retroachievements.toml");
    std::fs::write(
        &config,
        "enabled = true\nusername = 'Player'\npassword = 'hunter2'\n",
    )
    .unwrap();
    let (asked, held) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(true)),
    );
    let service = started(
        root.path().to_path_buf(),
        HeldLogin {
            asked: asked.clone(),
            held: held.clone(),
        },
    );
    wait_for(|| asked.load(Ordering::Acquire));
    assert_eq!(
        service.sign_out_ready(root.path()),
        None,
        "the login is still out"
    );
    assert!(config.exists(), "nothing goes while a worker runs");
    // The login answers: the worker writes the token, then sees it must stop.
    held.store(false, Ordering::Release);
    let mut gone = None;
    wait_for(|| {
        gone = service.sign_out_ready(root.path());
        gone.is_some()
    });
    assert_eq!(gone, Some(true));
    std::thread::sleep(Duration::from_millis(50));
    let dir = storage::account_dir(root.path(), "Player");
    assert!(!dir.join("auth.json").exists(), "no token was written back");
    assert!(!config.exists(), "no config was written back");
}

#[test]
fn the_shelf_counts_and_the_sheet_follow_server_and_local_unlocks() {
    let root = configured();
    let rom = root.path().join("Games/GBA/Test.gba");
    std::fs::write(&rom, b"fixture ROM").unwrap();
    let store = Mutex::new(Store::open(root.path(), "Player").unwrap());
    let dir = store.lock().unwrap().dir.clone();
    let hash = library::hash(&dir, &rom, 5).unwrap();
    let mut data = game();
    let mut second = achievement("0xH000001=1");
    second.id = 8;
    second.title = "Second".into();
    let mut unofficial = achievement("0xH000002=1");
    unofficial.id = 9;
    unofficial.flags = 5;
    data.achievements.extend([second, unofficial]);
    storage::write(
        &dir.join(format!("{hash}.json")),
        &(&data, BTreeSet::from([7u32])),
    )
    .unwrap();
    let status = Status::default();
    status.table_dirty.store(true, Ordering::Release);
    let mut table = Table::new();
    table.refresh(&dir, &status, &store);
    let progress = status.table.lock().unwrap().get(&rom).copied();
    assert_eq!(
        progress,
        Some(Progress {
            unlocked: 1,
            total: 2
        }),
        "unofficial ones do not count"
    );

    store
        .lock()
        .unwrap()
        .record(Unlock {
            id: 8,
            hash: hash.clone(),
            earned_at: 1,
            synced: false,
        })
        .unwrap();
    status.table_dirty.store(true, Ordering::Release);
    table.built = None;
    table.refresh(&dir, &status, &store);
    assert_eq!(
        status.table.lock().unwrap()[&rom],
        Progress {
            unlocked: 2,
            total: 2
        }
    );

    let sheet = sheet_from(&dir, &rom).unwrap();
    assert_eq!(sheet.title, "Test game");
    let titles: Vec<_> = sheet
        .items
        .iter()
        .map(|i| (i.title.as_str(), i.unlocked))
        .collect();
    assert_eq!(titles, [("Test unlocked", true), ("Second", true)]);
    assert_eq!(
        sheet.progress(),
        Progress {
            unlocked: 2,
            total: 2
        }
    );
    assert!(sheet_from(&dir, &root.path().join("Games/GBA/Unknown.gba")).is_none());
}

#[test]
fn a_login_names_the_account_as_the_server_spells_it() {
    let root = tempfile::tempdir().unwrap();
    let mut server = LoginServer(json!({"Success": true, "User": "Player", "Token": "tok"}));
    let name = login_with(root.path(), &mut server, " player ", "hunter2").unwrap();
    assert_eq!(name, "Player");
    assert_eq!(account(root.path()).as_deref(), Some("Player"));
}

#[test]
fn a_config_turned_off_with_a_token_still_names_its_account_to_sign_out() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("Config/retroachievements.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(
        &config,
        "enabled = false\nusername = 'Player'\ntoken = 'tok'\n",
    )
    .unwrap();
    assert_eq!(account(root.path()).as_deref(), Some("Player"));
    std::fs::write(&config, "enabled = false\nusername = 'Player'\n").unwrap();
    assert_eq!(account(root.path()), None, "nothing to sign out of");
}

#[test]
fn a_token_that_stays_keeps_the_config_so_the_account_can_be_signed_out_again() {
    let root = tempfile::tempdir().unwrap();
    let mut server = LoginServer(json!({"Success": true, "User": "Player", "Token": "tok"}));
    login_with(root.path(), &mut server, "Player", "hunter2").unwrap();
    // Another account's token that cannot be removed: a folder in its place.
    let stuck = storage::account_dir(root.path(), "Other").join("auth.json");
    std::fs::create_dir_all(stuck.join("x")).unwrap();
    assert!(!sign_out(root.path()));
    assert!(root.path().join("Config/retroachievements.toml").exists());
    assert_eq!(account(root.path()).as_deref(), Some("Player"));
    std::fs::remove_dir_all(&stuck).unwrap();
    assert!(sign_out(root.path()));
    assert_eq!(account(root.path()), None);
}

#[test]
fn sign_out_removes_the_tokens_a_sync_set_aside() {
    let root = tempfile::tempdir().unwrap();
    let kept = root
        .path()
        .join("Backups/sync/2026-01-01/Saves/RetroAchievements/0123abcd");
    std::fs::create_dir_all(&kept).unwrap();
    for name in ["auth.json", "auth.json.1767225600", "unlocks.json"] {
        std::fs::write(kept.join(name), "{}").unwrap();
    }
    let save = root.path().join("Backups/sync/2026-01-01/Saves/GBA");
    std::fs::create_dir_all(&save).unwrap();
    std::fs::write(save.join("auth.json"), "a save").unwrap();
    assert!(sign_out(root.path()));
    assert!(!kept.join("auth.json").exists());
    assert!(!kept.join("auth.json.1767225600").exists());
    assert!(kept.join("unlocks.json").exists(), "unlocks stay");
    assert!(
        save.join("auth.json").exists(),
        "only RetroAchievements' folders"
    );
}

#[test]
fn sign_out_counts_account_folders_not_the_files_beside_them() {
    let root = tempfile::tempdir().unwrap();
    let accounts = root.path().join("Saves/RetroAchievements");
    std::fs::create_dir_all(&accounts).unwrap();
    for i in 0..token_sweep::MAX_SWEPT_ACCOUNTS + 10 {
        std::fs::write(accounts.join(format!("file{i}")), "").unwrap();
    }
    let dir = storage::account_dir(root.path(), "Player");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("auth.json"), "{}").unwrap();
    assert!(sign_out(root.path()));
    assert!(!dir.join("auth.json").exists());
}

#[test]
fn a_stuck_shutdown_is_asked_again_until_the_evaluator_is_out() {
    let (controls, controls_rx) = mpsc::channel();
    let (frames, _frame_rx) = mpsc::sync_channel(QUEUE_SIZE);
    let (wake, _wake_rx) = mpsc::sync_channel(1);
    let (_, notices) = mpsc::channel();
    let evaluator_stopped = Arc::new(AtomicBool::new(false));
    let status = Arc::new(Status::default());
    let service = Service {
        controls,
        frames,
        wake,
        notices,
        enabled: Arc::new(AtomicBool::new(true)),
        current: Arc::new(AtomicU64::new(0)),
        flushing: AtomicBool::new(false),
        flushed: Arc::new(AtomicBool::new(true)),
        status: status.clone(),
        stopping: AtomicBool::new(false),
        evaluator_stopped: evaluator_stopped.clone(),
        http_shutdown: Arc::new(AtomicBool::new(false)),
        http_stopped: Arc::new(AtomicBool::new(true)),
    };
    assert!(!service.shutdown_ready());
    assert!(matches!(controls_rx.try_recv(), Ok(Control::Shutdown)));
    // The evaluator could not save an award: it stays, and is asked again.
    status.unsaved.store(true, Ordering::Release);
    assert!(!service.shutdown_ready());
    assert!(matches!(controls_rx.try_recv(), Ok(Control::Shutdown)));
    evaluator_stopped.store(true, Ordering::Release);
    assert!(service.shutdown_ready());
    assert!(controls_rx.try_recv().is_err(), "not once it is out");
}

#[test]
fn sign_out_finds_tokens_whatever_the_folders_are_called() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("saves/retroachievements/0123abcd");
    std::fs::create_dir_all(&live).unwrap();
    std::fs::write(live.join("auth.json"), "{}").unwrap();
    let kept = root
        .path()
        .join("Backups/sync/2026-01-01/SAVES/RetroAchievements/0123abcd");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("AUTH.JSON.1767225600"), "{}").unwrap();
    assert!(sign_out(root.path()));
    assert!(!live.join("auth.json").exists());
    assert!(!kept.join("AUTH.JSON.1767225600").exists());
}

#[test]
fn a_backed_up_folder_already_gone_has_no_token_left() {
    let root = tempfile::tempdir().unwrap();
    assert!(token_sweep::purge_folder(&root.path().join("gone")));
}
