//! Two players on one home console: two consoles over the loopback, the host's pad first and the
//! joiner's second, checked as they go, and the joiner's own save left alone.
mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::app::{App, GameMenu, LinkRow, Phase};
use slot::audio::{Ring, StubSink};
use slot::ble::{BleWant, FakeBle, FakeBleRemote, Heard};
use slot::emu::{CoreState, EmuHandle, Speed};
use slot::link_kind::LinkKind;
use slot::link_net::TcpLink;
use slot::link_radio::{HostAp, RadioRole};
use slot::link_start::{LinkFail, LinkStarter};
use slot::persist::Snapshot;
use slot::same_machine::EVERY;
use slot::session::Session;
use slot::two_players::match_crc;
use slot_input::{Action, Btn};
use slot_retro::{AvInfo, ButtonMask, CoreError, MockCore, RetroCore};
use slot_store::{write_slot_state, Core, Platform, SlotState};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(30);

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < end, "never {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

const RAM: usize = 2048;
const SAVE: usize = 64;

/// The machine of `support/duo_core.rs`, that writes down what the pads press: slot opens one
/// core file at a time. `drift` puts it off.
struct Duo {
    mock: MockCore,
    ram: Vec<u8>,
    save: Vec<u8>,
    pressed: Arc<Mutex<Vec<(u16, u16)>>>,
    drift: Arc<AtomicU32>,
}

impl Duo {
    fn new(from: u8) -> Duo {
        let mut ram = vec![0; RAM];
        ram[0] = from;
        Duo {
            mock: MockCore::new(),
            ram,
            save: vec![0; SAVE],
            pressed: Arc::default(),
            drift: Arc::default(),
        }
    }
}

impl RetroCore for Duo {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.mock.load(rom)
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.run_frame_linked(input, ButtonMask::default());
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.pressed.lock().unwrap().push((p1.0, p2.0));
        let mut print = u32::from_le_bytes(self.ram[..4].try_into().unwrap());
        for (at, pad) in [p1.0, p2.0].into_iter().enumerate() {
            self.save[at] |= pad as u8;
            for byte in pad.to_le_bytes() {
                print = print.wrapping_mul(31).wrapping_add(u32::from(byte) + 1 + at as u32);
            }
        }
        print ^= self.drift.swap(0, Ordering::Relaxed);
        self.ram[..4].copy_from_slice(&print.to_le_bytes());
        self.mock.run_frame(p1);
    }
    fn work_ram(&self) -> Option<&[u8]> {
        Some(&self.ram)
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.mock.video_xrgb8888()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.mock.take_audio()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        // An address in it, as Snes9x 2005's has: never the same on two consoles.
        let here = (&raw const *self as usize as u64).to_le_bytes();
        let mut state = [&self.ram[..], &self.save[..], &here[..]].concat();
        state[4..8].copy_from_slice(&here[..4]);
        Ok(state)
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        if data.len() != RAM + SAVE + 8 {
            return Err(CoreError::State(format!("{} bytes", data.len())));
        }
        self.ram.copy_from_slice(&data[..RAM]);
        self.ram[4..8].fill(0);
        self.save.copy_from_slice(&data[RAM..RAM + SAVE]);
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(self.save.clone())
    }
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.save.copy_from_slice(data);
        Ok(())
    }
    fn av_info(&self) -> AvInfo {
        self.mock.av_info()
    }
}

struct Side {
    emu: EmuHandle,
    pressed: Arc<Mutex<Vec<(u16, u16)>>>,
    drift: Arc<AtomicU32>,
}

fn spawn(core: Box<dyn RetroCore>, rom: PathBuf) -> EmuHandle {
    let emu = EmuHandle::spawn(core, rom, Arc::new(Ring::new(4096)), None, None);
    until("ready", || emu.state() == CoreState::Ready);
    emu
}

fn wires() -> (TcpLink, TcpLink) {
    let port = common::free_port();
    let host = std::thread::spawn(move || TcpLink::host("127.0.0.1", port).unwrap());
    let cancel = slot::link_net::Cancel::new();
    let join = TcpLink::join_until("127.0.0.1", port, WAIT, &cancel).unwrap();
    (host.join().unwrap(), join)
}

