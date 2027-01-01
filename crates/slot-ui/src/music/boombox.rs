//! The red boombox the player is: its tape behind the glass, the two loudspeakers, the bars, the
//! green screen, the knobs and the keys, all of them saying what is heard.

use super::cassette;
use super::lcd::{self, LIT, UNLIT};
use super::player_view::{PlayerView, VOLUMES};
use super::sheet::{ink, mix, Ink, Sheet, At, GOLD, OUTLINE, SHADOW, SMALL, TITLE, WHITE};
use crate::i18n::tr;
use crate::shelf::HEART_INK;

pub const RED: Ink = ink(0xb2363c);
const STEEL: Ink = ink(0xb9b6c4);
const SHINE: Ink = ink(0xe8e5ef);
const IRON: Ink = ink(0x6a6778);
const HOLLOW: Ink = ink(0x25222e);

/// Its place on the screen, and what a narrow one takes off it.
struct Body {
    x: i32,
    y: i32,
    w: i32,
    /// The loudspeakers: their size, and their middle from its sides.
    cone: i32,
    side: i32,
    /// What its handle and its screen lose.
    less: i32,
}

const TALL: i32 = 142;
/// Its door.
const DOOR: (i32, i32) = (122, 78);

impl Body {
    fn on(w: i32, inset: i32) -> Body {
        let y = inset + 52;
        match w < 360 {
            true => Body { x: (w - 296) / 2, y, w: 296, cone: 37, side: 43, less: 20 },
            false => Body { x: (w - 316) / 2, y, w: 316, cone: 42, side: 48, less: 0 },
        }
    }

    fn door(&self) -> (i32, i32) {
        (self.x + (self.w - DOOR.0) / 2, self.y + 39)
    }
}

/// The room of the title on its screen.
pub fn title_room(w: i32) -> i32 {
    124 - Body::on(w, 0).less
}

pub fn draw(sheet: &mut Sheet, inset: i32, view: &PlayerView) {
    let body = Body::on(sheet.w, inset);
    let (x, y, w) = (body.x, body.y, body.w);
    for j in 0..7 {
        sheet.rect(x - 4 + j * 2, y + TALL + j, w + 8 - 4 * j, 1, SHADOW);
    }
    top(sheet, &body);
    shell(sheet, &body);
    // The cones go out with the lows.
    let push = view.levels.iter().take(4).max().map_or(0, |low| i32::from(*low) / 3);
    for cx in [x + body.side, x + w - body.side] {
        speaker(sheet, (cx, y + 88), body.cone, push);
    }
    bars(sheet, x + 14, y + 7, &view.levels);
    let turned = -225.0 + 270.0 * f32::from(view.volume.min(VOLUMES)) / f32::from(VOLUMES);
    for (from_right, r, angle) in [(68, 10, turned), (41, 10, -130.0), (19, 7, -100.0)] {
        knob(sheet, (x + w - from_right, y + 19), r, angle);
    }
    screen(sheet, x + 91, y + 7, 134 - body.less, view);
    door(sheet, body.door(), view);
    keys(sheet, body.door().0 - 1, y + TALL - 19, view);
}

/// The aerial and the handle.
fn top(sheet: &mut Sheet, body: &Body) {
    let (x, y) = (body.x, body.y);
    let foot = x + body.w - 36;
    sheet.line((foot, y), (foot + 24, y - 20), OUTLINE, 4);
    sheet.line((foot + 1, y), (foot + 24, y - 19), STEEL, 2);
    sheet.line((foot + 1, y), (foot + 24, y - 20), SHINE, 1);
    sheet.disc(foot + 25, y - 20, 3, OUTLINE);
    sheet.disc(foot + 25, y - 20, 2, SHINE);

    let (left, wide) = (x + 62, 192 - body.less);
    for (d, c) in [(0, OUTLINE), (1, IRON), (2, STEEL)] {
        let t = 9 - 2 * d;
        sheet.rect(left + d, y - 21 + d, wide - 2 * d, t, c);
        sheet.rect(left - 4 + d, y - 18 + d, t, 18, c);
        sheet.rect(left + wide + 4 - d - t, y - 18 + d, t, 18, c);
    }
    sheet.rect(left + 2, y - 19, wide - 4, 1, SHINE);
    let (grip, long) = (left + 36, wide - 72);
    sheet.rect(grip, y - 21, long, 9, OUTLINE);
    sheet.rect(grip + 1, y - 20, long - 2, 7, ink(0x3a3644));
    sheet.rect(grip + 1, y - 20, long - 2, 1, ink(0x6a6680));
    for i in (grip + 4..grip + long - 2).step_by(4) {
        sheet.rect(i, y - 18, 2, 4, ink(0x23202b));
    }
}

