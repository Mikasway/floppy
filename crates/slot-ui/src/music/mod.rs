//! The music player's screens, in the pixel style whatever slot's: each is one picture of half
//! the canvas, drawn twice as large over the player's wallpaper. What it shows is all in
//! [`Scene`]: the same scene is the same picture.

mod cassette;
mod list_view;
mod notice;
mod player_view;
mod sheet;
mod shelf_view;

pub use cassette::Reels;
pub use list_view::{ListView, Row};
pub use notice::Notice;
pub use player_view::{PlayerView, Repeat, VOLUMES};
pub use shelf_view::{ShelfView, Tape};

use crate::bitmaps::{self, ButtonLegend, SLOT_H, SLOT_W};
use crate::console_slot::ConsoleSlot;
use crate::hud::footer_ink;
use crate::i18n::{lang, tr, Lang};
use crate::plate::UndoFace;
use sheet::{best, cut, width, Sheet, At, BLACK, DIM, GOLD, GOLD_SHADE, INK, RECESS, SMALL, TALL, TITLE, WHITE};

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Shelf(ShelfView),
    List(ListView),
    Player(PlayerView),
    Notice(Notice),
}

/// The track in the player, on the strip over the slot bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub title: String,
    pub playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// The canvas, in its own pixels.
    pub canvas: (u32, u32),
    pub light: bool,
    /// The slot on the bar: the last game's, there is no cart here.
    pub slot: ConsoleSlot,
    pub clock: String,
    pub page: Page,
    pub strip: Option<Strip>,
    /// What A does here, in English, if anything; and whether B goes back.
    pub ok: Option<&'static str>,
    pub back: bool,
    /// Whether MENU opens the menu, on the player's bar.
    pub menu: bool,
}

/// Where things stand on this screen.
pub(crate) struct Room {
    /// The slot bar's top.
    floor: i32,
    /// How far down from its place on the smallest screen.
    inset: i32,
}

/// The slot bar's height.
pub const BAR: i32 = SLOT_H as i32 / 2;

impl Scene {
    /// The scene as it is drawn: two that look the same are the same.
    pub fn settled(mut self) -> Scene {
        // Each step of a title that goes by, not each millisecond.
        let w = self.canvas.0 as i32 / 2;
        let step = |gone: i32| if gone == 0 { 0 } else { 850 + gone as u64 * 50 };
        match &mut self.page {
            Page::List(list) => list.chosen_ms = step(list.scrolled(w)),
            Page::Player(player) => player.title_ms = step(player.scrolled(w)),
            Page::Shelf(_) | Page::Notice(_) => {}
        }
        self
    }

    /// The shelf of the tapes has the bar of the other shelves under it, with the time: neither is
    /// in this picture.
    pub fn on_the_shelves_bar(&self) -> bool {
        matches!(self.page, Page::Shelf(_) | Page::Notice(Notice::Empty | Notice::Reading { .. }))
    }

    /// Half the canvas each way: to draw without smoothing, twice as large.
    pub fn picture(&self) -> UndoFace {
        let (w, h) = (self.canvas.0 as i32 / 2, self.canvas.1 as i32 / 2);
        let mut sheet = Sheet::new(w, h);
        let room = Room { floor: h - BAR, inset: (h - 240) / 2 };
        let title = match &self.page {
            Page::Shelf(view) => {
                shelf_view::draw(&mut sheet, &room, view);
                tr("Music").into_owned()
            }
            Page::List(view) => {
                sheet.veil(0, 0, w, room.floor, [0, 0, 0, 140]);
                list_view::draw(&mut sheet, &room, view);
                view.name.clone()
            }
            Page::Player(view) => {
                sheet.veil(0, 0, w, h, [0, 0, 0, 89]);
                player_view::draw(&mut sheet, &room, view);
                let (at, n) = view.of;
                tr(&format!("Track {at}/{n}")).into_owned()
            }
            Page::Notice(notice) => {
                notice::draw(&mut sheet, &room, notice);
                let player = matches!(notice, Notice::Unreadable { .. });
                tr(if player { "Player" } else { "Music" }).into_owned()
            }
        };
        let clock = width(TALL, &self.clock);
        if !self.on_the_shelves_bar() {
            sheet.text(TALL, &self.clock, w - 10, 5, INK, At::Right);
        }
        header(&mut sheet, &title, clock + 14);
        if let Some(strip) = &self.strip {
            draw_strip(&mut sheet, room.floor - 27, strip);
        }
        if self.on_the_shelves_bar() {
            return UndoFace { rgba: sheet.rgba, w: w as u32, h: h as u32 };
        }
        let floor = match &self.page {
            Page::Player(view) => room.floor + view.out,
            _ => room.floor,
        };
        slot_bar(&mut sheet, floor, self.slot, self.light);
        let ink = footer_ink(self.light);
        if self.back {
            let end = button(&mut sheet, ButtonLegend::B, 7, floor);
            sheet.text(SMALL, &tr("Back"), end + 3, floor + 12, ink, At::Left);
        }
        if let Some(word) = self.ok {
            let (x, word) = (w - 7 - 13, on_a(word));
            button(&mut sheet, ButtonLegend::A, x, floor);
            sheet.text(SMALL, &word, x - 4, floor + 12, ink, At::Right);
            if self.menu {
                let x = x - 4 - width(SMALL, &word) - 8 - 13;
                button(&mut sheet, ButtonLegend::Menu, x, floor);
                sheet.text(SMALL, &tr("Menu"), x - 4, floor + 12, ink, At::Right);
            }
        }
        UndoFace { rgba: sheet.rgba, w: w as u32, h: h as u32 }
    }
}