/// The host first. The joiner's machine starts off from the host's.
fn pair() -> [Side; 2] {
    let (host, join) = wires();
    let side = |player: u8, wire: TcpLink| {
        let core = Duo::new(100 + player);
        let (pressed, drift) = (core.pressed.clone(), core.drift.clone());
        let emu = spawn(Box::new(core), "duo".into());
        emu.begin_shared(player, Box::new(wire));
        emu.set_speed(Speed::Normal);
        Side { emu, pressed, drift }
    };
    [side(0, host), side(1, join)]
}

fn both_past(sides: &[Side; 2], frames: u64) {
    until("that far", || sides.iter().all(|s| s.emu.linked_frames() >= frames));
}

#[test]
fn the_hosts_pad_is_the_first_and_the_joiners_the_second_on_both_sides() {
    let sides = pair();
    sides[0].emu.set_input(ButtonMask(ButtonMask::A));
    sides[1].emu.set_input(ButtonMask(ButtonMask::B));
    both_past(&sides, 3 * EVERY);
    let logs = sides.each_ref().map(|s| s.pressed.lock().unwrap().clone());
    let both = logs[0].len().min(logs[1].len());
    assert_eq!(logs[0][..both], logs[1][..both], "the two sides played different buttons");
    assert!(logs[0].contains(&(ButtonMask::A, ButtonMask::B)));
    let own = |&(p1, p2): &(u16, u16)| (p1 | ButtonMask::A, p2 | ButtonMask::B) == (ButtonMask::A, ButtonMask::B);
    assert!(logs[0].iter().all(own), "a pad ended up in the other's port");
    assert!(sides.iter().all(|s| !s.emu.split() && !s.emu.link_lost()));
}

#[test]
fn a_machine_gone_astray_is_mended_once_then_the_link_is_given_up() {
    let sides = pair();
    both_past(&sides, EVERY + 10);
    sides[1].drift.store(0xbad, Ordering::Relaxed);
    both_past(&sides, 4 * EVERY);
    assert!(sides.iter().all(|s| !s.emu.split()), "one difference already ended it");
    let logs = sides.each_ref().map(|s| s.pressed.lock().unwrap().len());
    assert!(logs.iter().all(|n| *n as u64 >= 4 * EVERY), "the game stopped: {logs:?}");

    sides[1].drift.store(0xbad, Ordering::Relaxed);
    until("given up", || sides.iter().all(|s| s.emu.split()));
    let [host, join] = sides.each_ref().map(|s| s.emu.snapshot());
    assert!(host.save_ram_trusted() && host.resume_trusted(), "the host stopped saving its game");
    assert!(!join.save_ram_trusted() && !join.resume_trusted(), "the joiner would save the host's game");
}

const AP: HostAp = HostAp { freq_mhz: 5180, bssid: [2, 0, 0, 0, 0, 1] };

/// The three consoles, a core of each, and where its game goes.
const CONSOLES: [(Platform, Core, &str); 3] = [
    (Platform::Nes, Core::Fceumm, "Games/NES/Slug.nes"),
    (Platform::Snes, Core::Snes9x2005, "Games/SNES/Slug.sfc"),
    (Platform::NeoGeo, Core::Geolith, "Games/NEOGEO/Slug.neo"),
];

fn put(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn core_file(core: Core) -> String {
    format!("System/{}", slot::core::dylib_name(core))
}

fn card(rom: &str, state: SlotState) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), rom, &[1; 0x8000]);
    for bios in ["BIOS/neogeo.zip", "BIOS/aes.zip"] {
        put(d.path(), bios, &[1; 0x200]);
    }
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let state = SlotState { clock_set: true, language_picked: true, ..state };
    write_slot_state(d.path(), &state).unwrap();
    d
}

fn heard(root: &Path, platform: Platform, core: Core, rom: &str) -> Heard {
    Heard {
        advert: slot::invite::Advert {
            session: 7,
            game_crc: slot::art::rom::rom_crc(&root.join(rom)).unwrap(),
            core,
            bios_crc: match_crc(root, platform, core),
            kind: LinkKind::Cable,
            freq_mhz: AP.freq_mhz,
            bssid: AP.bssid,
            platform,
        },
        nickname: Some("Dad".into()),
        rssi: -50,
        at: slot::ble::clock(),
    }
}

