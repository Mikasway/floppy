//! gpSP linked with RetroArch, against a made-up host on this machine. No RetroArch runs here.

mod common;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use common::slow_net::{through, Net};
use slot::app::{App, GameMenu, KeyboardFor, LinkRow};
use slot::link_net::Cancel;
use slot::link_packet::MAX_REFUSED;
use slot::link_start::LinkFail;
use slot::ra_link::{
    find_by, join, look_around, parse_address, read_answer, Player, RaFail, RaLink, CORE, CORE_LINK, MAX_PACKET,
};
use slot::wifi::{Backend, Fake, Saved, Scanned, Status, Wifi};
use slot_input::{Action, Btn};
use slot_retro::LinkChannel;
use slot_store::Core;
use tempfile::TempDir;

const BAIL: Duration = Duration::from_secs(8);
const CRC: u32 = 0xCAFE_F00D;

const NAK: u32 = 1;
const DISCONNECT: u32 = 2;
const NETPACKET: u32 = 0x48;
const PING: u32 = 0x1100;
const PONG: u32 = 0x1101;

fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|w| w.to_be_bytes()).collect()
}

fn field(name: &str) -> Vec<u8> {
    let mut f = name.as_bytes().to_vec();
    f.resize(32, 0);
    f
}

fn packet(from: u32, body: &[u8]) -> Vec<u8> {
    [words(&[NETPACKET, body.len() as u32, from]), body.to_vec()].concat()
}

/// What the made-up host says at each step.
#[derive(Clone)]
struct Host {
    magic: &'static [u8; 4],
    salt: u32,
    protocol: u32,
    core: &'static str,
    version: &'static str,
    crc: u32,
    info: bool,
    client: u32,
    save: usize,
    plays: bool,
    /// Sent before the mode, which a real host may well do with its settings.
    chatter: Vec<u8>,
}

impl Default for Host {
    fn default() -> Host {
        Host {
            magic: b"RANP",
            salt: 0,
            protocol: 8,
            core: CORE,
            version: CORE_LINK,
            crc: CRC,
            info: true,
            client: 1,
            save: 0,
            plays: true,
            chatter: [words(&[0x2000, 4, 1, 0x2001, 8, 0, 0]), words(&[PING, 0])].concat(),
        }
    }
}

struct Heard {
    nick: String,
    crc: u32,
    core: String,
    version: String,
}

fn read(s: &mut TcpStream, len: usize) -> Option<Vec<u8>> {
    let mut b = vec![0; len];
    s.read_exact(&mut b).ok()?;
    Some(b)
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|b| *b == 0).expect("a name with no end");
    String::from_utf8(b[..end].to_vec()).unwrap()
}

impl Host {
    /// The host's half of the handshake, `None` once the other side leaves.
    fn shake(&self, s: &mut TcpStream) -> Option<Heard> {
        let hello = read(s, 24)?;
        assert_eq!(&hello[..4], b"RANP");
        assert_eq!(word(&hello, 8), 0, "it offered a compression it does not have");
        assert!(word(&hello, 12) >= 8 && word(&hello, 16) <= 8, "it does not speak protocol 8");
        s.write_all(self.magic).ok()?;
        s.write_all(&words(&[8 << 15 | 4, 0, self.salt, self.protocol, 77])).ok()?;
        let nick = read(s, 40)?;
        assert_eq!((word(&nick, 0), word(&nick, 4)), (0x20, 32));
        s.write_all(&[words(&[0x20, 32]), field("PC")].concat()).ok()?;
        let info = match self.info {
            true => [words(&[0x22, 68, self.crc]), field(self.core), field(self.version)].concat(),
            false => words(&[0x22, 0]),
        };
        s.write_all(&info).ok()?;
        let info = read(s, 76)?;
        assert_eq!((word(&info, 0), word(&info, 4)), (0x22, 68));
        let len = 184 + self.save;
        s.write_all(&words(&[0x23, len as u32, 1234, self.client])).ok()?;
        s.write_all(&vec![0; len - 8]).ok()?;
        let play = read(s, 12)?;
        assert_eq!((word(&play, 0), word(&play, 4)), (0x25, 4));
        s.write_all(&self.chatter).ok()?;
        let mode = match self.plays {
            true => [words(&[0x26, 60, 1235, 3 << 30 | self.client, 0]), vec![0; 48]].concat(),
            false => words(&[0x27, 4, 0]),
        };
        s.write_all(&mode).ok()?;
        Some(Heard {
            nick: text(&nick[8..]),
            crc: word(&info, 8),
            core: text(&info[12..44]),
            version: text(&info[44..]),
        })
    }

    /// Waits for one player, shakes hands, then does `after`.
    fn open<T: Send + 'static>(
        self,
        after: impl FnOnce(TcpStream, Heard) -> T + Send + 'static,
    ) -> (SocketAddrV4, JoinHandle<Option<T>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(at) = listener.local_addr().unwrap() else {
            unreachable!()
        };
        let host = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(BAIL)).unwrap();
            let heard = self.shake(&mut s)?;
            Some(after(s, heard))
        });
        (at, host)
    }
}

fn me() -> Player {
    Player {
        crc: CRC,
        nick: "Mika".into(),
    }
}