fn shell(sheet: &mut Sheet, body: &Body) {
    let (x, y, w, h) = (body.x, body.y, body.w, TALL);
    let (light, bright) = (mix(RED, [255, 220, 190], 0.35), mix(RED, [255, 240, 220], 0.65));
    let (shade, dark) = (mix(RED, [20, 0, 30], 0.35), mix(RED, [12, 0, 24], 0.62));
    sheet.round2(x - 2, y - 2, w + 4, h + 4, OUTLINE);
    sheet.round2(x - 1, y - 1, w + 2, h + 2, dark);
    sheet.round2(x, y, w, h, RED);
    sheet.rect(x + 2, y, w - 4, 2, bright);
    sheet.rect(x, y + 2, 2, h - 6, light);
    sheet.rect(x + 2, y + h - 3, w - 4, 3, shade);
    sheet.rect(x + w - 2, y + 2, 2, h - 4, shade);
    sheet.dither(x + 3, y + h - 9, w - 6, 6, shade, 2);
    sheet.dither(x + 3, y + h - 14, w - 6, 4, shade, 4);
    sheet.rect(x + 2, y + 34, w - 4, 1, dark);
    sheet.rect(x + 2, y + 35, w - 4, 1, light);
    for (x, y) in [(x + 4, y + 4), (x + w - 9, y + 4), (x + 4, y + h - 11), (x + w - 9, y + h - 11)] {
        sheet.round(x, y, 5, 5, dark);
        sheet.rect(x + 1, y + 1, 3, 3, STEEL);
        for i in 1..4 {
            sheet.rect(x + i, y + 4 - i, 1, 1, dark);
        }
    }
}

fn speaker(sheet: &mut Sheet, (cx, cy): (i32, i32), r: i32, push: i32) {
    for (d, radius, c) in [
        (0, r + 3, OUTLINE),
        (0, r + 2, STEEL),
        (1, r + 1, IRON),
        (0, r, ink(0x15131b)),
        (0, r - 3, ink(0x2a2733)),
        (0, r - 6 + push, ink(0x3d394a)),
        (1, r - 8 + push, HOLLOW),
        (0, r - 17 + push, ink(0x4e495e)),
        (1, r - 19 + push, ink(0x37333f)),
    ] {
        sheet.disc(cx + d, cy + d, radius, c);
    }
    let around = |degrees: i32, far: i32| {
        let (sin, cos) = (degrees as f32).to_radians().sin_cos();
        let at = |part: f32| (far as f32 * part).round_ties_even() as i32;
        (cx + at(cos), cy + at(sin))
    };
    for (a, far) in (200..250).flat_map(|a| [(a, r - 9 + push), (a, r - 10 + push)]) {
        let (x, y) = around(a, far);
        sheet.rect(x, y, 1, 1, ink(0x6b667e));
    }
    sheet.disc(cx, cy, 8 + push, ink(0x6d6880));
    sheet.disc(cx + 1, cy + 1, 7 + push, ink(0x4a4558));
    sheet.rect(cx - 4, cy - 5, 3, 2, ink(0xb9b4c9));
    // The cloth over it, but for the dome.
    for (j, y) in (-r..=r).step_by(3).enumerate() {
        for x in (-r..=r).step_by(3) {
            let far = x * x + y * y;
            if far <= (r - 1) * (r - 1) && far > (9 + push) * (9 + push) {
                sheet.rect(cx + x + j as i32 % 2, cy + y, 1, 1, ink(0x0b0a10));
            }
        }
    }
    for a in [45, 135, 225, 315] {
        let (x, y) = around(a, r + 1);
        sheet.rect(x - 1, y - 1, 3, 3, OUTLINE);
        sheet.rect(x, y, 1, 1, SHINE);
    }
}

/// Ten bars of six, from the lows to the highs; `levels` is out of eight, empty in silence.
fn bars(sheet: &mut Sheet, x: i32, y: i32, levels: &[u8]) {
    const BARS: usize = 10;
    sheet.round(x, y, 68, 24, mix(RED, [12, 0, 24], 0.62));
    sheet.round(x + 1, y + 1, 66, 22, ink(0x26222e));
    for i in 0..BARS {
        let (from, to) = (i * levels.len() / BARS, (i + 1) * levels.len() / BARS);
        let up = levels[from..to].iter().max().map_or(0, |up| (i32::from(*up) * 6 + 7) / 8);
        for row in 0..6 {
            let c = match row {
                row if row >= up => ink(0x38323f),
                0..=2 => ink(0x3fae6a),
                3 | 4 => GOLD,
                _ => HEART_INK,
            };
            sheet.rect(x + 4 + i as i32 * 6, y + 19 - row * 3, 5, 2, c);
        }
    }
}

fn knob(sheet: &mut Sheet, (cx, cy): (i32, i32), r: i32, degrees: f32) {
    sheet.disc(cx, cy, r + 1, OUTLINE);
    sheet.disc(cx, cy, r, IRON);
    sheet.disc(cx, cy, r - 1, STEEL);
    sheet.disc(cx + 1, cy + 1, r - 3, ink(0x8b8898));
    let (sin, cos) = degrees.to_radians().sin_cos();
    let at = |far: i32| {
        let on = |c: i32, part: f32| (c as f32 + far as f32 * part).round_ties_even() as i32;
        (on(cx, cos), on(cy, sin))
    };
    sheet.line(at(3), at(r - 2), OUTLINE, 1);
    sheet.rect(cx - r / 2, cy - r + 2, 3, 1, SHINE);
}

