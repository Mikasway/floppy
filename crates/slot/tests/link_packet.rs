//! What passes and what does not, on the packets gpSP writes. No network and no core here.

use slot::link_packet::{Gate, Verdict, LONGEST, MAX_REFUSED};
use Verdict::{OutOfTurn, Pass, Refused};

fn head(tag: &[u8; 4], words: &[u32], body: usize) -> Vec<u8> {
    let mut p = tag.to_vec();
    p.extend(words.iter().flat_map(|w| w.to_be_bytes()));
    p.resize(p.len() + body, 0);
    p
}

fn radio(kind: u32, about: u32) -> Vec<u8> {
    head(b"RFU1", &[kind, about], [24, 4, 4, 4, 4, 92, 92, 4][kind as usize])
}

fn seat(at: u32, id: u32) -> u32 {
    at << 16 | id
}

fn wars(command: u32, state: u32, words: &[u16]) -> Vec<u8> {
    let mut p = head(b"MAW1", &[command << 16 | state << 8 | words.len() as u32], 0);
    p.extend(words.iter().flat_map(|w| w.to_be_bytes()));
    p
}

/// The game's own packet: its size, the words, and `tail` more.
fn wars_packet(says: usize, tail: usize) -> Vec<u8> {
    let mut words = vec![7; (says + tail + 1).min(255)];
    words[0] = says as u16;
    wars(0x4fff, 0, &words)
}

/// A gate used up: nothing out of turn passes any more.
fn strict() -> Gate {
    let mut gate = Gate::default();
    while gate.judge(&radio(5, 1)) == Pass {}
    gate
}

#[test]
fn every_packet_gpsp_writes_is_well_formed() {
    let mut good = vec![
        radio(0, 1),
        radio(0, 0xffff),
        radio(1, 0xffff),
        radio(2, seat(3, 0xffff)),
        radio(3, 0),
        radio(4, seat(3, 9)),
        // A seat nobody took, sent away with the rest: for nobody, but not malformed.
        radio(4, seat(2, 0)),
        radio(5, 0),
        radio(5, 90),
        radio(6, seat(0, 1)),
        radio(6, 16 << 24 | seat(3, 9)),
        radio(7, seat(3, 9)),
        head(b"MPK1", &[0], 16),
        head(b"MPK1", &[1], 16),
        head(b"MPK1", &[2], 16),
        head(b"MPK1", &[0x8000_0002], 16),
        wars(0x7fff, 0, &[]),
        wars(0, 1, &[]),
        wars(0, 2, &[]),
        wars(0x9c00, 2, &[]),
        wars(0x9c00, 2, &[0x8001]),
        wars(0x9c00, 2, &[0x8001; 255]),
    ];
    for says in [0, 1, 20, 200, 253, 255] {
        good.extend([wars_packet(says, 1), wars_packet(says, 2)]);
    }
    assert_eq!(good.iter().map(Vec::len).max(), Some(LONGEST));
    for packet in good {
        assert_ne!(Gate::default().judge(&packet), Refused, "{packet:x?}");
    }
}

#[test]
fn what_does_not_agree_with_itself_is_refused() {
    let mut bad = vec![
        vec![],
        b"RFU1".to_vec(),
        b"hello".to_vec(),
        head(b"RFU2", &[0, 1], 24),
        head(b"RFU1", &[8, 1], 4),
        head(b"RFU1", &[u32::MAX, 1], 92),
        radio(0, 0),
        radio(0, 0x1_0001),
        radio(1, 0),
        radio(1, 0x1_0001),
        radio(2, seat(4, 9)),
        radio(2, seat(1, 0)),
        radio(2, 1 << 24 | 9),
        radio(3, 1),
        radio(4, seat(4, 9)),
        radio(5, 91),
        radio(5, 0x8000_0001),
        radio(6, 17 << 24 | 9),
        radio(6, 255 << 24 | 9),
        radio(6, seat(4, 9)),
        radio(6, 16 << 24),
        radio(7, seat(4, 9)),
        radio(7, 0),
        head(b"MPK1", &[3], 16),
        head(b"MPK1", &[0x8000_0001], 16),
        head(b"MPK1", &[0x4000_0002], 16),
        wars(0, 3, &[]),
        wars(5, 1, &[]),
        wars(0, 1, &[1, 2]),
        wars(0x5fff, 0, &[1, 7, 7]),
        wars(0x4fff, 0, &[9, 7, 7]),
    ];
    // One byte short, one too many, for every length there is.
    for packet in (0..8)
        .map(|k| radio(k, if k == 3 { 0 } else { 9 }))
        .chain([head(b"MPK1", &[2], 16), wars(0, 2, &[1, 2]), wars_packet(4, 1)])
    {
        assert_ne!(Gate::default().judge(&packet), Refused, "{packet:x?}");
        bad.push(packet[..packet.len() - 1].to_vec());
        bad.push([packet, vec![0]].concat());
    }
    for packet in bad {
        assert_eq!(Gate::default().judge(&packet), Refused, "{packet:x?}");
    }
}