fn joined(at: SocketAddrV4) -> RaLink {
    join(at, &me(), &Cancel::new()).unwrap_or_else(|e| panic!("no link: {e:?}"))
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + BAIL;
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn next(link: &mut RaLink) -> Vec<u8> {
    let mut got = None;
    until("a packet", || {
        got = link.try_recv();
        got.is_some()
    });
    got.unwrap()
}

/// The next command that is not a ping.
fn command(s: &mut TcpStream) -> (u32, usize) {
    loop {
        let head = read(s, 8).expect("the console left");
        if word(&head, 0) != PING {
            return (word(&head, 0), word(&head, 4) as usize);
        }
    }
}

#[test]
fn packets_go_both_ways_after_the_handshake() {
    let (at, host) = Host::default().open(|mut s, heard| {
        s.write_all(&packet(0, b"from the pc")).unwrap();
        s.write_all(&packet(0, &vec![7; MAX_PACKET])).unwrap();
        // The answer to the ping of the handshake was read before the mode was sent.
        let mut got = Vec::new();
        while got.len() < 2 {
            match command(&mut s) {
                (PONG, 0) => {}
                (NETPACKET, len) => {
                    let body = read(&mut s, len + 4).unwrap();
                    assert_eq!(word(&body, 0), 0, "not sent to the host");
                    got.push(body[4..].to_vec());
                }
                other => panic!("{other:x?}"),
            }
        }
        (heard, got)
    });
    let mut link = joined(at);
    link.send(0, b"one");
    link.send(0, b"");
    link.send(0, b"two");
    assert_eq!(next(&mut link), b"from the pc");
    assert_eq!(next(&mut link), vec![7; MAX_PACKET]);
    let (heard, got) = host.join().unwrap().unwrap();
    assert_eq!(got, [b"one".to_vec(), b"two".to_vec()]);
    assert_eq!((heard.nick.as_str(), heard.crc), ("Mika", CRC));
    assert_eq!((heard.core.as_str(), heard.version.as_str()), ("gpSP", "gpSP v1.0"));
}

#[test]
fn each_refusal_says_which_one_it_was() {
    let base = Host::default;
    for (what, host, want) in [
        ("a password", Host { salt: 9, ..base() }, RaFail::Password),
        ("a full host", Host { magic: b"FULL", ..base() }, RaFail::Refused),
        ("a banned player", Host { magic: b"DENY", ..base() }, RaFail::Refused),
        ("not RetroArch", Host { magic: b"HTTP", ..base() }, RaFail::Absent),
        ("an old protocol", Host { protocol: 5, ..base() }, RaFail::Version),
        ("a newer protocol", Host { protocol: 9, ..base() }, RaFail::Version),
        ("another core", Host { core: "mGBA", ..base() }, RaFail::Core),
        ("another gpSP", Host { version: "gpSP v2.0", ..base() }, RaFail::Version),
        ("another game", Host { crc: 1, ..base() }, RaFail::Game),
        ("no game", Host { info: false, ..base() }, RaFail::Game),
        ("a second player", Host { client: 2, ..base() }, RaFail::Refused),
        ("no core packets", Host { save: 32768, ..base() }, RaFail::Version),
        ("no seat", Host { plays: false, ..base() }, RaFail::Refused),
        ("a hang up", Host { chatter: words(&[NAK, 0]), ..base() }, RaFail::Refused),
    ] {
        let (at, _host) = host.open(|_, _| ());
        let got = join(at, &me(), &Cancel::new()).err();
        assert_eq!(got, Some(want), "{what}");
    }
}

#[test]
fn a_host_that_cannot_read_its_game_or_is_paused_is_joined() {
    for host in [
        Host { crc: 0, ..Host::default() },
        Host { client: 1 << 31 | 1, ..Host::default() },
        Host { core: "GPSP", ..Host::default() },
    ] {
        let (at, _host) = host.open(|s, _| s);
        joined(at);
    }
}

#[test]
fn nobody_there_is_absent_and_a_public_address_is_never_tried() {
    let port = common::free_port();
    let here = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    assert_eq!(join(here, &me(), &Cancel::new()).err(), Some(RaFail::Absent));
    let began = Instant::now();
    let public = SocketAddrV4::new(Ipv4Addr::new(203, 0, 113, 7), 55435);
    assert_eq!(join(public, &me(), &Cancel::new()).err(), Some(RaFail::Absent));
    assert!(began.elapsed() < Duration::from_millis(500), "it reached for the internet");
}

#[test]
fn a_mute_host_can_be_given_up_on() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(at) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let cancel = Cancel::new();
    let stop = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        stop.cancel();
    });
    let began = Instant::now();
    assert_eq!(join(at, &me(), &cancel).err(), Some(RaFail::Cancelled));
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[test]
fn both_ends_say_when_they_leave() {
    let (at, host) = Host::default().open(|mut s, _| {
        let left = loop {
            match command(&mut s) {
                (PONG, 0) => {}
                other => break other,
            }
        };
        s.write_all(&words(&[DISCONNECT, 0])).unwrap();
        left
    });
    let mut link = joined(at);
    assert!(!link.is_closed() && !link.peer_ended());
    link.send_end();
    assert_eq!(host.join().unwrap(), Some((DISCONNECT, 0)));
    until("the host's own goodbye", || link.peer_ended());
}

/// RetroArch closes the connection and says nothing.
#[test]
fn a_host_that_hangs_up_has_left() {
    let (at, host) = Host::default().open(|mut s, _| {
        assert_eq!(command(&mut s), (PONG, 0));
        s.write_all(&packet(0, b"last")).unwrap();
    });
    let mut link = joined(at);
    host.join().unwrap();
    assert_eq!(next(&mut link), b"last");
    until("the hang up", || link.is_closed());
    assert!(link.peer_ended(), "the player is told the network failed");
}

#[test]
fn a_host_that_stops_reading_ends_the_link() {
    let (at, _host) = Host::default().open(|s, _| s);
    let mut link = joined(at);
    let big = vec![3; MAX_PACKET];
    let sent = (0..4000).take_while(|_| {
        link.send(0, &big);
        !link.is_closed()
    });
    assert!(sent.count() < 2000, "what the host does not read piles up");
}