fn screen(sheet: &mut Sheet, x: i32, y: i32, w: i32, view: &PlayerView) {
    lcd::draw(sheet, x, y, w, 24);
    let clip = x + 4..x + w - 4;
    sheet.text_in(TITLE, &view.title, x + 5 - view.scrolled(sheet.w), y + 4, LIT, clip);
    if view.open.is_some() {
        return sheet.text(SMALL, &tr("Cassette..."), x + 5, y + 15, LIT, At::Left);
    }
    let paused = tr("Pause");
    sheet.text(SMALL, if view.playing { &view.at } else { &paused }, x + 5, y + 15, LIT, At::Left);
    sheet.text(SMALL, &view.length, x + w - 5, y + 15, LIT, At::Right);
    let all = w - 70;
    sheet.rect(x + 37, y + 16, all, 4, UNLIT);
    sheet.rect(x + 37, y + 16, all * i32::from(view.done) / 1000, 4, LIT);
}

/// The tape on its two axles behind the glass, or on its way there with the door open.
fn door(sheet: &mut Sheet, (x, y): (i32, i32), view: &PlayerView) {
    let (w, h) = DOOR;
    sheet.round2(x - 3, y - 3, w + 6, h + 6, OUTLINE);
    sheet.round2(x - 2, y - 2, w + 4, h + 4, STEEL);
    sheet.rect(x, y - 2, w, 1, SHINE);
    sheet.rect(x - 2, y, 1, h, SHINE);
    sheet.rect(x, y + h + 1, w, 1, IRON);
    sheet.round(x, y, w, h, OUTLINE);
    sheet.rect(x + 1, y + 1, w - 2, h - 2, ink(0x1b1822));
    sheet.dither(x + 1, y + 1, w - 2, h - 2, ink(0x24202c), 2);
    for axle in [x + w / 2 - 18, x + w / 2 + 17] {
        sheet.disc(axle, y + 36, 5, IRON);
        sheet.disc(axle, y + 36, 2, OUTLINE);
    }
    cassette::draw(sheet, [x + 9, y + 8 - view.open.unwrap_or(0), 104, 64], &view.name, view.reels);
    if view.open.is_some() {
        return;
    }
    // The light on the glass.
    for i in 0..h - 4 {
        for (from, light) in [(14, 46), (15, 46), (16, 46), (17, 46), (18, 46), (22, 34), (23, 34)] {
            let at = x + w - from - i / 2 - 10;
            sheet.tint(at, y + 2 + i, WHITE, light as f32 / 255.0);
        }
    }
    sheet.rect(x + w / 2 - 9, y + h - 3, 18, 3, STEEL);
    sheet.rect(x + w / 2 - 9, y + h - 3, 18, 1, SHINE);
}

/// Back, play, forward, pause, eject: the one that is down says what goes on.
fn keys(sheet: &mut Sheet, x: i32, y: i32, view: &PlayerView) {
    let pressed = match (view.open, view.playing) {
        (Some(_), _) => 4,
        (None, true) => 1,
        (None, false) => 3,
    };
    for i in 0..5 {
        let (x, down) = (x + i * 25, i == pressed);
        let sunk = if down { 3 } else { 0 };
        let y = y + sunk;
        sheet.round(x - 1, y - 1, 25, 15 - sunk, OUTLINE);
        sheet.rect(x, y, 23, 13 - sunk, if down { ink(0xa29eb0) } else { ink(0xd9d5e2) });
        sheet.rect(x, y, 23, 1, if down { ink(0xc4c0d0) } else { WHITE });
        sheet.rect(x, y + 10 - sunk, 23, 3, ink(0x8b8798));
        let c = if down { RED } else { ink(0x2a2632) };
        let (mid, top) = (x + 11, y + 2);
        let mut arrow = |at: i32, way: i32| {
            for u in 0..4 {
                sheet.rect(at + way * u, top + u, 1, 7 - 2 * u, c);
            }
        };
        match i {
            0 => [mid - 1, mid + 4].into_iter().for_each(|at| arrow(at, -1)),
            1 => arrow(mid - 1, 1),
            2 => [mid - 4, mid + 1].into_iter().for_each(|at| arrow(at, 1)),
            3 => [mid - 3, mid + 1].into_iter().for_each(|at| sheet.rect(at, top, 2, 7, c)),
            _ => {
                sheet.rect(mid - 3, top + 5, 7, 2, c);
                for u in 0..4 {
                    sheet.rect(mid - 3 + u, top + 3 - u, 7 - 2 * u, 1, c);
                }
            }
        }
    }
}
