//! What a packet of gpSP must be before the core is given it, whichever link it came over: a
//! known signature and type, the exact length of that type, sizes and numbers that agree, and a
//! turn at which the core could be waiting for it.
//!
//! The formats are the ones gpSP writes in `rfu.c` (RFU1, the wireless adapter) and
//! `serial_proto.c` (MPK1, the Pokémon cable, and MAW1, the Advance Wars cable).

use std::collections::VecDeque;

/// The longest packet gpSP writes: a cable one, a head of 8 bytes and 255 half-words.
pub const LONGEST: usize = 8 + 255 * 2;

/// Malformed packets put up with in one game. gpSP itself never writes one.
pub const MAX_REFUSED: u32 = 32;

/// Packets let through out of turn: the core may be in a room from before this link, which only
/// its answers show. As many as it keeps waiting.
const TRIAL: u8 = 8;

/// Rooms remembered: a request can name one that was just closed.
const ROOMS: usize = 32;

/// A well-formed packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    /// A room is open, under this number.
    Room(u16),
    Ask(u16),
    Seated(Seat),
    NoSeat,
    Leave(Seat),
    FromRoom,
    FromGuest(Seat),
    /// The cable's: both ends say the same things, at any time.
    Cable,
}

/// One of the four of a room, and the number it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seat {
    at: usize,
    id: u16,
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn read(packet: &[u8]) -> Option<Said> {
    let (kind, about) = (word(packet, 4)?, word(packet, 8));
    match &packet[..4] {
        b"RFU1" => radio(kind, about?, packet.len()),
        b"MPK1" => pokemon(kind, packet.len()),
        b"MAW1" => advance_wars(kind, packet),
        _ => None,
    }
}

fn radio(kind: u32, about: u32, len: usize) -> Option<Said> {
    let id = about as u16;
    let seat = Seat {
        at: (about >> 16 & 0xff) as usize,
        id,
    };
    let numbered = id != 0 && about >> 16 == 0;
    let seated = seat.at < 4 && about >> 24 == 0;
    match (kind, len) {
        (0, 36) if numbered => Some(Said::Room(id)),
        (1, 16) if numbered => Some(Said::Ask(id)),
        (2, 16) if seated && id != 0 => Some(Said::Seated(seat)),
        (3, 16) if about == 0 => Some(Said::NoSeat),
        // A room can also send away a seat nobody took, which has no number.
        (4, 16) if seated => Some(Said::Leave(seat)),
        (5, 104) if about <= 90 => Some(Said::FromRoom),
        (6, 104) if about >> 24 <= 16 && seat.at < 4 && id != 0 => Some(Said::FromGuest(seat)),
        (7, 16) if seated && id != 0 => Some(Said::FromGuest(seat)),
        _ => None,
    }
}

/// A state of 0 to 2, and the top bit when data follows, which only a connected game sends.
fn pokemon(flags: u32, len: usize) -> Option<Said> {
    (len == 24 && matches!(flags, 0..=2 | 0x8000_0002)).then_some(Said::Cable)
}

/// A command, a state of 0 to 2, and how many half-words follow.
fn advance_wars(flags: u32, packet: &[u8]) -> Option<Said> {
    let (command, state, count) = (flags >> 16, flags >> 8 & 0xff, (flags & 0xff) as usize);
    if packet.len() != 8 + count * 2 {
        return None;
    }
    let good = match (state, count) {
        (0 | 2, 0) => true,
        (1, 0) => command == 0,
        // The game's own size comes first, without itself nor the one or two words at the end.
        (0, _) => {
            let says = u16::from_be_bytes([packet[8], packet[9]]) as usize;
            command == 0x4fff && (count == (says + 2).min(255) || count == (says + 3).min(255))
        }
        (2, _) => true,
        _ => false,
    };
    good.then_some(Said::Cable)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// Well formed, but the core waits for no such thing: left out, and nobody's fault. One sent
    /// just before a room closed comes in just after.
    OutOfTurn,
    Refused,
}

/// Judges what comes in during one game, by what both sides have said since it began.
#[derive(Debug)]
pub struct Gate {
    /// The rooms this side opened.
    rooms: VecDeque<u16>,
    /// The seats this side gave.
    guests: [Option<u16>; 4],
    /// This side sent a room's data, so it has a guest, known here or not.
    hosting: bool,
    asked: bool,
    /// The seat the other side gave.
    seat: Option<Seat>,
    trial: u8,
    refused: u32,
}

impl Default for Gate {
    fn default() -> Gate {
        Gate {
            rooms: VecDeque::new(),
            guests: [None; 4],
            hosting: false,
            asked: false,
            seat: None,
            trial: TRIAL,
            refused: 0,
        }
    }
}

impl Gate {
    /// What the core here has sent.
    pub fn sent(&mut self, packet: &[u8]) {
        match read(packet) {
            Some(Said::Room(id)) => {
                self.seat = None;
                if !self.rooms.contains(&id) {
                    self.rooms.truncate(ROOMS - 1);
                    self.rooms.push_front(id);
                }
            }
            Some(Said::Ask(_)) => self.asked = true,
            Some(Said::Seated(seat)) => self.guests[seat.at] = Some(seat.id),
            Some(Said::Leave(seat)) => self.leave(seat),
            Some(Said::FromRoom) => {
                self.seat = None;
                self.hosting = true;
            }
            Some(Said::FromGuest(seat)) => self.sit(seat),
            Some(Said::NoSeat | Said::Cable) | None => {}
        }
    }

    pub fn judge(&mut self, packet: &[u8]) -> Verdict {
        let Some(said) = read(packet) else {
            self.refused += 1;
            return Verdict::Refused;
        };
        let in_turn = match said {
            Said::Room(_) | Said::Cable => true,
            Said::Ask(id) => self.rooms.contains(&id),
            Said::Seated(_) | Said::NoSeat => self.asked,
            Said::Leave(seat) => self.seat == Some(seat) || self.knows(seat),
            Said::FromRoom => self.seat.is_some(),
            Said::FromGuest(seat) => self.knows(seat),
        };
        if !in_turn {
            // For nobody: a core in a room would take it for its own.
            if self.trial == 0 || matches!(said, Said::Leave(Seat { id: 0, .. })) {
                return Verdict::OutOfTurn;
            }
            self.trial -= 1;
        }
        match said {
            Said::Seated(seat) if in_turn => self.sit(seat),
            Said::NoSeat => self.asked = false,
            Said::Leave(seat) => self.leave(seat),
            _ => {}
        }
        Verdict::Pass
    }

    /// Too much of what came in was malformed: the link is not worth keeping.
    pub fn gave_up(&self) -> bool {
        self.refused >= MAX_REFUSED
    }

    fn knows(&self, seat: Seat) -> bool {
        seat.id != 0 && self.guests[seat.at].map_or(self.hosting, |id| id == seat.id)
    }

    fn sit(&mut self, seat: Seat) {
        self.seat = Some(seat);
        self.asked = false;
        self.hosting = false;
    }

    fn leave(&mut self, seat: Seat) {
        if self.seat == Some(seat) {
            self.seat = None;
        }
        if self.guests[seat.at] == Some(seat.id) {
            self.guests[seat.at] = None;
        }
    }
}