fn answers_at(at: SocketAddrV4, crc: u32) -> Option<slot::ra_link::Host> {
    Some(slot::ra_link::Host { at, crc, gpsp: true })
}

#[test]
fn the_computer_kept_comes_before_a_stranger_that_answers() {
    let (at, _host) = Host::default().open(|s, _| s);
    let look = || panic!("it looked around with a computer to try first");
    assert!(find_by(None, Some(at), look, &me(), &Cancel::new()).is_ok());
}

#[test]
fn a_kept_computer_that_will_not_do_gives_way_to_the_same_game_only() {
    let wrong = || Host { crc: 1, ..Host::default() }.open(|_, _| ()).0;
    let (good, _host) = Host::default().open(|s, _| s);
    let cancel = Cancel::new();
    let other = find_by(None, Some(wrong()), || answers_at(good, 5), &me(), &cancel);
    assert_eq!(other.err(), Some(RaFail::Game), "it went to another game");
    assert!(find_by(None, Some(wrong()), || answers_at(good, CRC), &me(), &cancel).is_ok());

    let gone = SocketAddrV4::new(Ipv4Addr::LOCALHOST, common::free_port());
    assert_eq!(find_by(None, Some(gone), || None, &me(), &cancel).err(), Some(RaFail::Absent));
    let (moved, _host) = Host::default().open(|s, _| s);
    assert!(find_by(None, Some(gone), || answers_at(moved, 5), &me(), &cancel).is_ok());
}

#[test]
fn a_cut_is_not_a_goodbye() {
    let (at, host) = Host::default().open(|mut s, _| {
        // All of it read first: what is left unread turns a close into a reset.
        assert_eq!(command(&mut s), (PONG, 0));
        // A packet that stops half way.
        s.write_all(&words(&[NETPACKET, 100, 0])).unwrap();
        s.write_all(&[1; 10]).unwrap();
    });
    let mut link = joined(at);
    host.join().unwrap();
    until("the cut", || link.is_closed());
    assert!(!link.peer_ended());
    assert_eq!(link.try_recv(), None, "half a packet reached the game");
}

#[test]
fn a_giant_size_ends_the_link_before_any_room_is_made() {
    for head in [
        words(&[NETPACKET, u32::MAX, 0]),
        words(&[NETPACKET, MAX_PACKET as u32 + 1, 0]),
        words(&[0x42, u32::MAX]),
    ] {
        let (at, _host) = Host::default().open(move |mut s, _| {
            s.write_all(&head).unwrap();
            s
        });
        let link = joined(at);
        until("the giant", || link.is_closed());
        assert!(!link.peer_ended());
    }
}

#[test]
fn what_is_unknown_empty_or_from_a_third_player_is_passed_over() {
    let (at, _host) = Host::default().open(|mut s, _| {
        let mut all = words(&[0x7777, 6]);
        all.extend([9; 6]);
        all.extend(words(&[0x43, 0]));
        all.extend(packet(0, b""));
        all.extend(packet(2, b"a third player"));
        all.extend(packet(0, b"good"));
        s.write_all(&all).unwrap();
        s
    });
    let mut link = joined(at);
    assert_eq!(next(&mut link), b"good");
    assert!(!link.is_closed());
}

/// A save, a state and what is unknown are read past, up to a point.
#[test]
fn commands_with_no_place_in_a_game_end_it_when_they_go_on() {
    for command in [0x23, 0x42, 0x7777] {
        let (at, _host) = Host::default().open(move |mut s, _| {
            let one = [words(&[command, 6]), vec![9; 6]].concat();
            s.write_all(&one.repeat(MAX_REFUSED as usize - 1)).unwrap();
            s.write_all(&packet(0, b"still here")).unwrap();
            assert_eq!(command_after_pong(&mut s), NETPACKET);
            s.write_all(&one).unwrap();
            s
        });
        let mut link = joined(at);
        assert_eq!(next(&mut link), b"still here");
        assert!(!link.is_closed() && !link.gave_up());
        link.send(0, b"go on");
        until("the end of the link", || link.is_closed());
        assert!(link.gave_up() && !link.peer_ended());
    }
}

fn command_after_pong(s: &mut TcpStream) -> u32 {
    loop {
        match command(s) {
            (PONG, 0) => {}
            (other, _) => return other,
        }
    }
}

/// The seats, a pause, a check, the settings, the chat: a host may go on with these all day, each
/// in the size RetroArch gives it. Those a packet game should not see are let through at any size.
#[test]
fn what_a_host_says_to_its_players_never_ends_the_game() {
    let (at, _host) = Host::default().open(|mut s, _| {
        for (command, len) in [
            (0x26, 60),
            (0x27, 4),
            (0x1000, 33),
            (0x1000, 127),
            (0x1101, 0),
            (0x2000, 4),
            (0x2001, 8),
            (0x40, 8),
            (0x43, 32),
            (0x44, 0),
            (0x45, 4),
            (0x46, 4),
            (0x46, 9),
        ] {
            let one = [words(&[command, len]), vec![9; len as usize]].concat();
            s.write_all(&one.repeat(MAX_REFUSED as usize * 2)).unwrap();
        }
        s.write_all(&packet(0, b"still here")).unwrap();
        s
    });
    let mut link = joined(at);
    assert_eq!(next(&mut link), b"still here");
    assert!(!link.is_closed() && !link.gave_up());
}

