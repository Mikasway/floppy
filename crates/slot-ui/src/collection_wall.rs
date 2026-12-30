//! The wall of collections: a wooden crate for Favorites and for each collection, three to a row, on
//! a floor of planks. It scrolls by whole rows. Between the back of a crate and its front are its
//! first games, or the poster of its cover.

use std::ops::Range;

use crate::collection_crate::{BACK_UP, FRONT_H, HALO_OUT, HALO_UP};
use crate::crate_floor::FLOOR_Y;
use crate::crate_games::CrateGame;
use crate::crate_poster::FOOT;
use crate::draw::{Canvas, Draw, TexId};
use crate::icon::CHECK_INK;
use crate::pixel_sheet::PX;
use crate::shelf::Shelf;

pub const WALL_COLUMNS: usize = 3;
/// The games that stand in a crate.
pub const CRATE_GAMES: usize = 3;

const EDGE: f32 = 28.0;
const CRATE_W: f32 = 208.0;
/// Between two crates, and on a narrow screen.
const GAP: f32 = 20.0;
const NARROW_GAP: f32 = 16.0;
/// What stands out of a crate goes no higher over its front than this.
const OVER: f32 = 80.0;
const TOP: f32 = 70.0;
const TILE_H: f32 = OVER + (FRONT_H * PX + PX) as f32;
const PITCH: f32 = 188.0;
/// How far the crate picked is off the floor, and the shadow under the front of every one.
const LIFT: f32 = 10.0;
const SHADOW_H: f32 = 6.0;
const VEIL: f32 = 0.2;
const DOT: [u8; 3] = [0x6a, 0x64, 0x78];

/// Where things are on the wall of a canvas.
#[derive(Clone, Copy, Debug)]
pub struct WallPlan {
    canvas: Canvas,
    count: usize,
}

impl WallPlan {
    /// `count` crates in all, the new one with them.
    pub fn new(canvas: Canvas, count: usize) -> WallPlan {
        WallPlan { canvas, count }
    }

    fn bottom(&self) -> f32 {
        crate::slot_chrome::band_y(self.canvas)
    }

    pub fn line_of(&self, at: usize) -> usize {
        at / WALL_COLUMNS
    }

    pub fn column_of(&self, at: usize) -> usize {
        at % WALL_COLUMNS
    }

    fn lines(&self) -> usize {
        self.count.div_ceil(WALL_COLUMNS)
    }

    /// The crate a line further down or up, round past the ends: in `column`, or the last one of
    /// a line that stops short of it.
    pub fn step_line(&self, at: usize, column: usize, down: bool) -> usize {
        let lines = self.lines().max(1);
        let line = (self.line_of(at) + if down { 1 } else { lines - 1 }) % lines;
        (line * WALL_COLUMNS + column).min(self.count.saturating_sub(1))
    }

    /// How far the wall is scrolled with `line` first.
    pub fn scroll_to(&self, line: usize) -> f32 {
        PITCH * line as f32
    }

    /// How many whole lines stand under the header.
    fn whole(&self) -> usize {
        let room = self.bottom() - TOP - TILE_H - SHADOW_H;
        (room / PITCH).floor().max(0.0) as usize + 1
    }

    /// The first line, for the crate `at` to be whole on the screen: the wall moves only when it
    /// has to.
    pub fn first_line(&self, first: usize, at: usize) -> usize {
        let (line, whole) = (self.line_of(at), self.whole());
        first.min(line).max((line + 1).saturating_sub(whole)).min(self.lines().saturating_sub(whole))
    }

    /// A crate and the room of what stands in it: [x, y, w, h].
    pub fn rect(&self, at: usize, scroll: f32) -> [f32; 4] {
        let (w, gap) = (self.crate_w() as f32, self.gap());
        let whole = w * WALL_COLUMNS as f32 + gap * (WALL_COLUMNS - 1) as f32;
        let left = (self.canvas.centred(whole) / 2.0).round() * 2.0;
        let y = (TOP + self.scroll_to(self.line_of(at)) - scroll).round();
        [left + self.column_of(at) as f32 * (w + gap), y, w, TILE_H]
    }