/// A game's "Play" is another word in some languages: ours has a name of its own there.
fn on_a(word: &str) -> String {
    match (word, lang()) {
        ("Play Track", Lang::En) => "Play".into(),
        _ => tr(word).into_owned(),
    }
}

/// The frame hung from the top edge, as the shelf header does. `taken`: what the clock takes of the
/// right side, and the frame leaves on the left too.
fn header(sheet: &mut Sheet, name: &str, taken: i32) {
    const PAD: i32 = 33;
    let room = (sheet.w - 120).min(sheet.w - 2 * taken - PAD);
    let face = best(name, room);
    let name = cut(face, name, room);
    let w = (width(face, &name) + PAD) & !1;
    let x = (sheet.w - w) / 2;
    for (c, foot, d, h) in [(BLACK, BLACK, 0, 20), (GOLD, GOLD_SHADE, 1, 19), (BLACK, BLACK, 2, 18), (RECESS, RECESS, 3, 17)] {
        sheet.rect(x + d, 0, w - 2 * d, h - 1, c);
        sheet.rect(x + d + 1, h - 1, w - 2 * d - 2, 1, foot);
    }
    let y = match face {
        TALL => 5,
        TITLE => 6,
        _ => 7,
    };
    sheet.text(face, &name, sheet.w / 2, y, INK, At::Centre);
}

fn draw_strip(sheet: &mut Sheet, y: i32, strip: &Strip) {
    let (x, w) = (10, sheet.w - 20);
    sheet.frame(x, y, w, 21);
    if strip.playing {
        for i in 0..4 {
            sheet.rect(x + 8 + i, y + 7 + i, 1, 7 - 2 * i, GOLD);
        }
    } else {
        sheet.rect(x + 7, y + 7, 2, 7, DIM);
        sheet.rect(x + 11, y + 7, 2, 7, DIM);
    }
    let word = tr("Player");
    let end = x + w - 52 - width(SMALL, &word);
    button(sheet, ButtonLegend::Start, x + w - 48, y + 4 - 8);
    sheet.text(SMALL, &word, end, y + 8, WHITE, At::Left);
    sheet.text(TITLE, &cut(TITLE, &strip.title, end - 10 - (x + 20)), x + 20, y + 7, INK, At::Left);
}

/// The pixel slot, taken from the bar every other shelf has: one square in four of its pixels.
fn slot_bar(sheet: &mut Sheet, y: i32, slot: ConsoleSlot, light: bool) {
    let side = (SLOT_W as i32 / 2 - sheet.w) / 2;
    for layer in &slot.faces(light) {
        for (x, j) in (0..sheet.w).flat_map(|x| (0..BAR).map(move |j| (x, j))) {
            // A wider screen goes on with the bar's own ends.
            let from = (x + side).clamp(0, SLOT_W as i32 / 2 - 1);
            stamp(sheet, layer, SLOT_W, (from, j), (x, y + j));
        }
    }
}

fn stamp(sheet: &mut Sheet, from: &[u8], stride: u32, (sx, sy): (i32, i32), (x, y): (i32, i32)) {
    let i = ((sy as u32 * 2 * stride + sx as u32 * 2) * 4) as usize;
    if from[i + 3] == 255 {
        sheet.rect(x, y, 1, 1, [from[i], from[i + 1], from[i + 2]]);
    }
}

/// The button's own columns, from `x`; its end comes back.
fn button(sheet: &mut Sheet, which: ButtonLegend, x: i32, y: i32) -> i32 {
    let (rgba, stride, _) = bitmaps::button_legend(which);
    // One clear column on each side, but for the shoulders.
    let clear = i32::from(!matches!(which, ButtonLegend::L1 | ButtonLegend::R1));
    let wide = stride as i32 / 2 - 2 * clear;
    for (i, j) in (0..wide).flat_map(|i| (0..BAR).map(move |j| (i, j))) {
        stamp(sheet, rgba, stride, (i + clear, j), (x + i, y + j));
    }
    x + wide
}