#[test]
fn a_known_command_of_another_size_counts_as_unknown() {
    for (command, len) in [
        (0x26, 59),
        (0x27, 5),
        (0x1000, 32),
        (0x1000, 128),
        (0x1101, 1),
        (0x2000, 8),
        (0x2001, 4),
    ] {
        let (at, _host) = Host::default().open(move |mut s, _| {
            let one = [words(&[command, len]), vec![9; len as usize]].concat();
            s.write_all(&one.repeat(MAX_REFUSED as usize)).unwrap();
            s
        });
        let link = joined(at);
        until("the end of the link", || link.is_closed());
        assert!(link.gave_up() && !link.peer_ended(), "{command:x} of {len}");
    }
}

/// The end of the handshake keeps to what the game itself does.
#[test]
fn the_wait_for_a_seat_has_the_bounds_of_the_game() {
    let unknown = words(&[0x7777, 0]);
    for chatter in [
        packet(0, &[0; MAX_PACKET + 1]),
        [words(&[0x7777, 65 * 1024]), vec![0; 65 * 1024]].concat(),
        unknown.repeat(MAX_REFUSED as usize),
    ] {
        let host = Host {
            chatter,
            ..Host::default()
        };
        let (at, _host) = host.open(|s, _| s);
        assert_eq!(join(at, &me(), &Cancel::new()).err(), Some(RaFail::Refused));
    }
    let host = Host {
        chatter: [packet(0, &[0; MAX_PACKET]), unknown.repeat(MAX_REFUSED as usize - 1)].concat(),
        ..Host::default()
    };
    let (at, _host) = host.open(|s, _| s);
    assert!(join(at, &me(), &Cancel::new()).is_ok());
}

