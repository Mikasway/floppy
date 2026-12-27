//! What the player's screens show now, from the app: the picture is made from this alone.

use slot_input::Millis;
use slot_ui::i18n::tr;
use slot_ui::music::{ListView, Notice, Page, Reels, Row, Scene, ShelfView, Strip, Tape};

use super::screen::ROWS;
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
    let (page, ok, back) = music.page(app.now());
    let shelf = matches!(page, Page::Shelf(_));
    let strip = music.track().filter(|_| shelf).map(|(track, _)| Strip {
        title: track.title.clone(),
        playing: music.playing(),
    });
    let scene = Scene {
        canvas: (canvas.w as u32, canvas.h as u32),
        light: app.light(),
        clock: slot_ui::time_text(app.wall_secs(), app.clock_24h()),
        page,
        strip,
        ok,
        back,
    };
    Some(scene.settled())
}

impl Music {
    /// The page, what A does on it, and whether B goes back.
    fn page(&self, now: Millis) -> (Page, Option<&'static str>, bool) {
        if let Some(file) = self.bad() {
            let name = self.loaded.as_ref().map(|l| name_of(&l.list.album)).unwrap_or_default();
            return (Page::Notice(Notice::Unreadable { name, file: file.into() }), Some("Skip"), true);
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
            title: album.tracks[i].title.clone(),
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
                Reels::at(l.ms, self.library.length(album, l.list.at).flatten())
            }
            _ => Reels::default(),
        }
    }

    /// ponytail: a fixed dance, not the sound's own levels; those come with the player's screen.
    fn bars(&self) -> [u8; 3] {
        const DANCE: [[u8; 3]; 6] = [[3, 7, 5], [6, 4, 8], [8, 6, 3], [5, 8, 6], [3, 5, 8], [7, 3, 4]];
        match &self.loaded {
            Some(l) if l.playing => DANCE[(l.ms / 120) as usize % DANCE.len()],
            _ => [2; 3],
        }
    }
}
