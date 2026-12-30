//! The music player: the tapes of the card on a shelf of their own, their tracks in a list, and
//! the one that plays. The app asks and draws, [`deck::Deck`] makes the sound.

mod bounded;
pub mod deck;
pub mod decode;
mod door;
pub mod faces;
mod flac_head;
mod id3;
pub mod levels;
pub mod library;
mod mp4_moov;
mod off;
mod ogg_head;
pub mod playlist;
mod on_wall;
mod scene;
mod screen;
mod shelf;
pub mod source;
pub mod stream;
pub mod tags;
pub mod under_lid;
pub mod wav;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use slot_input::Millis;
use slot_ui::music::{PlayerView, COLUMNS, IN_SIGHT};
use slot_store::music::{has_music, Album};

use deck::{Heard, Order};
use levels::Bars;
use library::Library;
use playlist::{Playlist, Repeat};
use stream::End;

/// A file that can't be read is passed over by itself after this, when its message is in sight.
pub const BAD_HOLD_MS: Millis = 5_000;
/// The bars change as often as the screen is drawn again for what moves, see [`faces`].
const LEVELS_MS: Millis = faces::MOVES_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Shelf,
    List,
    Player,
}

/// The track in the player.
struct Loaded {
    list: Playlist,
    ms: u64,
    playing: bool,
    /// The player paused it, and nothing takes its place until it plays again.
    held: bool,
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
    /// The first row of tapes in sight, and where the case is on its way to it.
    top: usize,
    glide: f32,
    row: usize,
    row_since: Millis,
    loaded: Option<Loaded>,
    shelf: shelf::ShelfMusic,
    /// The last start, of the player's track or of the shelf's: never both at once.
    turn: u64,
    bad: Option<Bad>,
    shuffle: bool,
    repeat: Repeat,
    levels: Bars,
    levels_at: Millis,
    /// The track whose title is up in the player, and since when: a long one goes by.
    titled: Option<PathBuf>,
    titled_at: Millis,
    /// Since when the tape of the player is in it.
    put_in: Option<Millis>,
    /// The player as it was turned off, while its tape comes out.
    leaving: Option<(PlayerView, Millis)>,
    /// Where the player was opened from.
    came_from: View,
    /// Said once the folder is read: there was more on it than the shelf takes.
    pub(super) cut: bool,
}

fn seed() -> u64 {
    u64::from_le_bytes(crate::sync::proto::random())
}