fn playing(platform: Platform, core: Core, rom: &str) -> (App, TempDir, FakeBleRemote) {
    let d = card(rom, SlotState::default());
    put(d.path(), &core_file(core), b"a core");
    let mut app = App::boot(d.path());
    app.apply(Action::Insert);
    app.set_snapshot(common::StubSnapshot::boxed());
    app.set_core(core);
    app.set_platform(platform);
    app.on_core_ready();
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    assert!(matches!(app.phase(), Phase::Playing { .. }), "{:?} {:?}", app.phase(), app.launch_notice());
    let (ble, remote) = FakeBle::new();
    app.set_ble(Box::new(ble));
    app.set_link_spawn(Box::new(|role, _, held| {
        LinkStarter::spawn_held_with(
            Box::new(|role, _| Ok(matches!(role, RadioRole::Host).then_some(AP))),
            Box::new(|| {}),
            role,
            0,
            Box::new(|_, cancel| {
                while !cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(std::io::ErrorKind::Interrupted.into())
            }),
            held,
        )
    }));
    (app, d, remote)
}

fn join(app: &mut App) {
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::Host)), "{:?}", app.toast());
    app.apply(Action::GbaDown(Btn::Right));
    app.apply(Action::GbaDown(Btn::A));
}

/// [`join`] on an `App` alone, whose game is loaded again with a second pad first.
fn join_alone(app: &mut App) {
    join(app);
    assert_eq!(app.take_link_reload().map(|(stem, _)| stem).as_deref(), Some("Slug"));
    app.link_reload_done();
}

fn failed(app: &App) -> Option<LinkFail> {
    match app.game_menu() {
        Some(GameMenu::Failed { fail, .. }) => Some(fail),
        _ => None,
    }
}

/// `App` alone, `heard` in its ears for a while.
fn listens(app: &mut App, ble: &FakeBleRemote, heard: &Heard) -> Option<LinkFail> {
    for _ in 0..240 {
        if failed(app).is_some() {
            break;
        }
        ble.hear(Heard { at: slot::ble::clock(), ..heard.clone() });
        app.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(2));
    }
    failed(app)
}

#[test]
fn a_host_on_another_build_of_the_core_is_refused_and_says_why() {
    for (platform, core, rom) in CONSOLES {
        let (mut app, d, ble) = playing(platform, core, rom);
        join_alone(&mut app);
        let mut other = heard(d.path(), platform, core, rom);
        other.advert.bios_crc ^= 1;
        assert_eq!(listens(&mut app, &ble, &other), Some(LinkFail::OtherCore), "{platform:?}");
        assert_eq!(app.join_target(), None);
        assert!(!app.link_active());
        // The core that was loaded to join writes its saves elsewhere: the game goes back on its
        // own, with nobody joined.
        app.apply(Action::GbaDown(Btn::A));
        app.update(1.0 / 60.0);
        assert!(!app.game_menu_open());
        assert_eq!(app.take_link_reload().map(|(stem, _)| stem).as_deref(), Some("Slug"), "{platform:?}");
        assert_eq!(app.link_player(), None);
        app.link_reload_done();
        app.update(1.0 / 60.0);
        assert_eq!(app.take_link_reload(), None, "loaded again and again");
    }
}

/// Shut while waiting, or while linked: the guest's core still has to go once the lid opens.
#[test]
fn a_lid_shut_on_a_joiner_brings_its_own_game_back_as_it_opens() {
    for linked in [false, true] {
        let (platform, core, rom) = CONSOLES[2];
        let (mut app, d, ble) = playing(platform, core, rom);
        join_alone(&mut app);
        if linked {
            listens(&mut app, &ble, &heard(d.path(), platform, core, rom));
            assert_eq!(app.link_core(), Some(core));
            app.begin_link(1);
        }
        app.apply(Action::LidClose);
        for _ in 0..10 {
            app.update(1.0 / 60.0);
        }
        assert_eq!(app.take_link_reload(), None);
        app.apply(Action::LidOpen);
        app.update(1.0 / 60.0);
        assert!(matches!(app.phase(), Phase::Playing { .. }));
        assert_eq!(app.take_link_reload().map(|(stem, _)| stem).as_deref(), Some("Slug"), "linked: {linked}");
        assert_eq!(app.link_player(), None);
    }
}