/// A piece at a time does not earn a command more time.
#[test]
fn a_command_that_never_ends_closes_the_link() {
    let (at, _host) = Host::default().open(|mut s, _| {
        s.write_all(&words(&[NETPACKET, 100, 0])).unwrap();
        while s.write_all(&[0]).is_ok() {
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    let mut link = joined(at);
    let began = Instant::now();
    while !link.is_closed() {
        assert!(began.elapsed() < Duration::from_secs(25), "still waiting for the end of it");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        began.elapsed() > Duration::from_secs(15),
        "a slow network was not given its time"
    );
    assert_eq!(link.try_recv(), None);
}

#[test]
fn what_comes_in_is_read_at_a_bounded_pace() {
    let (at, _host) = Host::default().open(|mut s, _| {
        // Two megabytes of chat, then a packet.
        let chat = [words(&[0x1000, 127]), vec![b'a'; 127]].concat();
        s.write_all(&chat.repeat(15_600)).unwrap();
        s.write_all(&packet(0, b"after")).unwrap();
        s
    });
    let mut link = joined(at);
    let began = Instant::now();
    assert_eq!(next(&mut link), b"after");
    assert!(began.elapsed() >= Duration::from_secs(3), "{:?}", began.elapsed());
}

/// Seen from the computer over one made-up game.
struct Played {
    trips: Vec<Duration>,
    /// The longest the console's game went with nothing from the room.
    quiet: Duration,
    /// The most that came in between two frames of it.
    heap: usize,
}

/// A room on the computer sends one packet a frame for `frames`, the console answers each one.
/// Made-up packets in gpSP's own shape: no game and no core here.
fn play_at_a_distance(trip: Duration, hold: Duration, frames: u32) -> Played {
    const FRAME: Duration = Duration::from_micros(16_743);
    const SEAT: u32 = 0xa001;
    let radio = |kind: u32, about: u32, body: Vec<u8>| [b"RFU1".to_vec(), words(&[kind, about]), body].concat();
    let numbered = |n: u32| [words(&[n]), vec![0; 88]].concat();
    let (at, host) = Host::default().open(move |mut s, _| {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut hears = s.try_clone().unwrap();
        let times = sent.clone();
        let hearing = std::thread::spawn(move || {
            let mut trips: Vec<Duration> = Vec::new();
            while trips.len() < frames as usize {
                let (NETPACKET, len) = command(&mut hears) else {
                    continue;
                };
                let body = read(&mut hears, len + 4).expect("the console left")[4..].to_vec();
                if word(&body, 4) == 6 {
                    let n = word(&body, 12);
                    assert_eq!(n as usize, trips.len(), "an answer was lost, or came before its turn");
                    let times: std::sync::MutexGuard<Vec<Instant>> = times.lock().unwrap();
                    trips.push(times[n as usize].elapsed());
                }
            }
            trips
        });
        s.write_all(&packet(0, &radio(0, 7, vec![0; 24]))).unwrap();
        s.write_all(&packet(0, &radio(2, SEAT, vec![0; 4]))).unwrap();
        for n in 0..frames {
            sent.lock().unwrap().push(Instant::now());
            s.write_all(&packet(0, &radio(5, 4, numbered(n)))).unwrap();
            std::thread::sleep(FRAME);
        }
        hearing.join().unwrap()
    });
    let net = Net {
        trip,
        hold,
        ..Net::default()
    };
    let (at, _line) = through(at, net);
    let mut link = slot::link_guard::Guarded::new(Box::new(joined(at)));
    // Asked at once: the room's own answer is on its way.
    link.send(0, &radio(1, 7, vec![0; 4]));
    let (mut heard, mut heap) = (0, 0);
    let (mut last, mut quiet) = (None::<Instant>, Duration::ZERO);
    while heard < frames {
        let mut now = 0;
        while let Some(p) = link.try_recv() {
            if word(&p, 4) != 5 {
                continue;
            }
            assert_eq!(word(&p, 12), heard, "a packet of the room was left out");
            link.send(0, &radio(7, SEAT, vec![0; 4]));
            link.send(0, &radio(6, 4 << 24 | SEAT, numbered(heard)));
            quiet = quiet.max(last.map_or(Duration::ZERO, |l| l.elapsed()));
            last = Some(Instant::now());
            (heard, now) = (heard + 1, now + 1);
        }
        heap = heap.max(now);
        assert!(!link.is_closed() && !link.gave_up(), "cut after {heard} packets");
        std::thread::sleep(FRAME);
    }
    let trips = host.join().unwrap().unwrap();
    assert!(!link.gave_up());
    Played { trips, quiet, heap }
}

/// The figures are printed with `--nocapture`.
#[test]
fn a_slow_network_with_bursts_loses_nothing() {
    let runs: Vec<_> = [20, 40, 80, 120]
        .into_iter()
        .flat_map(|trip| [0, 150].map(|hold| (trip, hold)))
        .map(|(trip, hold)| {
            let ms = Duration::from_millis;
            (trip, hold, std::thread::spawn(move || play_at_a_distance(ms(trip), ms(hold), 600)))
        })
        .collect();
    for (trip, hold, run) in runs {
        let Played { mut trips, quiet, heap } = run.join().unwrap();
        trips.sort();
        let at = |part: usize| trips[(trips.len() - 1) * part / 100].as_millis();
        println!(
            "trip {trip} ms, held {hold} ms: answers {} ms, 95% {} ms, worst {} ms; quiet {} ms; {heap} at once",
            at(50),
            at(95),
            at(100),
            quiet.as_millis(),
        );
        assert!(trips[0] >= Duration::from_millis(trip), "the network was not that slow");
    }
}

/// The link the game is given, not only the one the network gives.
#[test]
fn the_core_is_never_given_what_gpsp_does_not_write() {
    let good = [b"MPK1".to_vec(), words(&[2]), vec![0; 16]].concat();
    let sent = good.clone();
    let (at, _host) = Host::default().open(move |mut s, _| {
        s.write_all(&packet(0, b"RFU1 and nothing more")).unwrap();
        s.write_all(&packet(0, &sent)).unwrap();
        s.write_all(&packet(0, b"bad").repeat(MAX_REFUSED as usize)).unwrap();
        s
    });
    let (mut app, _d, _) = playing(Core::Gpsp, move |_| Ok(joined(at)));
    pick_retroarch(&mut app);
    settle(&mut app);
    let (_, mut link) = app.take_link_transport().expect("no transport for the core");
    let mut got = Vec::new();
    until("the end of it", || {
        got.extend(link.try_recv());
        link.gave_up()
    });
    assert_eq!(got, [good]);
}

#[test]
fn a_ping_is_answered_during_the_game() {
    let (at, host) = Host::default().open(|mut s, _| {
        assert_eq!(command(&mut s), (PONG, 0), "the handshake's own");
        s.write_all(&words(&[PING, 0])).unwrap();
        command(&mut s)
    });
    let _link = joined(at);
    assert_eq!(host.join().unwrap(), Some((PONG, 0)));
}

#[test]
fn a_host_that_floods_is_held_back() {
    let (at, host) = Host::default().open(|mut s, _| {
        s.set_write_timeout(Some(Duration::from_millis(500))).unwrap();
        let big = packet(0, &vec![1; MAX_PACKET]);
        (0..4000).take_while(|_| s.write_all(&big).is_ok()).count()
    });
    let link = joined(at);
    let sent = host.join().unwrap().unwrap();
    assert!(sent < 1000, "{sent} packets of 64 KB were taken in for a game that reads none");
    drop(link);
}

#[test]
fn only_an_address_of_the_home_network_is_taken() {
    let at = |s: &str| parse_address(s).map(|a| a.to_string());
    assert_eq!(at(" 192.168.1.20 \n").as_deref(), Some("192.168.1.20:55435"));
    assert_eq!(at("10.0.0.4:6000").as_deref(), Some("10.0.0.4:6000"));
    assert_eq!(at("172.16.3.4").as_deref(), Some("172.16.3.4:55435"));
    for bad in [
        "", "8.8.8.8", "172.32.0.1", "0.0.0.0", "255.255.255.255", "127.0.0.1", "224.0.0.251", "retroarch.com",
        "192.168.1", "192.168.1.20:0", "192.168.1.20:99999", "::1",
    ] {
        assert_eq!(at(bad), None, "{bad:?}");
    }
}

fn answer(core: &str, crc: u32, port: u32) -> Vec<u8> {
    let mut a = [b"RANS".to_vec(), words(&[crc, port, 0]), field("PC"), field("win"), field(core)].concat();
    a.resize(688, 0);
    a
}

#[test]
fn only_a_whole_answer_is_read() {
    let ip = Ipv4Addr::new(192, 168, 1, 20);
    let good = answer("gpSP", CRC, 55435);
    let host = read_answer(ip, &good).unwrap();
    assert_eq!((host.at, host.crc, host.gpsp), (SocketAddrV4::new(ip, 55435), CRC, true));
    for len in [0, 3, 4, 100, 687] {
        assert_eq!(read_answer(ip, &good[..len]), None, "{len} bytes");
    }
    assert_eq!(read_answer(ip, &[good.clone(), vec![0]].concat()), None);
    for port in [0, 65536, u32::MAX] {
        assert_eq!(read_answer(ip, &answer("gpSP", CRC, port)), None, "port {port}");
    }
    assert_eq!(read_answer(ip, &[0xFF; 688]), None);
}

#[test]
fn the_look_around_prefers_the_same_game() {
    let pc = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(at) = pc.local_addr().unwrap() else {
        unreachable!()
    };
    let host = std::thread::spawn(move || {
        let mut b = [0; 64];
        let (len, from) = pc.recv_from(&mut b).unwrap();
        assert_eq!(&b[..len], b"RANQ");
        for a in [vec![1; 2000], answer("mGBA", CRC, 1), answer("gpSP", 5, 2), answer("gpSP", CRC, 3)] {
            pc.send_to(&a, from).unwrap();
        }
    });
    let found = look_around(at, CRC, None, Duration::from_secs(3), &Cancel::new()).expect("no host");
    host.join().unwrap();
    assert_eq!(found.at.port(), 3);
}

/// A computer that refused must not hide another one with the same game, whoever answers first.
#[test]
fn the_look_around_passes_over_the_computer_that_refused() {
    let pc = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(at) = pc.local_addr().unwrap() else {
        unreachable!()
    };
    let host = std::thread::spawn(move || {
        let mut b = [0; 64];
        let (_, from) = pc.recv_from(&mut b).unwrap();
        for a in [answer("gpSP", CRC, 3), answer("gpSP", CRC, 4)] {
            pc.send_to(&a, from).unwrap();
        }
    });
    let refused = Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 3));
    let found = look_around(at, CRC, refused, Duration::from_secs(3), &Cancel::new()).expect("no host");
    host.join().unwrap();
    assert_eq!(found.at.port(), 4);
}

type Asked = Arc<Mutex<Vec<(Option<SocketAddrV4>, Option<SocketAddrV4>, Player)>>>;

/// A game on `core`, the home network joined, and what the link asked for in place of the network.
fn playing(core: Core, answers: impl Fn(usize) -> Result<RaLink, RaFail> + Send + Sync + 'static) -> (App, TempDir, Asked) {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    common::write_hack_header(&d, "Emerald", "POKEMON EMER", "BPEE");
    common::write_hack_header(&d, "Zzz", "POKEMON FIRE", "BPRE");
    let mut app = common::boot(d.path());
    app.apply(Action::Insert);
    app.set_core(core);
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    app.set_wifi(Wifi::inline(Box::new(Fake::joined())));
    let asked = Asked::default();
    let seen = asked.clone();
    app.set_ra_reach(Arc::new(move |typed, kept, me: &Player, _: &Cancel| {
        let mut seen = seen.lock().unwrap();
        seen.push((typed, kept, me.clone()));
        answers(seen.len())
    }));
    (app, d, asked)
}

fn pick_retroarch(app: &mut App) {
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::Right));
    app.apply(Action::GbaDown(Btn::Right));
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArch)));
    app.apply(Action::GbaDown(Btn::A));
}