impl Music {
    pub fn new(root: Option<&Path>) -> Music {
        Music {
            there: root.is_some_and(has_music),
            library: Library::new(root),
            view: View::Shelf,
            album: 0,
            top: 0,
            glide: 0.0,
            row: 0,
            row_since: 0,
            loaded: None,
            shelf: Default::default(),
            turn: 0,
            bad: None,
            shuffle: false,
            repeat: Repeat::Off,
            levels: Bars::default(),
            levels_at: 0,
            titled: None,
            titled_at: 0,
            put_in: None,
            leaving: None,
            came_from: View::Shelf,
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

    /// A file that could not be read is about to give way to the next.
    pub(crate) fn passes(&self) -> bool {
        self.bad.as_ref().is_some_and(|b| b.goes_on)
    }

    pub fn playing(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| l.playing)
    }

    /// The track in the player: its file, and how far it is.
    pub fn track(&self) -> Option<(&slot_store::music::Track, u64)> {
        self.loaded.as_ref().map(|l| (l.list.track(), l.ms))
    }

    /// Its title, that in its file once it is read.
    pub fn track_title(&self) -> Option<String> {
        let list = &self.loaded.as_ref()?.list;
        Some(self.library.title(&list.album, list.at()))
    }

    /// How long it is, once its file has said so.
    pub fn track_length(&self) -> Option<u64> {
        let list = &self.loaded.as_ref()?.list;
        self.library.length(&list.album, list.at()).flatten()
    }

    /// What must be in the ring.
    pub fn order(&self) -> Option<Order> {
        let loaded = self.loaded.as_ref().filter(|l| l.live)?;
        Some(Order {
            turn: self.turn,
            path: loaded.list.track().path.clone(),
            from_ms: loaded.ms,
            paused: !loaded.playing,
            soft: false,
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
        loaded.held = false;
        if !loaded.live {
            loaded.live = true;
            self.shelf.live = false;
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

    fn load(&mut self, album: Arc<Album>, at: usize, now: Millis) {
        // Another track of the tape that is in it moves no tape.
        if self.loaded.as_ref().is_none_or(|l| l.list.album.dir != album.dir) {
            self.put_in = Some(now);
        }
        let mut list = Playlist::new(album, at);
        list.shuffle(self.shuffle.then(seed));
        self.loaded = Some(Loaded { list, ms: 0, playing: false, held: false, live: false });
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

    /// Back or forward in the track, playing if it was. Its last second is as far as it goes,
    /// or where it is: the length of an `.mp3` can be guessed too short.
    fn seek(&mut self, by_ms: i64) {
        let end = self.track_length().map_or(u64::MAX, |ms| ms.saturating_sub(1_000));
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        loaded.ms = loaded.ms.saturating_add_signed(by_ms).min(end.max(loaded.ms));
        loaded.live = false;
        if loaded.playing {
            self.play();
        }
    }

    fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if let Some(loaded) = &mut self.loaded {
            loaded.list.shuffle(self.shuffle.then(seed));
        }
    }

    /// On to what follows by itself, or past a file that can't be read.
    fn go_on(&mut self) {
        let Some(loaded) = &mut self.loaded else {
            return;
        };
        let passed = self.bad.take().is_some();
        let more = loaded.list.go_on(self.repeat, passed);
        self.restart(more);
    }

    /// What the ring says of the track. `card_in`: a file that can't be read is its own fault,
    /// not that of a card taken out.
    pub fn heard(&mut self, heard: Heard, now: Millis, card_in: bool) {
        if heard.turn != self.turn {
            return;
        }
        if self.shelf.live {
            return self.shelf_heard(heard, now, card_in);
        }
        let Some(loaded) = self.loaded.as_mut().filter(|l| l.live) else {
            return;
        };
        if heard.ms > loaded.ms {
            loaded.list.read();
        }
        loaded.ms = heard.ms;
        if now.saturating_sub(self.levels_at) >= LEVELS_MS {
            (self.levels, self.levels_at) = (heard.levels, now);
        }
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
            self.settle();
            match self.here().map(|a| a.tracks.len()) {
                Some(n) => self.row = self.row.min(n - 1),
                None => self.view = View::Shelf,
            }
        }
        if let (true, View::List, Some(album)) = (seen, self.view, self.here().cloned()) {
            self.library.want_lengths(&album, self.loaded.as_ref().map(|l| &*l.list.album));
        }
        if let (true, View::Player, Some(loaded)) = (seen, self.view, &self.loaded) {
            self.library.want_lengths(&loaded.list.album, None);
        }
        let title = self.loaded.as_ref().map(|l| &l.list.track().path);
        if title != self.titled.as_ref() {
            (self.titled, self.titled_at) = (title.cloned(), now);
        }
        self.tick_door(now);
        self.follow();
        let away = self.top as f32 - self.glide;
        // Most of the way in a tenth of a second, whatever the frames.
        self.glide = match away.abs() < 0.02 {
            true => self.top as f32,
            false => self.glide + away * (1.0 - 0.4f32.powf(dt / 0.05)),
        };
    }

    /// The rows in sight move only as far as the tape in front asks.
    fn follow(&mut self) {
        let (row, rows) = (self.album / COLUMNS, self.albums().len().div_ceil(COLUMNS));
        let top = self.top.clamp((row + 1).saturating_sub(IN_SIGHT), row);
        self.top = top.min(rows.saturating_sub(IN_SIGHT));
    }

    /// The same, already there.
    fn settle(&mut self) {
        self.follow();
        self.glide = self.top as f32;
    }
}
