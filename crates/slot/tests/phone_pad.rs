//! A phone as player 2's pad: its small server on a real socket, then in a game.
mod common;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::app::{App, Phase};
use slot::audio::StubSink;
use slot::emu::{CoreState, EmuHandle};
use slot::persist::Snapshot;
use slot::phone_pad::PhonePad;
use slot::session::Session;
use slot::wifi::{Fake, Wifi};
use slot_input::{Action, Btn, RawEvent};
use slot_retro::ButtonMask;
use slot_store::{write_slot_state, Core, Platform, SlotState};
use slot_ui::{QuickRow, QuickValue};

const A: u16 = ButtonMask::A;
const START: u16 = ButtonMask::START;

fn open() -> PhonePad {
    PhonePad::open(Ipv4Addr::LOCALHOST, &[0], Platform::Nes).unwrap()
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "never {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn connect(address: &str) -> TcpStream {
    let s = TcpStream::connect(address).unwrap();
    s.set_nodelay(true).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s
}

fn ask(address: &str, head: &str) -> String {
    let mut s = connect(address);
    s.write_all(head.as_bytes()).unwrap();
    let mut got = Vec::new();
    let _ = s.read_to_end(&mut got);
    String::from_utf8_lossy(&got).into_owned()
}

/// A phone's page that asks for the pad with `code`: its connection, and the word it gets.
fn join(address: &str, code: &str) -> (TcpStream, String) {
    let mut s = connect(address);
    write!(
        s,
        "GET /pad?code={code} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n\
         Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    )
    .unwrap();
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    // The answer RFC 6455 gives for this key.
    assert!(head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head}");
    let mut start = [0; 2];
    s.read_exact(&mut start).unwrap();
    assert_eq!(start[0], 0x81);
    let mut word = vec![0; usize::from(start[1])];
    s.read_exact(&mut word).unwrap();
    (s, String::from_utf8(word).unwrap())
}

fn frame(mask: u16) -> [u8; 8] {
    let [low, high] = mask.to_le_bytes();
    [0x82, 0x82, 9, 8, 7, 6, low ^ 9, high ^ 8]
}

fn pressed(pad: &PhonePad) -> Option<u16> {
    pad.pressed().map(|m| m.0)
}

#[test]
fn only_the_pad_is_served() {
    let pad = open();
    let at = pad.address();
    let get = |path: &str| ask(at, &format!("GET {path} HTTP/1.1\r\nHost: {at}\r\n\r\n"));
    let page = get("/");
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("default-src 'none'"));
    assert!(!page.contains(pad.code()), "the page tells the code");
    assert!(get("/pixel.ttf").starts_with("HTTP/1.1 200"));
    for path in ["/api/fs", "/api/games", "/api/bag", "/api/nas", "/index.html", "/../Config/slot.toml", "//", "/Saves"] {
        assert!(get(path).starts_with("HTTP/1.1 404"), "{path}");
    }
    assert!(get("/pad").starts_with("HTTP/1.1 400"));
    let post = ask(at, &format!("POST / HTTP/1.1\r\nHost: {at}\r\n\r\n"));
    assert!(post.starts_with("HTTP/1.1 404"));
    let other = ask(at, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n");
    assert!(other.starts_with("HTTP/1.1 403"));
    let foreign = ask(
        at,
        &format!(
            "GET /pad?code={} HTTP/1.1\r\nHost: {at}\r\nOrigin: http://evil.example\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: x\r\n\r\n",
            pad.code()
        ),
    );
    assert!(foreign.starts_with("HTTP/1.1 403"));
    assert_eq!(pressed(&pad), None);
}

#[test]
fn a_phone_plays_alone_until_it_leaves() {
    let pad = open();
    let wrong = if pad.code() == "0000" { "0001" } else { "0000" };
    assert_eq!(join(pad.address(), wrong).1, "wrong");
    assert_eq!(pressed(&pad), None);
    let (mut phone, word) = join(pad.address(), pad.code());
    assert_eq!(word, "nes");
    assert!(pad.connected());
    assert_eq!(join(pad.address(), pad.code()).1, "busy");
    phone.write_all(&frame(A | START)).unwrap();
    until("pressed", || pressed(&pad) == Some(A | START));
    phone.shutdown(Shutdown::Both).unwrap();
    let left = Instant::now();
    until("let go", || pressed(&pad).is_none());
    assert!(left.elapsed() < Duration::from_millis(500), "{:?}", left.elapsed());
    assert_eq!(join(pad.address(), pad.code()).1, "nes", "it cannot come back");
}

#[test]
fn a_phone_gone_silent_holds_nothing_half_a_second_later() {
    let pad = open();
    let (mut phone, _) = join(pad.address(), pad.code());
    phone.write_all(&frame(A)).unwrap();
    until("pressed", || pressed(&pad) == Some(A));
    let quiet = Instant::now();
    until("let go", || pressed(&pad) == Some(0));
    assert!(quiet.elapsed() < Duration::from_millis(500), "{:?}", quiet.elapsed());
    phone.write_all(&frame(A)).unwrap();
    until("pressed again", || pressed(&pad) == Some(A));
}

#[test]
fn a_broken_packet_lets_go_and_ends_that_phone_only() {
    let pad = open();
    let flood = frame(A).repeat(2000);
    let broken: [&[u8]; 6] = [
        b"hello, console",
        &[0x82, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        &[0x82, 0x02, 0, 1],
        &[0x02, 0x82, 0, 0, 0, 0, 0, 1],
        &[0x88, 0x80, 0, 0, 0, 0],
        &flood,
    ];
    for bytes in broken {
        let (mut phone, word) = join(pad.address(), pad.code());
        assert_eq!(word, "nes");
        phone.write_all(&frame(A)).unwrap();
        until("pressed", || pressed(&pad) == Some(A));
        let _ = phone.write_all(bytes);
        let sent = Instant::now();
        // The game's side answers at once, whatever comes.
        until("let go", || {
            let asked = Instant::now();
            let now = pad.pressed();
            assert!(asked.elapsed() < Duration::from_millis(20), "the game waited");
            now.is_none()
        });
        assert!(sent.elapsed() < Duration::from_millis(500), "{bytes:x?}");
    }
}

#[test]
fn idle_connections_leave_room_again() {
    let pad = open();
    let idle: Vec<_> = (0..12).map(|_| connect(pad.address())).collect();
    std::thread::sleep(Duration::from_millis(2300));
    assert_eq!(join(pad.address(), pad.code()).1, "nes");
    drop(idle);
}

/// From the bytes leaving the phone to the game's side seeing them. `--nocapture` prints it.
#[test]
fn a_press_is_there_within_a_frame() {
    let pad = open();
    let (mut phone, _) = join(pad.address(), pad.code());
    let mut took: Vec<Duration> = (0..1000u16)
        .map(|n| {
            let mask = if n % 2 == 0 { A } else { START };
            pad.pressed();
            let sent = Instant::now();
            phone.write_all(&frame(mask)).unwrap();
            while pressed(&pad) != Some(mask) {
                std::hint::spin_loop();
            }
            let took = sent.elapsed();
            // As fast as a page may send, or it would be put out.
            std::thread::sleep(Duration::from_millis(3).saturating_sub(took));
            took
        })
        .collect();
    took.sort();
    println!("press to game: median {:?}, 99% {:?}, worst {:?}", took[500], took[990], took[999]);
    assert!(took[500] < Duration::from_millis(16));
}

struct Home {
    app: App,
    log: Arc<Mutex<Vec<String>>>,
    _card: tempfile::TempDir,
}

fn card(platform: Platform, rom: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for dir in ["Games", "Config", "System"] {
        std::fs::create_dir_all(d.path().join(dir)).unwrap();
    }
    let rom = d.path().join(rom);
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(rom, [1; 0x8000]).unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
    let state = SlotState {
        clock_set: true,
        language_picked: true,
        cart: Some("Slug".into()),
        cart_platform: Some(platform),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    d
}

fn wire(a: &mut App) -> Arc<Mutex<Vec<String>>> {
    let fake = Fake::joined();
    let log = fake.log.clone();
    a.set_wifi(Wifi::inline(Box::new(fake)));
    a.set_phone_open(Arc::new(|_, platform| PhonePad::open(Ipv4Addr::LOCALHOST, &[0], platform)));
    log
}

fn game(core: Core, platform: Platform, rom: &str) -> Home {
    let d = card(platform, rom);
    let mut a = App::boot(d.path());
    a.set_snapshot(common::StubSnapshot::boxed());
    a.on_core_ready();
    a.set_core(core);
    a.set_platform(platform);
    let log = wire(&mut a);
    let mut home = Home { app: a, log, _card: d };
    home.run(3.0);
    assert!(matches!(home.app.phase(), Phase::Playing { .. }));
    home
}

fn nes() -> Home {
    game(Core::Fceumm, Platform::Nes, "Games/NES/Slug.nes")
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn to_row(a: &mut App) {
    a.apply(Action::QuickMenu);
    common::reach(a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    common::reach(a, QuickRow::PhonePad, |a| a.in_game_menu(), |a| press(a, Btn::Down));
}

impl Home {
    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds * 20.0) as u32 {
            self.app.update(0.05);
        }
    }

    fn count(&self, what: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|l| *l == what).count()
    }

    fn turn_on(&mut self) {
        to_row(&mut self.app);
        press(&mut self.app, Btn::A);
        self.run(6.0);
        assert!(self.app.phone_pad().is_some(), "never listened");
    }
}

#[test]
fn the_wifi_is_up_only_while_the_option_is_on() {
    let mut home = nes();
    home.run(10.0);
    assert!(!home.app.phone_is_on());
    assert_eq!(home.count("start"), 0, "a game turned the Wi-Fi on by itself");
    home.turn_on();
    assert_eq!(home.count("start"), 1);
    assert_eq!(home.app.quick_value(QuickRow::PhonePad), Some(QuickValue::On));
    let old = home.app.phone_pad().unwrap().address().to_string();
    let view = home.app.pair_view().unwrap();
    let said: Vec<_> = view.lines.iter().map(|(_, t)| t.as_str()).collect();
    assert!(said.contains(&old.as_str()) && said.contains(&home.app.phone_pad().unwrap().code()));

    // Back to the game: it stays on. Then off from its page.
    press(&mut home.app, Btn::B);
    home.app.apply(Action::QuickMenu);
    home.run(1.0);
    assert!(home.app.phone_is_on() && home.app.wifi().held);
    to_row(&mut home.app);
    press(&mut home.app, Btn::A);
    assert!(home.app.phone_page_shown());
    press(&mut home.app, Btn::A);
    home.run(1.0);
    assert!(!home.app.phone_is_on() && !home.app.wifi().held);
    assert_eq!(home.count("stop"), 1, "the Wi-Fi outlived the option");
    until("closed", || TcpStream::connect(&old).is_err());
}

#[test]
fn it_ends_with_the_game() {
    let mut home = nes();
    home.turn_on();
    home.app.apply(Action::Eject);
    home.app.update(0.05);
    assert!(!home.app.phone_is_on());
}

#[test]
fn it_ends_when_a_link_starts_or_its_core_closes() {
    let mut home = nes();
    home.turn_on();
    home.app.begin_link(0);
    home.app.update(0.05);
    assert!(!home.app.phone_is_on());
    let mut home = nes();
    home.turn_on();
    home.app.core_closed();
    assert!(!home.app.phone_is_on());
}

#[test]
fn a_game_for_one_is_not_offered_a_phone() {
    let home = game(Core::Gambatte, Platform::Gb, "Games/GB/Slug.gb");
    assert!(home.app.in_game_hidden().contains(&QuickRow::PhonePad));
    assert!(!nes().app.in_game_hidden().contains(&QuickRow::PhonePad));
}

/// The option asked for on a network that gives no address, until the flag is lowered.
fn no_address() -> (Home, Arc<AtomicBool>) {
    let mut home = nes();
    let fake = Fake::joined();
    let no_lease = fake.no_lease.clone();
    no_lease.store(true, Ordering::SeqCst);
    home.app.set_wifi(Wifi::inline(Box::new(fake)));
    to_row(&mut home.app);
    press(&mut home.app, Btn::A);
    (home, no_lease)
}

/// Measured on an RG34XX SP: 79 s, when the first of two access points never lets it in.
#[test]
fn a_slow_network_is_waited_for() {
    let (mut home, no_lease) = no_address();
    home.run(80.0);
    assert!(home.app.phone_is_on(), "gave up on a network still on its way");
    no_lease.store(false, Ordering::SeqCst);
    home.run(10.0);
    assert!(home.app.phone_pad().is_some(), "never listened");
}

#[test]
fn a_network_that_never_comes_is_told() {
    let (mut home, _no_lease) = no_address();
    home.run(125.0);
    assert!(!home.app.phone_is_on());
    assert_eq!(home.app.pair_view().unwrap().lines[1].1, "Wi-Fi first");
}

#[test]
fn with_the_wifi_turned_off_it_says_so_and_leaves_it_off() {
    let mut home = nes();
    home.app.set_wifi_off(true);
    to_row(&mut home.app);
    press(&mut home.app, Btn::A);
    home.run(1.0);
    assert!(!home.app.phone_is_on());
    assert_eq!(home.count("start"), 0);
    let view = home.app.pair_view().unwrap();
    assert_eq!(view.url, None);
    assert_eq!(view.lines[1].1, "Wi-Fi first");
}

/// The whole way on a real core file, whose save keeps what each port pressed.
#[test]
fn a_phone_plays_the_second_port_until_a_real_gamepad_comes() {
    let _alone = common::core_lock();
    let d = card(Platform::Nes, "Games/NES/Slug.nes");
    let core = d.path().join("System").join(slot::core::dylib_name(Core::Fceumm));
    std::fs::copy(common::duo_core("phone"), core).unwrap();
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    wire(s.app_mut());
    let mut now = 0;
    let mut step = |s: &mut Session, events: &[RawEvent]| {
        now += 16;
        s.feed(events.iter().copied(), now);
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    };
    let ports = |s: &Session| {
        let save = s.emu().and_then(|e| e.snapshot().save_ram()).unwrap();
        (save[0], save[1])
    };
    until("in play", || {
        step(&mut s, &[]);
        matches!(s.app().phase(), Phase::Playing { .. }) && s.emu().map(EmuHandle::state) == Some(CoreState::Ready)
    });
    to_row(s.app_mut());
    press(s.app_mut(), Btn::A);
    until("listening", || {
        step(&mut s, &[]);
        s.app().phone_pad().is_some()
    });
    s.app_mut().apply(Action::QuickMenu);
    let pad = s.app().phone_pad().unwrap();
    let (mut phone, _) = join(pad.address(), pad.code());
    until("the second port pressed", || {
        phone.write_all(&frame(START)).unwrap();
        std::thread::sleep(Duration::from_millis(4));
        step(&mut s, &[]);
        ports(&s) == (0, START as u8)
    });
    assert!(s.app().second_pad_plays(), "Player 1 is not offered");

    // A real gamepad: what the phone presses from now on counts for nothing.
    s.set_second_pad(Some(ButtonMask(ButtonMask::UP)));
    let mut frames = 0;
    until("the gamepad instead", || {
        phone.write_all(&frame(ButtonMask::SELECT)).unwrap();
        std::thread::sleep(Duration::from_millis(4));
        step(&mut s, &[]);
        frames += 1;
        frames > 60 && ports(&s).1 & ButtonMask::UP as u8 != 0
    });
    assert_eq!(ports(&s), (0, (START | ButtonMask::UP) as u8), "the phone still plays");
    to_row(s.app_mut());
    press(s.app_mut(), Btn::A);
    let view = s.app().pair_view().unwrap();
    assert_eq!(view.lines.last().unwrap().1, "Controller plays");
}