#[test]
fn a_hardcore_game_is_never_loaded_again_for_a_link() {
    let (platform, core, rom) = CONSOLES[0];
    let d = card(rom, SlotState { ra_hardcore: true, ..SlotState::default() });
    let mut app = App::boot(d.path());
    app.apply(Action::Insert);
    app.set_snapshot(common::StubSnapshot::boxed());
    app.set_core(core);
    app.set_platform(platform);
    app.on_core_ready();
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    assert!(matches!(app.phase(), Phase::Playing { .. }) && !app.may_load_state());
    app.apply(Action::GameMenu);
    assert!(!app.game_menu_open());
    assert_eq!(app.toast(), Some(slot_ui::Toast::HardcoreBlocked));
    assert_eq!(app.take_link_reload(), None);
}

#[test]
fn a_host_on_the_other_core_of_the_console_is_joined_on_that_core() {
    let (platform, core, rom) = CONSOLES[1];
    let (mut app, d, ble) = playing(platform, core, rom);
    put(d.path(), &core_file(Core::Snes9x), b"the other core");
    join_alone(&mut app);
    let other = heard(d.path(), platform, Core::Snes9x, rom);
    assert_eq!(listens(&mut app, &ble, &other), None);
    assert_eq!(app.link_core(), Some(Core::Snes9x));
    assert_eq!(app.take_link_reload().map(|(stem, _)| stem).as_deref(), Some("Slug"));
    assert_eq!(app.link_player(), Some(1));
}

#[test]
fn another_game_is_waited_past_then_named() {
    let (platform, core, rom) = CONSOLES[1];
    let (mut app, d, ble) = playing(platform, core, rom);
    join_alone(&mut app);
    let mut other = heard(d.path(), platform, core, rom);
    other.advert.game_crc ^= 1;
    assert_eq!(listens(&mut app, &ble, &other), None, "the friend had no time to host this one");
    for _ in 0..31 {
        ble.hear(Heard { at: slot::ble::clock(), ..other.clone() });
        app.update(1.0);
    }
    assert_eq!(failed(&app), Some(LinkFail::OtherGame));
}

#[test]
fn hosting_says_the_console_the_core_and_its_build() {
    for (platform, core, rom) in CONSOLES {
        let (app, d, ble) = playing(platform, core, rom);
        let root = d.path().to_owned();
        std::fs::remove_file(root.join("Cache/art/crc.txt")).ok();
        let mut s = app;
        s.apply(Action::GameMenu);
        s.apply(Action::GbaDown(Btn::A));
        // The game is loaded again with a second pad before the radio comes up.
        assert_eq!(s.take_link_reload().map(|(stem, _)| stem).as_deref(), Some("Slug"));
        assert_eq!(s.link_player(), Some(0));
        s.link_reload_done();
        until("advertised", || {
            s.update(1.0 / 60.0);
            matches!(ble.wants().last(), Some(BleWant::Advertise { .. }))
        });
        let Some(BleWant::Advertise { advert, .. }) = ble.wants().last().cloned() else {
            unreachable!();
        };
        let advert = slot::invite::decode(&advert).unwrap();
        let want = heard(&root, platform, core, rom).advert;
        assert_eq!((advert.platform, advert.core), (platform, core));
        assert_eq!((advert.game_crc, advert.bios_crc), (want.game_crc, want.bios_crc));
    }
}

fn built_core() -> &'static Path {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("duo_core.{}", std::env::consts::DLL_EXTENSION));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/duo_core.rs");
        let built = std::process::Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "cdylib", "--crate-name", "duo", "-o"])
            .args([&out, &source])
            .status();
        assert!(built.expect("rustc").success());
        out
    })
}

