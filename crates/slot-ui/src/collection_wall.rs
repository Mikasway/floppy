//! The wall of collections: Favorites on a banner, then the player's collections three to a row,
//! each with its cover or its first games fanned out. It scrolls by whole rows. The frontend makes
//! two pictures for what is in sight: the ground, shared, and the front with the frame and the
//! words, between which the games are drawn.

use std::ops::Range;

use slot_store::Platform;

use crate::cart::cart_box;
use crate::draw::{Canvas, Draw, TexId};
use crate::icon::{heart_face, CHECK_INK, CHECK_SHADE};
use crate::lettering::{self, Size};
use crate::plate::UndoFace;
use crate::shelf::{turn_about, Shelf, HEART_INK};
use crate::shelf_header::cut_to;

pub const WALL_COLUMNS: usize = 3;
/// The games fanned out on the banner, and on a tile.
pub const BANNER_GAMES: usize = 5;
pub const TILE_GAMES: usize = 3;

const EDGE: f32 = 32.0;
const GAP: f32 = 16.0;
const TOP: f32 = 54.0;
const BANNER_H: f32 = 148.0;
const TILE_H: f32 = 184.0;
const PITCH: f32 = 190.0;
/// Under the banner, down to the first row.
const FIRST_ROW: f32 = 164.0;
/// A row scrolled to stands this much higher than the banner does.
const LIFT: f32 = 4.0;
/// What is left of a row above this is behind the header.
const HIDDEN: f32 = 46.0;
/// The picture of a tile, inside its frame, and how far down it goes.
const FRAME: i32 = 8;
const PICTURE_H: i32 = 104;
/// No game of a tile stands higher in it than this.
const GAMES_DOWN: f32 = 20.0;
const VEIL: f32 = 0.45;
const BAR_W: f32 = 4.0;

const RIM: [u8; 3] = [0x4d, 0x4d, 0x57];
const PLAQUE: [u8; 3] = [0x1a, 0x1a, 0x1d];
const DIM: [u8; 3] = [0xa8, 0xa8, 0xb0];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
const DASH: [u8; 3] = [0x96, 0xa0, 0xa4];
const FREE: [u8; 3] = [0x10, 0x1a, 0x1a];

/// The grounds: Favorites', those the collections take in turn, and the new one's.
const TINTS: [[u8; 3]; 6] = [[74, 22, 26], [26, 40, 70], [66, 50, 16], [44, 28, 70], [26, 58, 52], [34, 34, 40]];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WallKind {
    Favorites,
    Collection,
    /// The place that makes a collection.
    New,
}

/// Which ground a tile has, by its place among the collections.
pub fn wall_tint(kind: WallKind, place: usize) -> usize {
    match kind {
        WallKind::Favorites => 0,
        WallKind::Collection => 1 + place % 4,
        WallKind::New => 5,
    }
}

/// Where things are on the wall of a canvas. A line is the banner, or a row of tiles.
#[derive(Clone, Copy, Debug)]
pub struct WallPlan {
    canvas: Canvas,
    banner: bool,
    count: usize,
}

impl WallPlan {
    /// `count` tiles in all, the banner with them.
    pub fn new(canvas: Canvas, banner: bool, count: usize) -> WallPlan {
        WallPlan { canvas, banner, count }
    }

    fn bottom(&self) -> f32 {
        crate::slot_chrome::band_y(self.canvas)
    }

    pub fn line_of(&self, at: usize) -> usize {
        match (self.banner, at) {
            (true, 0) => 0,
            (true, at) => 1 + (at - 1) / WALL_COLUMNS,
            (false, at) => at / WALL_COLUMNS,
        }
    }

    pub fn column_of(&self, at: usize) -> usize {
        match self.banner {
            true => at.saturating_sub(1) % WALL_COLUMNS,
            false => at % WALL_COLUMNS,
        }
    }

    fn lines(&self) -> usize {
        self.count.checked_sub(1).map_or(0, |last| self.line_of(last) + 1)
    }

    /// The tile a line further down or up, round past the ends: in `column`, or the last one of
    /// a line that stops short of it.
    pub fn step_line(&self, at: usize, column: usize, down: bool) -> usize {
        let lines = self.lines().max(1);
        let line = (self.line_of(at) + if down { 1 } else { lines - 1 }) % lines;
        let last = self.count.saturating_sub(1);
        match (self.banner, line) {
            (true, 0) => 0,
            (true, line) => (1 + (line - 1) * WALL_COLUMNS + column).min(last),
            (false, line) => (line * WALL_COLUMNS + column).min(last),
        }
    }

