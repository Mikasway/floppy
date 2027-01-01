//! The sound's side of the player: carries out what the shelf asks of it, and says how far it is.
//! The one place where music meets the ring, so that a game always finds it free.

use std::path::PathBuf;
use std::sync::Arc;

use super::levels::Bars;
use super::stream::{End, Stream};
use crate::audio::Ring;

/// The track that must be in the ring. `None` in its place: no music at all.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Another number is another start, even of the same track.
    pub turn: u64,
    pub path: PathBuf,
    pub from_ms: u64,
    pub paused: bool,
    /// It fades when it is stopped, rather than being cut.
    pub soft: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    pub turn: u64,
    pub ms: u64,
    pub end: Option<End>,
    /// How loud it is at this moment, from the lows to the highs.
    pub levels: Bars,
}

#[derive(Default)]
pub struct Deck {
    stream: Option<(u64, Stream)>,
    sounding: bool,
}

impl Deck {
    pub fn sync(&mut self, order: Option<Order>, ring: &Arc<Ring>, volume: u8) -> Option<Heard> {
        self.sounding = order.as_ref().is_some_and(|o| !o.paused);
        let turn = order.as_ref().map(|o| o.turn);
        if self.stream.as_ref().map(|(turn, _)| *turn) != turn {
            // The one before is out of the ring before another goes in.
            self.stream = None;
        }
        let order = order?;
        if self.stream.is_none() {
            match Stream::start(&order.path, order.from_ms, volume, ring.clone()) {
                Ok(mut stream) => {
                    stream.soft = order.soft;
                    self.stream = Some((order.turn, stream));
                }
                Err(e) => {
                    eprintln!("slot: music: {e}");
                    let (turn, ms) = (order.turn, order.from_ms);
                    return Some(Heard { turn, ms, end: Some(End::Bad), ..Heard::default() });
                }
            }
        }
        let (turn, stream) = self.stream.as_ref()?;
        stream.set_paused(order.paused);
        stream.set_volume(volume);
        Some(Heard { turn: *turn, ms: stream.ms(), end: stream.end(), levels: stream.levels() })
    }

    /// Keeps the output open through a silence in the music.
    pub fn sounding(&self) -> bool {
        self.sounding
    }
}