/// The whole way, on a real core file: the joiner's Session finds the host, plays its machine
/// with the second pad, and comes back to its own game with its own save.
#[test]
fn a_joiner_plays_the_hosts_game_and_finds_its_own_save_as_it_was() {
    let _alone = common::core_lock();
    for (platform, core, rom) in CONSOLES {
        let playing = SlotState {
            cart: Some("Slug".into()),
            cart_platform: Some(platform),
            ..SlotState::default()
        };
        let d = card(rom, playing);
        let root = d.path();
        put(root, &core_file(core), &std::fs::read(built_core()).unwrap());
        let sav = format!("Saves/{}/Slug.sav", platform.dir_name());
        // Where this core writes the save it makes by itself.
        let nv = match core {
            Core::Geolith => "Saves/NEOGEO/Slug.nv",
            _ => "Saves/Slug.nv",
        };
        let mine = [0x40u8; 64];
        put(root, &sav, &mine);

        let host = spawn(Box::new(Duo::new(9)), root.join(rom));

        let mut s = Session::boot_with(root.to_owned(), Box::new(StubSink::new()));
        let mut now = 0;
        let mut step = |s: &mut Session, events: &[slot_input::RawEvent]| {
            now += 16;
            s.feed(events.iter().copied(), now);
            s.update(1.0 / 60.0);
            std::thread::sleep(Duration::from_millis(1));
        };
        let ready = |s: &Session| {
            matches!(s.app().phase(), Phase::Playing { .. })
                && s.emu().map(EmuHandle::state) == Some(CoreState::Ready)
        };
        until("in play", || {
            step(&mut s, &[]);
            ready(&s)
        });
        assert_eq!(s.app().core(), core);
        let (ble, remote) = FakeBle::new();
        s.app_mut().set_ble(Box::new(ble));
        let port = common::free_port();
        s.app_mut().set_link_spawn(Box::new(move |role, _, held| {
            LinkStarter::spawn_held_with(
                Box::new(|_, _| Ok(None)),
                Box::new(|| {}),
                role,
                0,
                Box::new(move |_, cancel| TcpLink::join_until("127.0.0.1", port, WAIT, cancel)),
                held,
            )
        }));
        let wire = std::thread::spawn(move || TcpLink::host("127.0.0.1", port).unwrap());
        join(s.app_mut());
        let advert = heard(root, platform, core, rom);
        until("linked", || {
            remote.hear(Heard { at: slot::ble::clock(), ..advert.clone() });
            step(&mut s, &[]);
            s.app().link_active()
        });
        host.begin_shared(0, Box::new(wire.join().unwrap()));
        host.set_input(ButtonMask(ButtonMask::START));
        host.set_speed(Speed::Normal);
        until("back in the game", || {
            step(&mut s, &[]);
            !s.app().game_menu_open()
        });
        step(&mut s, &[slot_input::RawEvent::Down(Btn::B)]);
        until("two checks in", || {
            step(&mut s, &[]);
            host.linked_frames() > 3 * EVERY && s.emu().is_some_and(|e| e.linked_frames() > 3 * EVERY)
        });
        assert!(s.app().link_active() && !host.split(), "{platform:?}: {:?}", s.app().toast());
        let hosts = host.snapshot().save_ram().unwrap();
        assert_ne!(hosts[0], 0, "{platform:?}: the host's pad never reached the first port");
        assert_ne!(hosts[1], 0, "{platform:?}: the joiner's pad never reached the second port");
        assert_ne!(hosts[0], hosts[1]);

        step(&mut s, &[slot_input::RawEvent::Up(Btn::B)]);
        host.end_link();
        until("back on its own", || {
            step(&mut s, &[]);
            !s.app().link_active() && ready(&s) && s.app().link_player().is_none()
        });
        until("its own save again", || {
            step(&mut s, &[]);
            let own = s.emu().filter(|_| ready(&s)).and_then(|e| e.snapshot().save_ram());
            own.is_some_and(|now| now == mine)
        });
        // Its own core wrote this one before the link, and the host's went elsewhere.
        assert_eq!(std::fs::read(root.join(nv)).unwrap()[..64], mine, "{platform:?}: the core left the host's save on the card");
        s.app_mut().apply(Action::Eject);
        until("back on the shelf", || {
            step(&mut s, &[]);
            matches!(s.app().phase(), Phase::Shelf)
        });
        assert_eq!(std::fs::read(root.join(&sav)).unwrap(), mine, "{platform:?}: the host's save over the joiner's");
    }
}