fn settle(app: &mut App) {
    until("the end of the search", || {
        app.update(0.1);
        !matches!(app.game_menu(), Some(GameMenu::Working { .. }))
    });
}

fn failed(app: &App) -> Option<LinkFail> {
    match app.game_menu() {
        Some(GameMenu::Failed { fail, .. }) => Some(fail),
        _ => None,
    }
}

#[test]
fn only_gpsp_offers_retroarch() {
    let (mut app, _d, _) = playing(Core::Mgba, |_| Err(RaFail::Absent));
    app.apply(Action::GameMenu);
    for _ in 0..4 {
        app.apply(Action::GbaDown(Btn::Right));
        assert!(!matches!(app.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArch | LinkRow::RetroArchHost))));
    }
}

#[test]
fn the_home_wifi_comes_up_for_the_link_and_goes_after_it() {
    let (at, _host) = Host::default().open(|s, _| s);
    let (mut app, d, asked) = playing(Core::Gpsp, move |_| Ok(joined(at)));
    app.update(0.1);
    assert!(!app.wifi().held, "the Wi-Fi is up under a game nobody links");
    pick_retroarch(&mut app);
    settle(&mut app);
    assert!(app.link_active());
    assert!(app.wifi_up(), "the link has no network");
    let (id, _link) = app.take_link_transport().expect("no transport for the core");
    assert_eq!(id, 1);
    let crc = slot::art::rom::cached_crc(d.path(), &common::rom_path(&d, "Emerald")).unwrap();
    let (typed, kept, me) = asked.lock().unwrap()[0].clone();
    assert_eq!((typed, kept, me.crc), (None, None, crc));

    app.end_link();
    app.update(0.1);
    assert!(app.wifi().held, "the Wi-Fi went before the goodbye could leave");
    until("the Wi-Fi let go", || {
        app.update(0.1);
        !app.wifi().held
    });
}

#[test]
fn a_computer_not_found_is_asked_for_and_kept() {
    let (mut app, d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Absent));
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/retroarch.txt"), "192.168.1.20\n").unwrap();
    pick_retroarch(&mut app);
    settle(&mut app);
    assert_eq!(app.keyboard_for(), Some(&KeyboardFor::RetroArch));
    assert_eq!(app.keyboard().unwrap().text(), "192.168.1.20", "the address kept is not offered");
    app.apply(Action::GbaDown(Btn::Start));
    assert!(app.keyboard().is_none(), "START did not end the typing");
    settle(&mut app);
    // Asked for by the player: no second keyboard, the reason.
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Absent)));
    let typed = asked.lock().unwrap()[1].0;
    assert_eq!(typed, parse_address("192.168.1.20"));
    let kept = std::fs::read_to_string(d.path().join("Config/retroarch.txt")).unwrap();
    assert_eq!(parse_address(&kept), typed);
    app.apply(Action::GbaDown(Btn::A));
    assert_eq!(app.game_menu(), None);
}