    fn line_top(&self, line: usize) -> f32 {
        match (self.banner, line) {
            (_, 0) => 0.0,
            (true, line) => FIRST_ROW + PITCH * (line - 1) as f32,
            (false, line) => PITCH * line as f32,
        }
    }

    /// How far the wall is scrolled with `line` first.
    pub fn scroll_to(&self, line: usize) -> f32 {
        if line == 0 { 0.0 } else { self.line_top(line) + LIFT }
    }

    /// How many whole lines stand under the header.
    fn whole(&self) -> usize {
        let room = self.bottom() - (TOP - LIFT);
        (((room - TILE_H) / PITCH).floor() as usize + 1).max(1)
    }

    /// The first line, for the tile `at` to be whole on the screen: the wall moves only when it
    /// has to.
    pub fn first_line(&self, first: usize, at: usize) -> usize {
        let (line, whole) = (self.line_of(at), self.whole());
        first.min(line).max((line + 1).saturating_sub(whole)).min(self.lines().saturating_sub(whole))
    }

    /// The frame of a tile: [x, y, w, h].
    pub fn rect(&self, at: usize, scroll: f32) -> [f32; 4] {
        let w = self.tile_w() as f32;
        let whole = w * WALL_COLUMNS as f32 + GAP * (WALL_COLUMNS - 1) as f32;
        let left = self.canvas.centred(whole).round();
        let y = (TOP + self.line_top(self.line_of(at)) - scroll).round();
        match self.banner && at == 0 {
            true => [left, y, whole, BANNER_H],
            false => [left + self.column_of(at) as f32 * (w + GAP), y, w, TILE_H],
        }
    }

    /// Even: its pixels are of two.
    fn tile_w(&self) -> u32 {
        let room = self.canvas.w - 2.0 * EDGE - GAP * (WALL_COLUMNS - 1) as f32;
        (room / WALL_COLUMNS as f32) as u32 / 2 * 2
    }

    /// The tiles on the screen with the wall scrolled this far.
    pub fn in_sight(&self, scroll: f32) -> Range<usize> {
        let seen = |at: &usize| {
            let [_, y, _, h] = self.rect(*at, scroll);
            y < self.bottom() && y + h > HIDDEN
        };
        let first = (0..self.count).find(seen).unwrap_or(0);
        let last = (0..self.count).rev().find(seen).map_or(0, |at| at + 1);
        first..last
    }

    /// Whether the games of a tile show: not on a row the footer hides but for its top edge.
    pub fn games_in_sight(&self, at: usize, scroll: f32) -> bool {
        self.rect(at, scroll)[1] + GAMES_DOWN < self.bottom()
    }

    /// The picture inside a frame, where a cover goes.
    pub fn picture([x, y, w, _]: [f32; 4]) -> [f32; 4] {
        let edge = FRAME as f32;
        [x + edge, y + edge, w - 2.0 * edge, PICTURE_H as f32]
    }

    /// The bar that says where the wall is: its groove, then what shows of it.
    fn draw_bar(&self, scroll: f32, out: &mut Vec<Draw>) {
        let Some(last) = self.lines().checked_sub(1) else {
            return;
        };
        let most = self.scroll_to(self.lines().saturating_sub(self.whole()));
        if most <= 0.0 {
            return;
        }
        let (x, h) = (self.canvas.w - EDGE / 2.0, self.bottom() - TOP - 12.0);
        let all = self.line_top(last) + TILE_H;
        let long = (h * h / all).max(24.0).round();
        let y = (TOP + (h - long) * (scroll / most).clamp(0.0, 1.0)).round();
        let grey = |c: f32| [c, c, c, 1.0];
        out.push(Draw::Rect { x, y: TOP, w: BAR_W, h, colour: grey(0.2) });
        out.push(Draw::Rect { x, y, w: BAR_W, h: long, colour: grey(1.0) });
    }
}

struct Sheet {
    rgba: Vec<u8>,
    w: i32,
    h: i32,
}

