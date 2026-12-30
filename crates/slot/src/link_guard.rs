//! A link to a gpSP game with [`Gate`] in the middle: the core is only given what passes.

use slot_retro::LinkChannel;

use crate::link_packet::{Gate, Verdict};

/// Packets left out before the game gets its turn back.
const LEFT_OUT: usize = 64;

pub struct Guarded {
    link: Box<dyn LinkChannel>,
    gate: Gate,
}

impl Guarded {
    pub fn new(link: Box<dyn LinkChannel>) -> Guarded {
        Guarded {
            link,
            gate: Gate::default(),
        }
    }
}

impl LinkChannel for Guarded {
    fn send(&mut self, flags: i32, buf: &[u8]) {
        self.gate.sent(buf);
        self.link.send(flags, buf);
    }

    fn try_recv(&mut self) -> Option<Vec<u8>> {
        for _ in 0..LEFT_OUT {
            if self.gate.gave_up() {
                return None;
            }
            let packet = self.link.try_recv()?;
            if self.gate.judge(&packet) == Verdict::Pass {
                return Some(packet);
            }
        }
        None
    }

    fn is_closed(&self) -> bool {
        self.link.is_closed()
    }

    fn send_end(&mut self) {
        self.link.send_end();
    }

    fn peer_ended(&self) -> bool {
        self.link.peer_ended()
    }

    fn gave_up(&self) -> bool {
        self.gate.gave_up() || self.link.gave_up()
    }
}
