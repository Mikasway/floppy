use std::collections::BTreeMap;

use slot_retro::ButtonMask;

use crate::same_machine::{self, Said, SameMachine};

pub const DELAY: u64 = 3;

const PACKET: usize = 11;

const KIND_MASK: u8 = 0;
const KIND_STATE: u8 = 1;
const KIND_STATE_END: u8 = 2;
const KIND_READY: u8 = 3;

const CHUNK: usize = 60_000;

/// The largest state a joiner takes from the wire. A longer one is dropped whole.
pub const MAX_STATE_BYTES: usize = 16 * 1024 * 1024;

/// How far past the frame being run a button mask may be stamped.
pub const MASK_WINDOW: u64 = 600;

pub fn encode(frame: u64, mask: ButtonMask) -> [u8; PACKET] {
    let mut out = [0u8; PACKET];
    out[0] = KIND_MASK;
    out[1..9].copy_from_slice(&frame.to_le_bytes());
    out[9..].copy_from_slice(&mask.0.to_le_bytes());
    out
}

pub fn decode(buf: &[u8]) -> Option<(u64, ButtonMask)> {
    if buf.len() != PACKET || buf[0] != KIND_MASK {
        return None;
    }
    let frame = u64::from_le_bytes(buf[1..9].try_into().ok()?);
    let mask = u16::from_le_bytes(buf[9..].try_into().ok()?);
    Some((frame, ButtonMask(mask)))
}

pub fn ready_packet() -> [u8; 1] {
    [KIND_READY]
}

pub fn state_packets(state: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = state
        .chunks(CHUNK)
        .map(|c| {
            let mut p = Vec::with_capacity(c.len() + 1);
            p.push(KIND_STATE);
            p.extend_from_slice(c);
            p
        })
        .collect();
    match out.last_mut() {
        Some(last) => last[0] = KIND_STATE_END,
        None => out.push(vec![KIND_STATE_END]),
    }
    out
}

pub struct Cable {
    player: u8,
    frame: u64,
    local: BTreeMap<u64, ButtonMask>,
    remote: BTreeMap<u64, ButtonMask>,
    stalled: u32,
    primed: bool,
    incoming: Vec<u8>,
    complete: bool,
    /// No state is taken from the wire: this is the host, or the one state came or was dropped.
    closed: bool,
    peer_ready: bool,
    /// Both sides run one machine, checked as they go.
    same: Option<SameMachine>,
}

impl Cable {
    /// A cable between two pads of one machine.
    pub fn shared(player: u8) -> Self {
        Cable {
            same: Some(SameMachine::default()),
            ..Cable::new(player)
        }
    }

    pub fn same(&mut self) -> Option<&mut SameMachine> {
        self.same.as_mut()
    }

    /// Both sides go on from `frame`, idle for as long as the first masks take to cross. The
    /// joiner takes one more state first.
    pub fn restart(&mut self, frame: u64) {
        let idle: BTreeMap<u64, ButtonMask> =
            (frame..frame + DELAY).map(|f| (f, ButtonMask::default())).collect();
        self.frame = frame;
        self.local = idle.clone();
        self.remote = idle;
        self.stalled = 0;
        if self.player != 0 {
            self.primed = false;
            self.closed = false;
            self.complete = false;
            self.incoming = Vec::new();
        }
    }

    pub fn new(player: u8) -> Self {
        let idle = ButtonMask::default();
        let seed: BTreeMap<u64, ButtonMask> = (0..DELAY).map(|f| (f, idle)).collect();
        Cable {
            player,
            frame: 0,
            local: seed.clone(),
            remote: seed,
            stalled: 0,
            primed: player == 0,
            incoming: Vec::new(),
            complete: false,
            closed: player == 0,
            peer_ready: player != 0,
            same: None,
        }
    }

    pub fn primed(&self) -> bool {
        self.primed
    }

    pub fn armed(&self) -> bool {
        self.primed && self.peer_ready
    }

    pub fn take_state(&mut self) -> Option<Vec<u8>> {
        if !self.complete {
            return None;
        }
        self.complete = false;
        Some(std::mem::take(&mut self.incoming))
    }

    pub fn prime(&mut self) {
        self.primed = true;
    }

    pub fn player(&self) -> u8 {
        self.player
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn stalled(&self) -> u32 {
        self.stalled
    }

    pub fn sample(&mut self, mask: ButtonMask) -> [u8; PACKET] {
        let frame = self.frame + DELAY;
        let mask = *self.local.entry(frame).or_insert(mask);
        encode(frame, mask)
    }

    pub fn accept(&mut self, buf: &[u8]) -> bool {
        match buf.first() {
            Some(&KIND_READY) => {
                self.peer_ready = true;
                return true;
            }
            Some(&kind @ (KIND_STATE | KIND_STATE_END)) => {
                self.take_chunk(&buf[1..], kind == KIND_STATE_END);
                return true;
            }
            _ => {}
        }
        if let (Some(same), Some(said)) = (&mut self.same, same_machine::read(buf)) {
            match said {
                Said::Print(frame, print) if self.player == 0 => same.theirs(frame, print),
                Said::Restart(to) if self.player != 0 && same.takes_restart(to, self.frame) => {
                    self.restart(to);
                }
                Said::Split => same.split(),
                _ => return false,
            }
            return true;
        }
        let Some((frame, mask)) = decode(buf) else {
            return false;
        };
        if frame < self.frame || frame > self.frame.saturating_add(MASK_WINDOW) {
            return false;
        }
        self.remote.insert(frame, mask);
        true
    }

    /// A piece of the host's state, read and dropped once no state is taken any more.
    fn take_chunk(&mut self, chunk: &[u8], last: bool) {
        if self.closed {
            return;
        }
        if self.incoming.len() + chunk.len() > MAX_STATE_BYTES {
            self.incoming = Vec::new();
            self.closed = true;
            return;
        }
        self.incoming.extend_from_slice(chunk);
        if last {
            self.complete = true;
            self.closed = true;
        }
    }

    pub fn ready(&self) -> Option<(ButtonMask, ButtonMask)> {
        if !self.primed {
            return None;
        }
        let mine = *self.local.get(&self.frame)?;
        let theirs = *self.remote.get(&self.frame)?;
        match self.player {
            0 => Some((mine, theirs)),
            _ => Some((theirs, mine)),
        }
    }

    pub fn advance(&mut self) {
        self.local.remove(&self.frame);
        self.remote.remove(&self.frame);
        self.frame += 1;
        self.stalled = 0;
    }

    pub fn stall(&mut self) {
        self.stalled = self.stalled.saturating_add(1);
    }
}

pub const QUIET_FRAMES: u32 = 60;
