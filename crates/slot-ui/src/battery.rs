use slot_gfx::{Draw, TexId};
use slot_power::{Battery, Charge};
use slot_store::BatteryDisplay;

use crate::footer::Printed;
use crate::plate::HINT_H;

pub const BOLT_PX: f32 = 18.0;

/// One pixel of the battery's art, on screen: the same square as the footer's type.
pub const ART_PX: f32 = crate::plate::HUD_SCALE as f32;
/// The capsule is 15 x 9 pixels of art: a one-pixel wall, a one-pixel gap, then the cells.
pub const GAUGE_W: f32 = 15.0 * ART_PX;
pub const GAUGE_H: f32 = 9.0 * ART_PX;
const _: () = assert!(GAUGE_H < GAUGE_W);
const NUB_W: f32 = 2.0 * ART_PX;
const NUB_H: f32 = 5.0 * ART_PX;
pub const WALL: f32 = ART_PX;
const GAP: f32 = 4.0 * ART_PX;
/// Four cells of 2 x 5 pixels, a pixel apart, as on a handheld's own gauge.
pub const CELLS: u8 = 4;
const CELL_W: f32 = 2.0 * ART_PX;
const CELL_PITCH: f32 = 3.0 * ART_PX;
const CELL_FULL: [f32; 4] = [98.0 / 255.0, 178.0 / 255.0, 72.0 / 255.0, 1.0];
const CELL_LOW: [f32; 4] = [214.0 / 255.0, 52.0 / 255.0, 74.0 / 255.0, 1.0];

/// The cells lit for a charge: one per started quarter, none when empty.
pub fn cells_lit(percent: u8) -> u8 {
    (u16::from(percent.min(100)) * u16::from(CELLS)).div_ceil(100) as u8
}

const BOLT_W: f32 = 14.0;
const BOLT_H: f32 = 14.0;
const BOLT_GAP: f32 = 5.0;
const _: () = assert!(BOLT_GAP > 0.0);

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Gauge {
    pub battery: Option<Battery>,
    pub percent: Printed,
    pub display: BatteryDisplay,
}

impl Gauge {
    fn text(self) -> Printed {
        match self.display.percent() {
            true => self.percent,
            false => Printed::default(),
        }
    }

    fn capsule_w(self) -> f32 {
        match self.display.icon() {
            true => GAUGE_W + NUB_W,
            false => 0.0,
        }
    }

    fn text_x(self) -> f32 {
        BOLT_W
            + BOLT_GAP
            + match self.display.icon() {
                true => self.capsule_w() + GAP,
                false => 0.0,
            }
    }

    pub fn row_w(self) -> f32 {
        match self.text().w {
            0 => BOLT_W + BOLT_GAP + self.capsule_w(),
            w => self.text_x() + w as f32,
        }
    }
}

pub fn draw_gauge(
    x: f32,
    y: f32,
    gauge: Gauge,
    bolt: Option<TexId>,
    ink: [u8; 3],
    out: &mut Vec<Draw>,
) {
    let Some(b) = gauge.battery else {
        return;
    };
    // On whole pixels, so every square of the art stays a square.
    let (x, y) = (x.round(), y.round());
    let colour = [
        ink[0] as f32 / 255.0,
        ink[1] as f32 / 255.0,
        ink[2] as f32 / 255.0,
        1.0,
    ];

    let rect = |x: f32, y: f32, w: f32, h: f32, out: &mut Vec<Draw>| {
        out.push(Draw::Rect { x, y, w, h, colour });
    };

    let cx = x + BOLT_W + BOLT_GAP;

    if gauge.display.icon() {
        rect(cx, y, GAUGE_W, WALL, out);
        rect(cx, y + GAUGE_H - WALL, GAUGE_W, WALL, out);
        rect(cx, y, WALL, GAUGE_H, out);
        rect(cx + GAUGE_W - WALL, y, WALL, GAUGE_H, out);
        rect(cx + GAUGE_W, y + (GAUGE_H - NUB_H) / 2.0, NUB_W, NUB_H, out);

        let lit = cells_lit(b.percent);
        let colour = if lit <= 1 { CELL_LOW } else { CELL_FULL };
        for cell in 0..lit {
            out.push(Draw::Rect {
                x: cx + 2.0 * WALL + f32::from(cell) * CELL_PITCH,
                y: y + 2.0 * WALL,
                w: CELL_W,
                h: GAUGE_H - 4.0 * WALL,
                colour,
            });
        }
    }

    if let (Charge::Charging, Some(tex)) = (b.charge, bolt) {
        out.push(Draw::Tex {
            x,
            y: y + (GAUGE_H - BOLT_H) / 2.0,
            w: BOLT_W,
            h: BOLT_H,
            tex,
            alpha: 1.0,
        });
    }

    let percent = gauge.text();
    if percent.w > 0 {
        let px = x + gauge.text_x();
        let py = y + (GAUGE_H - HINT_H as f32) / 2.0;
        out.push(match percent.face {
            Some(tex) => Draw::Tex {
                x: px,
                y: py,
                w: percent.w as f32,
                h: HINT_H as f32,
                tex,
                alpha: 1.0,
            },
            None => Draw::Rect {
                x: px,
                y: py,
                w: percent.w as f32,
                h: HINT_H as f32,
                colour: [1.0, 1.0, 1.0, 0.08],
            },
        });
    }
}
