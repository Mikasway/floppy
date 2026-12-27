//! The music player: the tapes of the card on a shelf of their own, their tracks in a list, and
//! the one that plays. The app asks and draws, [`deck::Deck`] makes the sound.

pub mod deck;
pub mod faces;
pub mod library;
pub mod playlist;
mod on_wall;
mod scene;
mod screen;
pub mod stream;
pub mod wav;

use std::path::Path;
use std::sync::Arc;

use slot_input::Millis;
use slot_store::music::{has_music, Album};

use deck::{Heard, Order};
use library::Library;
use playlist::Playlist;
use stream::End;

/// A file that can't be read is passed over by itself after this, when its message is in sight.
pub const BAD_HOLD_MS: Millis = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Shelf,
    List,
}

/// The track in the player.
struct Loaded {
    list: Playlist,
    ms: u64,
    playing: bool,
    /// It has its place in the ring, playing or paused. Without: it starts again from `ms`.
    live: bool,
}

/// The file whose message is up, and whether the next one follows by itself.
struct Bad {
    file: String,
    since: Millis,
    goes_on: bool,
}

pub struct Music {
    /// `Music/` is on the card.
    there: bool,
    library: Library,
    view: View,
    album: usize,
    /// Where the row of tapes is on its way to `album`.
    glide: f32,
    row: usize,
    row_since: Millis,
    loaded: Option<Loaded>,
    turn: u64,
    bad: Option<Bad>,
    /// Said once the folder is read: there was more on it than the shelf takes.
    pub(super) cut: bool,
}

impl Music {
    pub fn new(root: Option<&Path>) -> Music {
        Music {
            there: root.is_some_and(has_music),
            library: Library::new(root),
            view: View::Shelf,
            album: 0,
            glide: 0.0,
            row: 0,
            row_since: 0,
            loaded: None,
            turn: 0,
            bad: None,
            cut: false,
        }
    }

    /// The card was read again.
    pub fn rescan(&mut self, root: &Path) {
        self.there = has_music(root);
        self.library.stale();
    }

    /// Whether there is a shelf for it.
    pub fn there(&self) -> bool {
        self.there
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn albums(&self) -> &[Arc<Album>] {
        &self.library.albums
    }

    fn here(&self) -> Option<&Arc<Album>> {
        self.library.albums.get(self.album)
    }

    /// The file that could not be read, while its message is up.
    pub fn bad(&self) -> Option<&str> {
        self.bad.as_ref().map(|b| b.file.as_str())
    }

    pub fn playing(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.playing)
    }

    /// The track in the player: its file, and how far it is.
    pub fn track(&self) -> Option<(&slot_store::music::Track, u64)> {
        self.loaded.as_ref().map(|l| (l.list.track(), l.ms))
    }

    /// What must be in the ring.
    pub fn order(&self) -> Option<Order> {
        let loaded = self.loaded.as_ref().filter(|l| l.live)?;
        Some(Order {
            turn: self.turn,
            path: loaded.list.track().path.clone(),
            from_ms: loaded.ms,
            paused: !loaded.playing,
        })
    }

    /// Stops and keeps its place, with no file left open: a game, sleep, the card taken out.
    pub fn rest(&mut self) {
        self.bad = None;
        if let Some(loaded) = &mut self.loaded {
            loaded.playing = false;
            loaded.live = false;
        }
    }

    fn play(&mut self) {
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        self.bad = None;
        loaded.playing = true;
        if !loaded.live {
            loaded.live = true;
            self.turn += 1;
        }
    }

    /// The loaded track from its start.
    fn restart(&mut self, playing: bool) {
        if let Some(loaded) = &mut self.loaded {
            loaded.ms = 0;
            loaded.live = false;
            loaded.playing = false;
        }
        if playing {
            self.play();
        }
    }

    fn load(&mut self, album: Arc<Album>, at: usize) {
        self.loaded = Some(Loaded { list: Playlist::new(album, at), ms: 0, playing: false, live: false });
        self.play();
    }

    /// The track before or after, playing if this one was.
    fn step(&mut self, by: isize) {
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        loaded.list.step(by);
        let playing = loaded.playing;
        self.restart(playing);
    }

    /// On to the next track by itself; at the end of the tape it stops.
    fn go_on(&mut self) {
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        self.bad = None;
        let more = loaded.list.go_on();
        self.restart(more);
    }

    /// What the ring says of the track. `card_in`: a file that can't be read is its own fault,
    /// not that of a card taken out.
    pub fn heard(&mut self, heard: Heard, now: Millis, card_in: bool) {
        if heard.turn != self.turn {
            return;
        }
        let Some(loaded) = self.loaded.as_mut().filter(|l| l.live) else {
            return;
        };
        if heard.ms > loaded.ms {
            loaded.list.read();
        }
        loaded.ms = heard.ms;
        match heard.end {
            None => {}
            Some(End::Done) => self.go_on(),
            Some(End::Bad) if !card_in => self.rest(),
            Some(End::Bad) => {
                let (file, goes_on) = (loaded.list.track().file.clone(), loaded.list.unreadable());
                self.rest();
                self.bad = Some(Bad { file, since: now, goes_on });
            }
        }
    }

    /// `seen`: the shelf is on the screen. Out of sight, no message holds the music.
    pub fn tick(&mut self, now: Millis, dt: f32, seen: bool) {
        if let Some(bad) = &self.bad {
            match (seen, bad.goes_on) {
                (false, false) => self.bad = None,
                (true, false) => {}
                (seen, true) if !seen || now.saturating_sub(bad.since) >= BAD_HOLD_MS => self.go_on(),
                _ => {}
            }
        }
        if seen {
            self.library.want();
        }
        let was = self.here().map(|a| a.dir.clone());
        if let Some(cut) = self.library.poll() {
            self.cut = cut;
            // The same tape stays in front, wherever it is now.
            let same = self.library.albums.iter().position(|a| Some(&a.dir) == was.as_ref());
            self.album = same.unwrap_or(self.album.min(self.library.albums.len().saturating_sub(1)));
            self.glide = self.album as f32;
            match self.here().map(|a| a.tracks.len()) {
                Some(n) => self.row = self.row.min(n - 1),
                None => self.view = View::Shelf,
            }
        }
        if let (true, View::List, Some(album)) = (seen, self.view, self.here().cloned()) {
            self.library.want_lengths(&album);
        }
        let away = self.album as f32 - self.glide;
        // Most of the way in a tenth of a second, whatever the frames.
        self.glide = match away.abs() < 0.02 {
            true => self.album as f32,
            false => self.glide + away * (1.0 - 0.65f32.powf(dt / 0.05)),
        };
    }
}