impl Sheet {
    fn new(w: u32, h: u32) -> Sheet {
        Sheet { rgba: vec![0; (w * h * 4) as usize], w: w as i32, h: h as i32 }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, [r, g, b]: [u8; 3]) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                let i = ((yy * self.w + xx) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&[r, g, b, 0xff]);
            }
        }
    }

    /// A border two pixels thick, `d` inside the edge.
    fn ring(&mut self, d: i32, c: [u8; 3], foot: [u8; 3]) {
        let (w, h) = (self.w - 2 * d, self.h - 2 * d);
        self.rect(d, d, w, 2, c);
        self.rect(d, d, 2, h, c);
        self.rect(d + w - 2, d, 2, h, c);
        self.rect(d, d + h - 2, w, 2, foot);
    }

    fn cut_corners(&mut self) {
        for (x, y) in [(0, 0), (self.w - 2, 0), (0, self.h - 2), (self.w - 2, self.h - 2)] {
            for i in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(x, y)| ((y * self.w + x) * 4) as usize) {
                self.rgba[i..i + 4].fill(0);
            }
        }
    }

    /// `line` with its capitals' top at `y`: from `x`, or in the middle without one.
    fn line(&mut self, line: &str, size: Size, ink: [u8; 3], x: Option<i32>, y: i32) {
        let x = x.unwrap_or((self.w - lettering::advance_px(size, line) as i32) / 2);
        let whole = (self.w as u32, self.h as u32);
        lettering::draw_at(&mut self.rgba, whole, line, size, ink, (x, y), 0..self.w);
    }

    /// Room for a game: the outline of a cartridge in dashes, and a plus.
    fn free_place(&mut self, cx: i32, cy: i32) {
        let (w, h) = (92, 62);
        let (x, y) = (cx - w / 2, cy - h / 2);
        self.rect(x, y, w, h, FREE);
        for at in (0..w - 6).step_by(12) {
            let long = 8.min(w - at);
            self.rect(x + at, y, long, 2, DASH);
            self.rect(x + at, y + h - 2, long, 2, DASH);
        }
        for at in (0..h - 6).step_by(12) {
            let long = 8.min(h - at);
            self.rect(x, y + at, 2, long, DASH);
            self.rect(x + w - 2, y + at, 2, long, DASH);
        }
        self.rect(cx - 2, cy - 10, 4, 20, CHECK_INK);
        self.rect(cx - 10, cy - 2, 20, 4, CHECK_INK);
    }

    fn over(&mut self, face: &crate::CartFace, x: i32, y: i32) {
        for (i, px) in face.rgba.chunks_exact(4).enumerate() {
            let (px_x, px_y) = (x + (i as u32 % face.w) as i32, y + (i as u32 / face.w) as i32);
            // The heart's drop shadow is see-through: over the ground, it stays so.
            if px[3] > 0 && px_x < self.w && px_y < self.h {
                let at = ((px_y * self.w + px_x) * 4) as usize;
                self.rgba[at..at + 4].copy_from_slice(px);
            }
        }
    }

    fn done(self) -> UndoFace {
        UndoFace { w: self.w as u32, h: self.h as u32, rgba: self.rgba }
    }
}

/// How much of a tile the ground covers, from its top: the plaque is opaque.
fn ground_h(h: u32) -> u32 {
    if h == TILE_H as u32 { (FRAME + PICTURE_H) as u32 } else { h }
}

/// The ground of a tile, darker down and to the sides, in the pixel style's coarse steps. It stops
/// where the plaque starts.
pub fn wall_ground_face(tint: usize, w: u32, h: u32) -> UndoFace {
    const DITHER: [[f32; 4]; 4] =
        [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
    let mut s = Sheet::new(w, ground_h(h));
    let (cols, rows) = (w as usize / 2, h as usize / 2);
    for y in 0..s.h as usize / 2 {
        for x in 0..cols {
            let side = x as f32 / cols as f32 * 2.0 - 1.0;
            let light = 1.55 - 1.05 * y as f32 / rows as f32 - 0.34 * side * side;
            let step = ((light * 6.0 + DITHER[y % 4][x % 4] / 16.0 - 0.47).floor() / 6.0).clamp(0.3, 1.7);
            let c = TINTS[tint].map(|c| (f32::from(c) * step + 6.0).min(255.0) as u8);
            s.rect(2 * x as i32, 2 * y as i32, 2, 2, c);
        }
    }
    s.cut_corners();
    s.done()
}

/// What the front of a tile says.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WallFront {
    pub kind: WallKind,
    /// As it is shown: already in the player's language.
    pub name: String,
    /// How many games, in words. Empty on the place for a new one.
    pub games: String,
    /// A free place is drawn: no game nor cover to show.
    pub free: bool,
    pub picked: bool,
    pub w: u32,
    pub h: u32,
}