#[test]
fn an_address_kept_on_the_card_is_checked_like_a_typed_one() {
    let (mut app, d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Game));
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/retroarch.txt"), "8.8.8.8\n").unwrap();
    pick_retroarch(&mut app);
    settle(&mut app);
    assert_eq!(asked.lock().unwrap()[0].1, None);
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Game)));
}

fn write_friend(d: &TempDir, text: &str) {
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/retroarch-guest.txt"), text).unwrap();
}

/// Every choice RIGHT goes through, from the first back to it. LEFT goes through the same.
fn choices(app: &mut App) -> Vec<LinkRow> {
    let [there, mut back] = [Btn::Right, Btn::Left].map(|way| {
        let mut seen = Vec::new();
        loop {
            let Some(GameMenu::Pick(row)) = app.game_menu() else {
                panic!("{:?}", app.game_menu())
            };
            if seen.first() == Some(&row) {
                return seen;
            }
            seen.push(row);
            app.apply(Action::GbaDown(way));
        }
    });
    back[1..].reverse();
    assert_eq!(there, back);
    there
}

#[test]
fn a_remote_friend_is_only_offered_with_a_good_address_on_the_card() {
    use LinkRow::*;
    let four = vec![Host, Join, RetroArch, RetroArchHost];
    let five = vec![Host, Join, RetroArch, RetroArchHost, Friend];
    let (mut app, d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Absent));
    let mut open = |text: Option<&str>| {
        if let Some(text) = text {
            write_friend(&d, text);
        }
        app.apply(Action::GameMenu);
        let seen = choices(&mut app);
        app.apply(Action::GbaDown(Btn::B));
        seen
    };
    assert_eq!(open(None), four);
    for bad in ["", "8.8.8.8", "127.0.0.1", "255.255.255.255", "friend.example", "100.64.0.1:0", "::1"] {
        assert_eq!(open(Some(bad)), four, "{bad:?}");
    }
    assert_eq!(open(Some("100.64.0.1\n")), five);
    assert!(asked.lock().unwrap().is_empty(), "looking at the choices went on the network");

    let (mut app, d, _) = playing(Core::Mgba, |_| Err(RaFail::Absent));
    write_friend(&d, "100.64.0.1");
    app.apply(Action::GameMenu);
    assert_eq!(choices(&mut app), [Host, Join]);
}

#[test]
fn a_remote_friend_is_joined_at_the_address_written_and_nowhere_else() {
    let (mut app, d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Absent));
    write_friend(&d, "100.64.0.1:6000\n");
    std::fs::write(d.path().join("Config/retroarch.txt"), "192.168.1.20\n").unwrap();
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::Left));
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::Friend)));
    for tries in 1..=2 {
        app.apply(Action::GbaDown(Btn::A));
        settle(&mut app);
        // However many times: the reason, never the keyboard of the home computer.
        assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Absent)));
        assert!(app.keyboard().is_none());
        app.update(30.0);
        assert_eq!(asked.lock().unwrap().len(), tries, "it was tried without being asked");
        app.apply(Action::GbaDown(Btn::A));
        app.apply(Action::GameMenu);
        assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::Friend)));
    }
    let at = "100.64.0.1:6000".parse().unwrap();
    assert!(asked.lock().unwrap().iter().all(|a| a.0 == Some(at)));
    let home = std::fs::read_to_string(d.path().join("Config/retroarch.txt")).unwrap();
    assert_eq!(home, "192.168.1.20\n");

    // The file gone, so is the choice.
    app.apply(Action::GbaDown(Btn::B));
    std::fs::remove_file(d.path().join("Config/retroarch-guest.txt")).unwrap();
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::Host)));
}

#[test]
fn nothing_is_sent_to_an_address_that_is_not_allowed() {
    for at in ["8.8.8.8:55435", "0.0.0.0:55435", "255.255.255.255:55435", "224.0.0.1:55435"] {
        let began = Instant::now();
        let got = join(at.parse().unwrap(), &me(), &Cancel::new());
        assert_eq!(got.err(), Some(RaFail::Absent), "{at}");
        assert!(began.elapsed() < Duration::from_millis(500), "{at} was tried");
    }
}

/// Or a wrong address kept could only be changed on the card.
#[test]
fn a_second_refusal_asks_for_the_address() {
    let (mut app, _d, _) = playing(Core::Gpsp, |_| Err(RaFail::Password));
    pick_retroarch(&mut app);
    settle(&mut app);
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Password)));
    app.apply(Action::GbaDown(Btn::A));
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArch)));
    app.apply(Action::GbaDown(Btn::A));
    settle(&mut app);
    assert_eq!(app.keyboard_for(), Some(&KeyboardFor::RetroArch));
}

#[test]
fn a_game_that_cannot_be_read_says_so_and_is_read_again() {
    let (mut app, d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Password));
    let rom = common::rom_path(&d, "Emerald");
    let away = d.path().join("away");
    std::fs::rename(&rom, &away).unwrap();
    pick_retroarch(&mut app);
    settle(&mut app);
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Unread)));
    assert!(asked.lock().unwrap().is_empty());
    std::fs::rename(&away, &rom).unwrap();
    app.apply(Action::GbaDown(Btn::A));
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::A));
    settle(&mut app);
    assert_eq!(asked.lock().unwrap().len(), 1, "the game was not read again");
}

#[test]
fn another_game_starts_its_refusals_afresh() {
    let (mut app, _d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Password));
    pick_retroarch(&mut app);
    settle(&mut app);
    app.apply(Action::GbaDown(Btn::A));
    app.apply(Action::Eject);
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    app.apply(Action::GbaDown(Btn::Right));
    app.apply(Action::GbaUp(Btn::Right));
    app.update(0.5);
    app.apply(Action::Insert);
    app.set_core(Core::Gpsp);
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::RetroArch)));
    app.apply(Action::GbaDown(Btn::A));
    settle(&mut app);
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::Password)));
}

