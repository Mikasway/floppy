//! Whole games of packets over the two real links, both ends guarded: all of it arrives.

mod common;

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use slot::link_guard::Guarded;
use slot::link_net::{Cancel, TcpLink};
use slot::link_packet::MAX_REFUSED;
use slot::ra_link::{host, join, Player};
use slot_retro::LinkChannel;

#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Host,
    Guest,
}
use By::{Guest, Host};

fn packet(tag: &[u8; 4], words: &[u32], body: &[u8]) -> Vec<u8> {
    [&tag[..], &words.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<_>>(), body].concat()
}

/// A room opened by `room` and joined by `other`, closed, then opened again under another number.
fn wireless(room: By, other: By) -> Vec<(By, Vec<u8>)> {
    let r = |kind, about, body: usize| packet(b"RFU1", &[kind, about], &vec![0; body]);
    let mut all = Vec::new();
    for (id, seat) in [(0x51, 0xa001), (0x52, 0xa002)] {
        all.push((room, r(0, id, 24)));
        all.push((other, r(1, id, 4)));
        all.push((room, r(2, seat, 4)));
        for n in 0..60 {
            if n % 30 == 0 {
                all.push((room, r(0, id, 24)));
            }
            all.push((room, r(5, n % 91, 92)));
            all.push((other, r(7, seat, 4)));
            all.push((other, r(6, (n % 17) << 24 | seat, 92)));
        }
        all.push((other, r(4, seat, 4)));
    }
    // Asked after it closed: turned down, and nobody is seated.
    all.push((other, r(1, 0x52, 4)));
    all.push((room, r(3, 0, 4)));
    all
}

fn cables() -> Vec<(By, Vec<u8>)> {
    let mut all = Vec::new();
    for flags in [0, 1, 1, 2, 0x8000_0002, 0x8000_0002, 2, 1, 2] {
        for from in [Host, Guest] {
            all.push((from, packet(b"MPK1", &[flags], &[9; 16])));
        }
    }
    for from in [Host, Guest] {
        all.push((from, packet(b"MAW1", &[0x7fff_0000], &[])));
        all.push((from, packet(b"MAW1", &[0x4fff_0005], &[0, 2, 1, 1, 2, 2, 3, 3, 4, 4])));
        all.push((from, packet(b"MAW1", &[0x4fff_0004], &[0, 2, 1, 1, 2, 2, 3, 3])));
        all.push((from, packet(b"MAW1", &[0x0100], &[])));
        all.push((from, packet(b"MAW1", &[0x8400_0201], &[0x80, 5])));
    }
    all
}

fn receive(link: &mut dyn LinkChannel) -> Option<Vec<u8>> {
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        if let Some(packet) = link.try_recv() {
            return Some(packet);
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    None
}

fn guarded(link: impl LinkChannel + 'static) -> Guarded {
    Guarded::new(Box::new(link))
}

/// Floppy hosting for RetroArch, and Floppy joining a RetroArch host.
fn over_retroarch() -> (Guarded, Guarded) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(at) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let me = || Player {
        crc: 5,
        nick: "Mika".into(),
    };
    let hosting = std::thread::spawn(move || host(listener, &me(), &Cancel::new()));
    let guest = join(at, &me(), &Cancel::new()).unwrap();
    (guarded(hosting.join().unwrap().unwrap()), guarded(guest))
}

fn over_floppy() -> (Guarded, Guarded) {
    let port = common::free_port();
    let hosting = std::thread::spawn(move || TcpLink::host("127.0.0.1", port));
    let guest = TcpLink::join_until("127.0.0.1", port, Duration::from_secs(5), &Cancel::new()).unwrap();
    (guarded(hosting.join().unwrap().unwrap()), guarded(guest))
}

#[test]
fn whole_games_cross_both_links_with_nothing_left_out() {
    for (name, (mut hosting, mut guest)) in [("RetroArch", over_retroarch()), ("Floppy", over_floppy())] {
        let games = [wireless(Host, Guest), wireless(Guest, Host), cables(), wireless(Host, Guest)];
        for (n, (from, sent)) in games.concat().into_iter().enumerate() {
            let (a, b) = match from {
                Host => (&mut hosting, &mut guest),
                Guest => (&mut guest, &mut hosting),
            };
            a.send(0, &sent);
            assert_eq!(receive(b).as_ref(), Some(&sent), "{name}, packet {n} from {from:?}");
        }
        assert!(!hosting.gave_up() && !guest.gave_up());
    }
}

/// What a link would give, all there at once.
struct Heap(VecDeque<Vec<u8>>);

impl LinkChannel for Heap {
    fn send(&mut self, _: i32, _: &[u8]) {}
    fn try_recv(&mut self) -> Option<Vec<u8>> {
        self.0.pop_front()
    }
}

#[test]
fn a_bad_packet_is_left_out_and_the_next_one_arrives() {
    let good = packet(b"MPK1", &[2], &[0; 16]);
    let mut link = guarded(Heap([b"bad".to_vec(), good.clone(), vec![], good.clone()].into()));
    assert_eq!(link.try_recv(), Some(good.clone()));
    assert_eq!(link.try_recv(), Some(good));
    assert_eq!(link.try_recv(), None);
    assert!(!link.gave_up());
}

#[test]
fn too_many_bad_ones_stop_the_link_for_good() {
    let good = packet(b"MPK1", &[2], &[0; 16]);
    let mut heap: VecDeque<_> = vec![b"bad".to_vec(); MAX_REFUSED as usize].into();
    heap.push_back(good);
    let mut link = guarded(Heap(heap));
    assert_eq!(link.try_recv(), None);
    assert!(link.gave_up());
    assert_eq!(link.try_recv(), None, "a packet passed after the link was given up on");
}

/// The game gets its turn, however much of it there is.
#[test]
fn packets_out_of_turn_do_not_hold_the_game() {
    struct Endless(Vec<u8>, u32);
    impl LinkChannel for Endless {
        fn send(&mut self, _: i32, _: &[u8]) {}
        fn try_recv(&mut self) -> Option<Vec<u8>> {
            self.1 += 1;
            assert!(self.1 < 1000, "it never stops reading");
            Some(self.0.clone())
        }
    }
    let mut link = guarded(Endless(packet(b"RFU1", &[5, 1], &[0; 92]), 0));
    while link.try_recv().is_some() {}
    assert!(!link.gave_up());
}