    fn gap(&self) -> f32 {
        let all = 2.0 * EDGE + CRATE_W * WALL_COLUMNS as f32 + GAP * (WALL_COLUMNS - 1) as f32;
        if self.canvas.w < all { NARROW_GAP } else { GAP }
    }

    /// Even: its pixels are of two.
    pub fn crate_w(&self) -> u32 {
        let room = self.canvas.w - 2.0 * EDGE - self.gap() * (WALL_COLUMNS - 1) as f32;
        (room / WALL_COLUMNS as f32).min(CRATE_W) as u32 / 2 * 2
    }

    /// How much of a crate shows with the wall scrolled this far: one that goes off by the top is
    /// gone when the next row is in its place, not left in pieces beside the header, and so is one
    /// that comes by the foot until it is whole.
    fn shows(&self, at: usize, scroll: f32) -> f32 {
        let down = (self.scroll_to(self.line_of(at)) - scroll) / PITCH;
        (1.0 + down).min(self.whole() as f32 - down).clamp(0.0, 1.0)
    }

    /// The crates on the screen with the wall scrolled this far.
    pub fn in_sight(&self, scroll: f32) -> Range<usize> {
        let seen = |at: &usize| self.shows(*at, scroll) > 0.0 && self.rect(*at, scroll)[1] < self.bottom();
        let first = (0..self.count).find(seen).unwrap_or(0);
        let last = (0..self.count).rev().find(seen).map_or(0, |at| at + 1);
        first..last
    }

    /// Where the wall is: a dot for each line it can start on.
    fn draw_dots(&self, scroll: f32, out: &mut Vec<Draw>) {
        let stops = self.lines().saturating_sub(self.whole()) + 1;
        if stops < 2 {
            return;
        }
        let here = (scroll / PITCH).round() as usize;
        let left = self.canvas.w / 2.0 - 8.0 * stops as f32;
        for at in 0..stops {
            let [r, g, b] = if at == here { CHECK_INK } else { DOT }.map(|c| f32::from(c) / 255.0);
            let x = left + 16.0 * at as f32;
            out.push(Draw::Rect { x, y: self.bottom() - 8.0, w: 10.0, h: 6.0, colour: [r, g, b, 1.0] });
        }
    }
}

/// A crate as it is drawn.
pub struct WallTile<'a> {
    pub at: usize,
    pub picked: bool,
    /// The shelf its games are on, and where they stand.
    pub games: Option<(&'a Shelf, Vec<CrateGame>)>,
    /// The poster and its rect, from the corner of the crate's front.
    pub cover: Option<(TexId, [i32; 4])>,
    pub back: Option<TexId>,
    pub front: Option<TexId>,
    pub halo: Option<TexId>,
}

/// The rect of a poster this big in a crate `crate_w` wide, half as far up as games `rise` up.
pub fn poster_rect((w, h): (u32, u32), crate_w: u32, rise: i32) -> [i32; 4] {
    let (w, h) = (w as i32, h as i32);
    [(crate_w as i32 - w) / 4 * 2, FOOT as i32 - h - rise / 2, w, h]
}

/// The shadow of a crate on the floor, shorter under the one picked.
fn draw_shadow([x, y, w]: [f32; 3], picked: bool, alpha: f32, out: &mut Vec<Draw>) {
    for row in 0..5 {
        let aside = (row * if picked { 4 } else { 2 }) as f32 - 4.0;
        let dark = if row < 3 { 190.0 } else { 120.0 } / 255.0;
        out.push(Draw::Rect {
            x: x + aside,
            y: y + ((FRONT_H - 1 + row) * PX) as f32,
            w: w - 2.0 * aside,
            h: PX as f32,
            colour: [8.0 / 255.0, 4.0 / 255.0, 14.0 / 255.0, dark * alpha],
        });
    }
}

