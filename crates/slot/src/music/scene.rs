//! What the player's screens show now, from the app: the picture is made from this alone.

use slot_input::Millis;
use slot_ui::i18n::tr;
use slot_ui::music::{ListView, Notice, Page, PlayerView, Reels, Row, Scene, ShelfView, Strip, Tape, VOLUMES};

use super::screen::ROWS;
use super::levels::{BANDS, FULL};
use super::{Music, View};
use crate::app::App;

/// Tapes drawn on each side of the one in front: as many as the widest screen shows.
const BESIDE: f32 = 3.0;

fn count(tracks: usize) -> String {
    match tracks {
        1 => tr("1 track").into_owned(),
        n => tr(&format!("{n} tracks")).into_owned(),
    }
}

fn length(ms: Option<u64>) -> String {
    let Some(s) = ms.map(|ms| ms / 1000) else {
        return "--:--".into();
    };
    match s / 3600 {
        0 => format!("{:02}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

fn name_of(album: &slot_store::music::Album) -> String {
    match album.name.is_empty() {
        true => tr("Loose Tracks").into_owned(),
        false => album.name.clone(),
    }
}

/// The player's screen, when it is the one in sight.
pub fn of(app: &App) -> Option<Scene> {
    if !app.shows_music() {
        return None;
    }
    let (music, canvas) = (app.music(), app.canvas());
    let (page, ok, back) = music.page(app.now(), app.output_volume());
    let strip = music.track_title().filter(|_| matches!(page, Page::Shelf(_) | Page::List(_))).map(|title| Strip {
        title,
        playing: music.playing(),
    });
    // A child has no menu.
    let menu = matches!(page, Page::Player(_)) && !app.kid_locked();
    let scene = Scene {
        canvas: (canvas.w as u32, canvas.h as u32),
        light: app.light(),
        slot: app.console_slot,
        clock: slot_ui::time_text(app.wall_secs(), app.clock_24h()),
        page,
        strip,
        ok,
        back,
        menu,
    };
    Some(scene.settled())
}

impl Music {
    /// `page` is the shelf of the tapes, or says why it has none.
    pub(super) fn on_tapes(&self) -> bool {
        let player = self.view == View::Player && self.loaded.is_some();
        self.bad().is_none() && !player && (self.view == View::Shelf || self.here().is_none())
    }

    /// The page, what A does on it, and whether B goes back.
    fn page(&self, now: Millis, volume: u8) -> (Page, Option<&'static str>, bool) {
        if let Some(file) = self.bad() {
            let name = self.loaded.as_ref().map(|l| name_of(&l.list.album)).unwrap_or_default();
            return (Page::Notice(Notice::Unreadable { name, file: file.into() }), Some("Skip"), true);
        }
        if self.view == View::Player {
            if let Some(player) = self.player(now, volume) {
                let a = if self.playing() { "Pause" } else { "Play Track" };
                return (Page::Player(player), Some(a), true);
            }
        }
        let Some(album) = self.here() else {
            return match self.library.scanning() {
                Some((folder, found)) => {
                    let reels = Reels::at(now, None);
                    (Page::Notice(Notice::Reading { folder, found, reels }), None, false)
                }
                None => (Page::Notice(Notice::Empty), Some("Rescan"), false),
            };
        };
        let total = self.library.total(album);
        if self.view == View::Shelf {
            let known = total.map(|ms| format!(" · {}", length(Some(ms)))).unwrap_or_default();
            let tracks = format!("{}{known}", count(album.tracks.len()));
            let artist = Some(album.artist.clone()).filter(|a| !a.is_empty());
            let view = ShelfView {
                tapes: self.tapes(),
                name: name_of(album),
                lines: artist.into_iter().chain([tracks]).collect(),
            };
            return (Page::Shelf(view), Some("Open"), false);
        }
        let (n, loaded) = (album.tracks.len(), self.loaded_here());
        let top = self.row.saturating_sub(2).min(n.saturating_sub(ROWS));
        let rows = (top..n.min(top + ROWS)).map(|i| Row {
            number: i + 1,
            title: self.library.title(album, i),
            length: length(self.library.length(album, i).flatten()),
            bars: (loaded == Some(i)).then(|| self.bars()),
        });
        let view = ListView {
            name: name_of(album),
            reels: self.reels(album),
            artist: album.artist.clone(),
            lines: [Some(count(n)), total.map(|ms| length(Some(ms)))].into_iter().flatten().collect(),
            rows: rows.collect(),
            chosen: self.row - top,
            chosen_ms: now.saturating_sub(self.row_since),
            of: (self.row, n),
        };
        let pauses = loaded == Some(self.row) && self.playing();
        (Page::List(view), Some(if pauses { "Pause" } else { "Play Track" }), true)
    }

    fn player(&self, now: Millis, volume: u8) -> Option<PlayerView> {
        let loaded = self.loaded.as_ref()?;
        let (album, at) = (&loaded.list.album, loaded.list.at());
        let ms = self.track_length();
        let steps = u32::from(volume) * u32::from(VOLUMES);
        Some(PlayerView {
            of: (at + 1, album.tracks.len()),
            title: self.library.title(album, at),
            title_ms: now.saturating_sub(self.titled_at),
            artist: self.library.artist(album, at),
            name: name_of(album),
            reels: self.reels(album),
            playing: loaded.playing,
            levels: if loaded.playing { self.levels.to_vec() } else { Vec::new() },
            volume: steps.div_ceil(100) as u8,
            at: length(Some(loaded.ms)),
            length: length(ms),
            done: ms.filter(|ms| *ms > 0).map_or(0, |ms| (loaded.ms * 1000 / ms).min(1000) as u16),
            shuffle: self.shuffle,
            repeat: self.repeat,
            out: self.out.round() as i32,
        })
    }

    /// The ones the screen holds, the one in front last.
    fn tapes(&self) -> Vec<Tape> {
        let away = |i: usize| i as f32 - self.glide;
        let mut near: Vec<usize> =
            (0..self.albums().len()).filter(|i| away(*i).abs() <= BESIDE).collect();
        near.sort_by(|a, b| away(*b).abs().total_cmp(&away(*a).abs()));
        near.into_iter()
            .map(|i| {
                let album = &self.albums()[i];
                Tape::at(name_of(album), away(i), self.reels(album))
            })
            .collect()
    }

    /// Where the tape stands: turning when it is the one in the player.
    fn reels(&self, album: &slot_store::music::Album) -> Reels {
        match &self.loaded {
            Some(l) if l.list.album.dir == album.dir => {
                Reels::at(l.ms, self.library.length(album, l.list.at()).flatten())
            }
            _ => Reels::default(),
        }
    }

    /// The lows, the middle and the highs, never quite flat.
    fn bars(&self) -> [u8; 3] {
        let part = |i: usize| {
            let up = self.levels[i * BANDS / 3..(i + 1) * BANDS / 3].iter().max().copied();
            2 + up.unwrap_or(0) * (FULL - 2) / FULL
        };
        match self.playing() {
            true => std::array::from_fn(part),
            false => [2; 3],
        }
    }
}