/// The home network, slow to go down as the console's is.
struct Slow(Fake, bool);

impl Backend for Slow {
    fn stop(&mut self) {
        if std::mem::take(&mut self.1) {
            std::thread::sleep(Duration::from_millis(1500));
        }
        self.0.stop();
    }
    fn start(&mut self) -> bool {
        self.1 = self.0.start();
        self.1
    }
    fn block(&mut self) {
        self.0.block()
    }
    fn scan(&mut self) -> Vec<Scanned> {
        self.0.scan()
    }
    fn saved(&mut self) -> Vec<Saved> {
        self.0.saved()
    }
    fn status(&mut self) -> Status {
        self.0.status()
    }
    fn temp_disabled(&mut self, id: u32) -> bool {
        self.0.temp_disabled(id)
    }
    fn add(&mut self, ssid: &str, password: &str, hidden: bool) -> Option<u32> {
        self.0.add(ssid, password, hidden)
    }
    fn connect(&mut self, id: u32) {
        self.0.connect(id)
    }
    fn finish_connect(&mut self) {
        self.0.finish_connect()
    }
    fn disconnect(&mut self) {
        self.0.disconnect()
    }
    fn set_auto_join(&mut self, id: u32, on: bool) {
        self.0.set_auto_join(id, on)
    }
    fn forget(&mut self, id: u32) {
        self.0.forget(id)
    }
}

#[test]
fn a_network_going_down_is_not_used_for_the_next_try() {
    let (mut app, _d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Game));
    app.set_wifi(Wifi::spawn(Box::new(Slow(Fake::joined(), false))));
    until("the networks saved", || {
        app.update(0.004);
        !app.wifi().saved.is_empty()
    });
    pick_retroarch(&mut app);
    // At the pace of the clock: the network comes up on a thread of its own.
    until("the first try", || {
        app.update(0.004);
        failed(&app).is_some()
    });
    assert_eq!(asked.lock().unwrap().len(), 1);
    app.apply(Action::GbaDown(Btn::A));
    app.update(0.1);
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::A));
    for _ in 0..40 {
        app.update(0.1);
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(app.wifi_up(), "it is down already, and this shows nothing");
    assert_eq!(asked.lock().unwrap().len(), 1, "it used a network about to go down");
    // At the pace of the clock, which the network going down keeps to.
    until("the second try", || {
        app.update(0.004);
        asked.lock().unwrap().len() == 2
    });
}

#[test]
fn without_wifi_nothing_is_sent() {
    let (mut app, _d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Absent));
    app.set_wifi_off(true);
    pick_retroarch(&mut app);
    settle(&mut app);
    assert_eq!(failed(&app), Some(LinkFail::RetroArch(RaFail::NoWifi)));
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn b_gives_up_the_search_and_the_wifi() {
    let (mut app, _d, asked) = playing(Core::Gpsp, |_| Err(RaFail::Absent));
    pick_retroarch(&mut app);
    app.apply(Action::GbaDown(Btn::B));
    assert_eq!(app.game_menu(), None);
    for _ in 0..40 {
        app.update(0.1);
    }
    assert!(!app.wifi().held && asked.lock().unwrap().is_empty());
}

#[test]
fn every_line_fits_in_both_languages() {
    for lang in ["en", "fr"] {
        std::env::set_var("SLOT_LANG", lang);
        slot_ui::i18n::set_lang(slot_ui::i18n::Lang::En);
        let mut faces: Vec<(&str, slot_ui::UndoFace)> = vec![
            ("Looking for RetroArch", slot_ui::menu_face("Looking for RetroArch")),
            ("RetroArch", slot_ui::menu_face("RetroArch")),
            (LinkRow::Friend.text(), slot_ui::menu_face(LinkRow::Friend.text())),
        ];
        for why in RaFail::SHOWN {
            faces.push((why.line(), slot_ui::menu_face(why.line())));
            faces.extend(why.hint().map(|h| (h, slot_ui::menu_detail_face(h))));
        }
        faces.extend(slot::app::friend_lines().map(|l| (l, slot_ui::menu_detail_face(l))));
        sheet(&faces, lang);
        for (line, f) in &faces {
            assert!(f.w <= slot_ui::OUT_W - 32, "{lang} {line:?}: {} px", f.w);
        }
    }
    std::env::set_var("SLOT_LANG", "en");
    slot_ui::i18n::set_lang(slot_ui::i18n::Lang::En);
}

/// The lines one under the other, for the eye.
fn sheet(faces: &[(&str, slot_ui::UndoFace)], name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let w = 720usize;
    let h: usize = faces.iter().map(|(_, f)| f.h as usize + 4).sum();
    let mut px = vec![30u8; w * h * 4];
    px.chunks_mut(4).for_each(|p| p[3] = 255);
    let mut top = 0;
    for (_, f) in faces {
        for y in 0..f.h as usize {
            for x in 0..(f.w as usize).min(w) {
                let (s, d) = ((y * f.w as usize + x) * 4, ((top + y) * w + x) * 4);
                let a = f.rgba[s + 3] as u32;
                for k in 0..3 {
                    px[d + k] = ((f.rgba[s + k] as u32 * a + px[d + k] as u32 * (255 - a)) / 255) as u8;
                }
            }
        }
        top += f.h as usize + 4;
    }
    let file = std::fs::File::create(format!("{dir}/ra-link-{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
}