/// `shake` is how far aside the crates are.
pub fn draw_wall(plan: &WallPlan, scroll: f32, shake: f32, floor: Option<TexId>, tiles: &[WallTile], out: &mut Vec<Draw>) {
    let canvas = plan.canvas;
    out.push(Draw::Rect { x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: crate::tone::veil(VEIL) });
    let floor_y = FLOOR_Y as f32;
    out.extend(floor.map(|tex| Draw::Tex { x: 0.0, y: floor_y, w: canvas.w, h: canvas.h - floor_y, tex, alpha: 1.0 }));
    for tile in tiles {
        let [x, y, w, _] = plan.rect(tile.at, scroll);
        let alpha = plan.shows(tile.at, scroll);
        let (x, on_floor) = (x + shake, y + OVER);
        draw_shadow([x, on_floor, w], tile.picked, alpha, out);
        // The corner of the front.
        let y = if tile.picked { on_floor - LIFT } else { on_floor };
        let sheet = |tex: TexId, aside: i32, up: i32, rows: i32| Draw::Tex {
            x: x - (aside * PX) as f32,
            y: y - (up * PX) as f32,
            w: w + (2 * aside * PX) as f32,
            h: (rows * PX) as f32,
            tex,
            alpha,
        };
        out.extend(tile.back.map(|tex| sheet(tex, 1, BACK_UP, BACK_UP + 1)));
        if let Some((tex, [cx, cy, cw, ch])) = tile.cover {
            let [cx, cy, cw, ch] = [cx, cy, cw, ch].map(|v| v as f32);
            out.push(Draw::Tex { x: x + cx, y: y + cy, w: cw, h: ch, tex, alpha });
        }
        for (shelf, game) in tile.games.iter().flat_map(|(shelf, games)| games.iter().map(move |g| (shelf, g))) {
            let [gx, gy, gw, gh] = game.rect.map(|v| v as f32);
            shelf.draw_cart_faded(game.index, [x + gx, y + gy, gw, gh], alpha, out);
        }
        out.extend(tile.halo.map(|tex| sheet(tex, HALO_OUT, HALO_UP, HALO_UP + FRONT_H + HALO_OUT)));
        out.extend(tile.front.map(|tex| sheet(tex, 1, 1, FRONT_H + 2)));
    }
    plan.draw_dots(scroll, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANELS: [Canvas; 4] = [
        Canvas { w: 720.0, h: 480.0 },
        Canvas { w: 640.0, h: 480.0 },
        Canvas { w: 720.0, h: 720.0 },
        Canvas { w: 1024.0, h: 768.0 },
    ];

    #[test]
    fn the_crate_picked_is_always_whole_on_the_screen() {
        for canvas in PANELS {
            for count in [1, 2, 6, 7, 65, 66] {
                let plan = WallPlan::new(canvas, count);
                assert_eq!(plan.whole(), if canvas.h > 480.0 { 3 } else { 2 });
                let mut first = 0;
                for at in (0..count).chain((0..count).rev()) {
                    first = plan.first_line(first, at);
                    let scroll = plan.scroll_to(first);
                    let [x, y, w, h] = plan.rect(at, scroll);
                    assert!(y - LIFT >= 40.0 && y + h + SHADOW_H <= plan.bottom(), "{at} of {count}: {y}");
                    assert!(x - 6.0 >= 0.0 && x + w + 6.0 <= canvas.w);
                    assert!(plan.in_sight(scroll).contains(&at));
                    assert!(plan.in_sight(scroll).len() <= plan.whole() * WALL_COLUMNS, "{:?}", plan.in_sight(scroll));
                }
            }
        }
    }

    #[test]
    fn a_line_step_never_leaves_the_wall() {
        for count in 1..30 {
            let plan = WallPlan::new(PANELS[0], count);
            for (at, column, down) in (0..count).flat_map(|at| (0..3).flat_map(move |c| [(at, c, true), (at, c, false)])) {
                assert!(plan.step_line(at, column, down) < count);
            }
        }
    }
}