pub fn wall_front_face(f: &WallFront) -> UndoFace {
    let mut s = Sheet::new(f.w, f.h);
    let ink = if f.picked { CHECK_INK } else { WHITE };
    let size = (f.w as i32, f.h as i32);
    if f.kind == WallKind::Favorites {
        s.over(&heart_face(4, HEART_INK), 26, 26);
        let room = (f.w as f32 * 0.32) as i32;
        let name = f.name.to_uppercase();
        let face = [Size::T3X2, Size::T2X2, Size::S2X2]
            .into_iter()
            .find(|s| lettering::advance_px(*s, &name) as i32 <= room)
            .unwrap_or(Size::S2X2);
        s.line(&name, face, ink, Some(28), 90);
        s.line(&f.games.to_uppercase(), Size::S2X2, WHITE, Some(28), 120);
        if f.free {
            s.free_place(size.0 * 2 / 3, size.1 / 2);
        }
    } else {
        if f.free {
            s.free_place(size.0 / 2, FRAME + PICTURE_H / 2);
        }
        let top = FRAME + PICTURE_H;
        s.rect(FRAME, top, size.0 - 2 * FRAME, size.1 - top - FRAME, PLAQUE);
        s.rect(FRAME, top, size.0 - 2 * FRAME, 2, [0; 3]);
        let (face, lines) = wall_name(&f.name, (size.0 - 2 * FRAME - 12) as f32);
        // The name's rows then the count's, together in the middle of the plaque.
        let pitch = face.cap_px() as i32 + 6;
        let count = if f.games.is_empty() { -4 } else { 12 };
        let block = lines.len() as i32 * pitch + 4 + count;
        let mut y = top + 2 + (size.1 - FRAME - top - 2 - block) / 2;
        for line in &lines {
            s.line(line, face, ink, None, y);
            y += pitch;
        }
        s.line(&f.games.to_uppercase(), Size::S2X2, DIM, None, y + 4);
    }
    s.ring(0, [0; 3], [0; 3]);
    match f.picked {
        true => {
            s.ring(2, CHECK_INK, CHECK_SHADE);
            s.ring(4, CHECK_INK, CHECK_SHADE);
            s.ring(6, [0; 3], [0; 3]);
        }
        false => {
            s.ring(2, RIM, RIM);
            s.ring(4, [0; 3], [0; 3]);
        }
    }
    s.cut_corners();
    s.done()
}

/// The name on one line, else on two in small letters, the second cut with an ellipsis.
fn wall_name(name: &str, room: f32) -> (Size, Vec<String>) {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    let wide = |size: Size, line: &str| lettering::advance_px(size, line) as f32;
    if let Some(size) = [Size::T2X2, Size::S2X2].into_iter().find(|s| wide(*s, &name) <= room) {
        return (size, vec![name]);
    }
    let size = Size::S2X2;
    let ends = name.char_indices().map(|(i, _)| i).chain([name.len()]);
    let fits = ends.take_while(|end| wide(size, name[..*end].trim_end()) <= room).last().unwrap_or(0);
    // At a space, unless the first word alone is too long.
    let at = match name[fits..].starts_with(' ') {
        true => fits,
        false => name[..fits].rfind(' ').unwrap_or(fits),
    };
    let rest = cut_to(name[at..].trim_start(), room, |line| wide(size, line));
    (size, vec![name[..at].to_string(), rest])
}

/// A tile as it is drawn.
pub struct WallTile<'a> {
    pub rect: [f32; 4],
    pub banner: bool,
    /// The shelf its games are on, and which.
    pub games: Option<(&'a Shelf, &'a [usize])>,
    pub cover: Option<TexId>,
    pub ground: Option<TexId>,
    pub front: Option<TexId>,
}

/// Where the games of a fan stand: aside, down and turned.
const BANNER_FAN: [(f32, f32, f32); 5] =
    [(0.0, 2.0, 0.0), (-80.0, -6.0, -3.0), (74.0, -4.0, 4.0), (-162.0, 4.0, -6.0), (158.0, 4.0, 6.0)];
const TILE_FAN: [(f32, f32, f32); 3] = [(0.0, 0.0, 0.0), (-34.0, 4.0, -7.0), (34.0, 4.0, 7.0)];
const PAIR_FAN: [(f32, f32, f32); 2] = [(-24.0, 0.0, -4.0), (24.0, 2.0, 4.0)];

/// A game's picture in `most`, whole: its width, its height with the empty rows some moulds have
/// over them, and those rows' share.
fn fitted(platform: Platform, above: f32, most: (f32, f32)) -> (f32, f32) {
    let (w, h) = cart_box(platform);
    let (w, h) = (w as f32, h as f32);
    let scale = (most.0 / w).min(most.1 / (h * (1.0 - above)));
    (w * scale, h * scale)
}

