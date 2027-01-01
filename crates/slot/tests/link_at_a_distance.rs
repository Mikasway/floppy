//! Two Floppy ends, one hosting and one joining, with a slow network between them on this
//! machine. Made-up packets in gpSP's own shape: no game and no core here.
//!
//! The figures are printed with `--nocapture`, and `LINK_FRAMES=3600` plays a minute of each.

mod common;

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use common::slow_net::{through, Line, Net};
use slot::link_guard::Guarded;
use slot::link_net::Cancel;
use slot::ra_link::{host, join, Player};
use slot_retro::LinkChannel;

const FRAME: Duration = Duration::from_micros(16_743);
/// How long gpSP's wireless adapter waits for an answer unless the game asks for another time.
const ADAPTER_WAITS: Duration = Duration::from_millis(533);
/// Packets of the room gpSP keeps for a guest whose game has not read them.
const ADAPTER_KEEPS: usize = 4;
const ROOM: u32 = 0x51;
const SEAT: u32 = 0xa001;

fn radio(kind: u32, about: u32, number: u32) -> Vec<u8> {
    let body = [24, 4, 4, 4, 4, 92, 92, 4][kind as usize];
    let mut p = b"RFU1".to_vec();
    p.extend([kind, about, number].iter().flat_map(|w| w.to_be_bytes()));
    p.resize(12 + body, 0);
    p
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

struct Ends {
    hosting: Guarded,
    joined: Guarded,
    line: Line,
    /// From the first word to a link both sides have.
    took: Duration,
}

fn linked(net: Net) -> Ends {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(at) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let me = || Player {
        crc: 5,
        nick: "Mika".into(),
    };
    let waiting = std::thread::spawn(move || host(listener, &me(), &Cancel::new()));
    let (at, line) = through(at, net);
    let began = Instant::now();
    let joined = join(at, &me(), &Cancel::new()).unwrap_or_else(|e| panic!("{net:?}: {e:?}"));
    Ends {
        hosting: Guarded::new(Box::new(waiting.join().unwrap().unwrap())),
        joined: Guarded::new(Box::new(joined)),
        line,
        took: began.elapsed(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pace {
    /// A packet a frame, whatever comes back.
    Steady,
    /// The next packet once the last is answered, or once the adapter gives up on it.
    InTurn,
}

struct Room {
    seated: Duration,
    trips: Vec<Duration>,
    late: usize,
    played: Duration,
}

struct Guest {
    heard: u32,
    /// The longest with nothing from the room.
    quiet: Duration,
    /// The most there was to read in one frame.
    heap: usize,
}

/// Calls `frame` at the pace of a GBA until it says it is over.
fn play(what: &str, mut frame: impl FnMut(u32) -> bool) {
    let began = Instant::now();
    for n in 0.. {
        if frame(n) {
            return;
        }
        assert!(began.elapsed() < Duration::from_secs(180), "{what} never ends");
        std::thread::sleep((began + FRAME * (n + 1)).saturating_duration_since(Instant::now()));
    }
}

fn keep_room(mut link: Guarded, pace: Pace, frames: u32) -> Room {
    let began = Instant::now();
    let (mut seated, mut sent) = (None::<Instant>, Vec::<Instant>::new());
    let (mut trips, mut late) = (Vec::new(), 0);
    play("the room", |n| {
        while let Some(p) = link.try_recv() {
            match word(&p, 4) {
                1 => {
                    link.send(0, &radio(2, SEAT, 0));
                    seated = Some(Instant::now());
                }
                6 => {
                    assert_eq!(word(&p, 12) as usize, trips.len(), "an answer was lost, or out of order");
                    trips.push(sent[trips.len()].elapsed());
                }
                _ => {}
            }
        }
        assert!(!link.is_closed() && !link.gave_up(), "cut after {} answers", trips.len());
        if n % 30 == 0 {
            link.send(0, &radio(0, ROOM, 0));
        }
        let Some(since) = seated else {
            return false;
        };
        if since.elapsed() >= FRAME * frames {
            return trips.len() == sent.len();
        }
        let waits = trips.len() < sent.len();
        let given_up = sent.last().is_some_and(|s| s.elapsed() >= ADAPTER_WAITS);
        if pace == Pace::Steady || !waits || given_up {
            late += usize::from(pace == Pace::InTurn && waits);
            sent.push(Instant::now());
            link.send(0, &radio(5, 4, sent.len() as u32 - 1));
        }
        false
    });
    link.send_end();
    Room {
        seated: seated.unwrap() - began,
        trips,
        late,
        played: seated.unwrap().elapsed(),
    }
}

fn be_guest(mut link: Guarded) -> Guest {
    let (mut asked, mut heard, mut heap) = (false, 0, 0);
    let (mut last, mut quiet) = (None::<Instant>, Duration::ZERO);
    play("the guest", |_| {
        let over = link.peer_ended();
        let mut now = 0;
        while let Some(p) = link.try_recv() {
            match word(&p, 4) {
                0 if !asked => {
                    link.send(0, &radio(1, ROOM, 0));
                    asked = true;
                }
                5 => {
                    assert_eq!(word(&p, 12), heard, "a packet of the room was lost, or out of order");
                    link.send(0, &radio(7, SEAT, 0));
                    link.send(0, &radio(6, 4 << 24 | SEAT, heard));
                    quiet = quiet.max(last.map_or(Duration::ZERO, |l| l.elapsed()));
                    last = Some(Instant::now());
                    (heard, now) = (heard + 1, now + 1);
                }
                _ => {}
            }
        }
        heap = heap.max(now);
        assert!(!link.gave_up() && (over || !link.is_closed() || link.peer_ended()), "cut after {heard}");
        over
    });
    Guest { heard, quiet, heap }
}

/// One whole game: into it, `frames` of it, and out of it.
fn game(net: Net, pace: Pace, frames: u32, stop: Option<Duration>) -> String {
    let Ends {
        hosting,
        joined,
        line,
        took,
    } = linked(net);
    let room = std::thread::spawn(move || keep_room(hosting, pace, frames));
    let guest = std::thread::spawn(move || be_guest(joined));
    if let Some(long) = stop {
        std::thread::sleep(Duration::from_secs(2));
        line.stop_for(long);
    }
    let (mut room, guest) = (room.join().unwrap(), guest.join().unwrap());
    assert_eq!(guest.heard as usize, room.trips.len());
    assert!(!room.trips.is_empty());
    room.trips.sort();
    assert!(room.trips[0] >= net.trip, "the network was not that slow");
    let at = |part: usize| room.trips[(room.trips.len() - 1) * part / 100].as_millis();
    format!(
        "{pace:?}: in {} ms, seat {} ms; {:.1} answers a second; {}/{}/{}/{} ms at 50/95/99/100%; \
         {} given up on; quiet {} ms; {} in one frame{}",
        took.as_millis(),
        room.seated.as_millis(),
        room.trips.len() as f64 / room.played.as_secs_f64(),
        at(50),
        at(95),
        at(99),
        at(100),
        room.late,
        guest.quiet.as_millis(),
        guest.heap,
        if guest.heap > ADAPTER_KEEPS { ", more than gpSP keeps" } else { "" },
    )
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// One distance after another: too many games at once would measure this machine. What it adds of
/// its own shows at no distance at all.
#[test]
fn a_game_is_joined_played_and_left_at_every_distance() {
    let frames = std::env::var("LINK_FRAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    for trip in [0, 20, 40, 80, 120] {
        let calm = Net {
            trip: ms(trip),
            ..Net::default()
        };
        let uneven = Net {
            jitter: ms(trip / 2),
            ..calm
        };
        let bad = Net {
            lost: 10,
            hold: ms(150),
            ..uneven
        };
        let nets = match trip {
            0 => vec![("calm", calm)],
            _ => vec![("calm", calm), ("uneven", uneven), ("bad", bad)],
        };
        let runs: Vec<_> = nets
            .into_iter()
            .flat_map(|(name, net)| [Pace::Steady, Pace::InTurn].map(|pace| (name, net, pace)))
            .map(|(name, net, pace)| (name, std::thread::spawn(move || game(net, pace, frames, None))))
            .collect();
        for (name, run) in runs {
            println!("{trip} ms {name}, {}", run.join().unwrap());
        }
    }
}

/// The link outlives it. What the game makes of it is the game's own business.
#[test]
fn a_network_that_stops_for_a_while_loses_nothing() {
    let runs = [1, 4, 12].map(|stop| {
        let net = Net {
            trip: ms(40),
            ..Net::default()
        };
        let frames = (stop as u32 + 4) * 60;
        (stop, std::thread::spawn(move || game(net, Pace::InTurn, frames, Some(ms(stop * 1000)))))
    });
    for (stop, run) in runs {
        println!("stopped {stop} s, {}", run.join().unwrap());
    }
}

/// Both sides come to the same end, and neither takes it for a fault of the other.
#[test]
fn a_network_that_never_comes_back_ends_both_sides() {
    let closes = |net: Net, end: fn(&Line)| {
        let Ends {
            hosting, joined, line, ..
        } = linked(net);
        end(&line);
        let began = Instant::now();
        let mut took = [None; 2];
        while took.contains(&None) {
            assert!(began.elapsed() < Duration::from_secs(30), "a side still waits: {took:?}");
            for (link, took) in [&hosting, &joined].into_iter().zip(&mut took) {
                if took.is_none() && link.is_closed() {
                    *took = Some(began.elapsed().as_millis());
                }
            }
            std::thread::sleep(ms(5));
        }
        assert!(!hosting.gave_up() && !joined.gave_up());
        took.map(Option::unwrap)
    };
    let net = Net {
        trip: ms(80),
        ..Net::default()
    };
    let silent = std::thread::spawn(move || closes(net, |line| line.stop_for(Duration::from_secs(60))));
    println!("cut: host and guest know after {:?} ms", closes(net, Line::cut));
    println!("silent: host and guest know after {:?} ms", silent.join().unwrap());
}