#[test]
fn a_seat_is_only_taken_when_it_was_asked_for() {
    let mut gate = strict();
    assert_eq!(gate.judge(&radio(0, 7)), Pass);
    assert_eq!(gate.judge(&radio(2, seat(0, 9))), OutOfTurn);
    assert_eq!(gate.judge(&radio(3, 0)), OutOfTurn);
    gate.sent(&radio(1, 7));
    assert_eq!(gate.judge(&radio(5, 4)), OutOfTurn, "a room's data before a seat");
    assert_eq!(gate.judge(&radio(2, seat(0, 9))), Pass);
    assert_eq!(gate.judge(&radio(2, seat(1, 10))), OutOfTurn, "a second seat");
    assert_eq!(gate.judge(&radio(5, 4)), Pass);
    assert_eq!(gate.judge(&radio(4, seat(0, 8))), OutOfTurn, "another's leave");
    assert_eq!(gate.judge(&radio(4, seat(0, 9))), Pass);
    assert_eq!(gate.judge(&radio(5, 4)), OutOfTurn, "data after the room closed");
}

#[test]
fn a_room_only_hears_the_guest_it_seated() {
    let mut gate = strict();
    assert_eq!(gate.judge(&radio(1, 7)), OutOfTurn, "a room never opened");
    gate.sent(&radio(0, 7));
    assert_eq!(gate.judge(&radio(1, 8)), OutOfTurn, "another room");
    assert_eq!(gate.judge(&radio(1, 7)), Pass);
    assert_eq!(gate.judge(&radio(6, seat(0, 9))), OutOfTurn, "data before a seat");
    gate.sent(&radio(2, seat(0, 9)));
    gate.sent(&radio(5, 4));
    for (packet, want) in [
        (radio(6, seat(0, 9)), Pass),
        (radio(7, seat(0, 9)), Pass),
        (radio(6, seat(0, 10)), OutOfTurn),
        (radio(5, 4), OutOfTurn),
        (radio(4, seat(0, 9)), Pass),
        (radio(6, seat(0, 9)), Pass),
    ] {
        // Once it left, its last words still pass: the core knows the numbers better.
        assert_eq!(gate.judge(&packet), want, "{:x?}", &packet[..12]);
    }
}

/// The link was cut and made again while both games stayed in their room.
#[test]
fn a_room_from_before_the_link_goes_on() {
    let mut guest = Gate::default();
    for _ in 0..200 {
        assert_eq!(guest.judge(&radio(5, 4)), Pass);
        guest.sent(&radio(7, seat(0, 9)));
    }
    let mut room = Gate::default();
    for _ in 0..200 {
        room.sent(&radio(5, 4));
        assert_eq!(room.judge(&radio(7, seat(0, 9))), Pass);
    }
}

/// gpSP would leave its room on it, whoever it was for.
#[test]
fn a_leave_for_nobody_never_passes() {
    assert_eq!(Gate::default().judge(&radio(4, seat(1, 0))), OutOfTurn);
}

#[test]
fn only_malformed_packets_end_the_link() {
    let mut gate = strict();
    for _ in 0..10_000 {
        assert_eq!(gate.judge(&radio(5, 4)), OutOfTurn);
    }
    assert!(!gate.gave_up());
    for _ in 1..MAX_REFUSED {
        gate.judge(b"?");
    }
    assert!(!gate.gave_up());
    gate.judge(b"?");
    assert!(gate.gave_up());
}

/// Any bytes at all: never a panic, and what passes keeps to the sizes the core has room for.
#[test]
fn noise_never_passes_with_a_size_it_does_not_have() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut passed = 0;
    for _ in 0..300_000 {
        let tag = [b"RFU1", b"MPK1", b"MAW1"][next() as usize % 3];
        let len = [4, 8, 10, 12, 16, 24, 36, 104][next() as usize % 8];
        let mut p = tag.to_vec();
        while p.len() < len {
            // Small numbers more often than not, or nothing would ever pass.
            p.push(if next() % 4 == 0 { next() as u8 } else { next() as u8 % 3 });
        }
        if Gate::default().judge(&p) != Pass {
            continue;
        }
        passed += 1;
        match (tag, p[7]) {
            (b"RFU1", 5) => assert!(p.len() == 104 && p[11] <= 90),
            (b"RFU1", 6) => assert!(p.len() == 104 && p[8] <= 16 && p[9] < 4),
            (b"MAW1", count) => assert_eq!(p.len(), 8 + count as usize * 2),
            _ => {}
        }
    }
    assert!(passed > 1000, "{passed} passed, and this shows little");
}