fn draw_fan(tile: &WallTile, shelf: &Shelf, games: &[usize], out: &mut Vec<Draw>) {
    let [x, y, w, h] = tile.rect;
    let (fan, most, cx, k): (&[_], _, _, _) = match (tile.banner, games.len()) {
        (true, _) => (&BANNER_FAN, (122.0, 108.0), x + w * 0.645, w / 656.0),
        (false, 2) => (&PAIR_FAN, (111.0, 84.0), x + w / 2.0, w / 208.0),
        (false, _) => (&TILE_FAN, (111.0, 84.0), x + w / 2.0, w / 208.0),
    };
    // The first is in front: drawn last.
    for (&i, &(dx, dy, deg)) in games.iter().zip(fan).rev() {
        let Some(cart) = shelf.carts.get(i) else {
            continue;
        };
        let above = shelf.mould(i).map_or(0.0, |m| m.top_share());
        let (cw, ch) = fitted(cart.platform, above, (most.0 * k, most.1));
        let (cw, ch) = (cw.round(), ch.round());
        let left = (cx + dx * k - cw / 2.0).round();
        let top = match tile.banner {
            true => y + (h - ch * (1.0 + above)) / 2.0 + dy,
            // On one foot, a little under the plaque.
            false => y + 104.0 + dy - ch,
        };
        let from = out.len();
        shelf.draw_cart_at(i, [left, top.round(), cw, ch], out);
        turn_about(&mut out[from..], [left + cw / 2.0, top + ch / 2.0], deg);
    }
}

pub fn draw_wall(plan: &WallPlan, scroll: f32, tiles: &[WallTile], out: &mut Vec<Draw>) {
    let canvas = plan.canvas;
    out.push(Draw::Rect { x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: crate::tone::veil(VEIL) });
    for tile in tiles {
        let [x, y, w, h] = tile.rect;
        let ground_h = ground_h(h as u32) as f32;
        out.extend(tile.ground.map(|tex| Draw::Tex { x, y, w, h: ground_h, tex, alpha: 1.0 }));
        if let Some(tex) = tile.cover {
            let [x, y, w, h] = WallPlan::picture(tile.rect);
            out.push(Draw::Tex { x, y, w, h, tex, alpha: 1.0 });
        } else if let Some((shelf, games)) = tile.games {
            draw_fan(tile, shelf, games, out);
        }
        out.extend(tile.front.map(|tex| Draw::Tex { x, y, w, h, tex, alpha: 1.0 }));
    }
    plan.draw_bar(scroll, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANELS: [Canvas; 2] = [Canvas { w: 720.0, h: 480.0 }, Canvas { w: 640.0, h: 480.0 }];

    #[test]
    fn the_tile_picked_is_always_whole_on_the_screen() {
        for canvas in PANELS {
            for (banner, count) in [(true, 2), (true, 6), (true, 66), (false, 1), (false, 65)] {
                let plan = WallPlan::new(canvas, banner, count);
                let mut first = 0;
                for at in (0..count).chain((0..count).rev()) {
                    first = plan.first_line(first, at);
                    let scroll = plan.scroll_to(first);
                    let [x, y, w, h] = plan.rect(at, scroll);
                    assert!(y >= 40.0 && y + h <= plan.bottom(), "{at} of {count}: {y}");
                    assert!(x >= 0.0 && x + w <= canvas.w - EDGE / 2.0);
                    assert!(plan.in_sight(scroll).contains(&at));
                    assert!(plan.in_sight(scroll).len() <= 7, "{:?}", plan.in_sight(scroll));
                }
            }
        }
    }

    #[test]
    fn a_line_step_never_leaves_the_wall() {
        for (banner, count) in (1..30).flat_map(|n| [(true, n), (false, n)]) {
            let plan = WallPlan::new(PANELS[0], banner, count);
            for (at, column, down) in (0..count).flat_map(|at| (0..3).flat_map(move |c| [(at, c, true), (at, c, false)])) {
                assert!(plan.step_line(at, column, down) < count);
            }
        }
    }

    #[test]
    fn a_long_name_takes_two_lines_then_is_cut_and_never_overflows() {
        let wide = |size, line: &str| lettering::advance_px(size, line) as f32;
        for room in [180.0, 152.0] {
            let one = wall_name("Mix", room);
            assert_eq!((one.0, one.1.len()), (Size::T2X2, 1));
            for name in ["Les jeux de mon enfance à finir un jour", &"W".repeat(40), "Élan ÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉ"] {
                let (size, lines) = wall_name(name, room);
                assert_eq!(lines.len(), 2, "{lines:?}");
                assert!(lines[1].ends_with('…'), "{lines:?}");
                assert!(lines.iter().all(|l| !l.is_empty() && wide(size, l) <= room), "{lines:?}");
            }
        }
    }
}
