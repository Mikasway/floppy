//! The stylus of a DS game on a panel that is not touched: a stick moves a point over the bottom
//! screen, and a button puts it down.

use slot_gfx::{Draw, DS_SCREEN_H, DS_SCREEN_W};
use slot_ui::CHECK_INK;

/// The part of the stick's way around its middle that moves nothing.
const DEAD: f32 = 0.18;
/// DS pixels per second with the stick all the way over.
const SPEED: f32 = 200.0;
/// How long the arrow stays once nothing moves, in seconds.
const SHOWN_S: f32 = 2.0;
/// A frame that took longer moves the point no further.
const LONGEST: f32 = 0.1;

#[derive(Clone, Debug)]
pub struct Stylus {
    at: [f32; 2],
    down: bool,
    still: f32,
}

impl Default for Stylus {
    fn default() -> Self {
        Stylus {
            at: [DS_SCREEN_W as f32 / 2.0, DS_SCREEN_H as f32 / 2.0],
            down: false,
            still: SHOWN_S,
        }
    }
}

impl Stylus {
    /// Moves by the stick, `tilt` in libretro's -32768..32767, over `dt` seconds. The point
    /// touched, if it is `down`.
    pub fn step(&mut self, tilt: [i16; 2], down: bool, dt: f32) -> Option<(u8, u8)> {
        let [x, y] = tilt.map(|v| v as f32 / i16::MAX as f32);
        let lean = x.hypot(y);
        let dt = dt.clamp(0.0, LONGEST);
        self.still += dt;
        if lean > DEAD {
            let by = SPEED * dt * (lean.min(1.0) - DEAD) / (1.0 - DEAD) / lean;
            let last = [DS_SCREEN_W as f32 - 1.0, DS_SCREEN_H as f32 - 1.0];
            for ((at, way), last) in self.at.iter_mut().zip([x, y]).zip(last) {
                *at = (*at + way * by).clamp(0.0, last);
            }
        }
        if lean > DEAD || down {
            self.still = 0.0;
        }
        self.down = down;
        self.touch()
    }

    /// Nothing is touched any more, and the arrow is gone.
    pub fn lift(&mut self) {
        self.down = false;
        self.still = SHOWN_S;
    }

    pub fn touch(&self) -> Option<(u8, u8)> {
        self.down.then(|| (self.at[0] as u8, self.at[1] as u8))
    }

    pub fn shown(&self) -> bool {
        self.down || self.still < SHOWN_S
    }

    /// The arrow over the bottom screen, drawn at `screen`. Its tip is the point touched.
    pub fn draw(&self, screen: [f32; 4], out: &mut Vec<Draw>) {
        if !self.shown() {
            return;
        }
        let [x, y, w, h] = screen;
        let tip = [
            (x + (self.at[0].floor() + 0.5) * w / DS_SCREEN_W as f32).floor(),
            (y + (self.at[1].floor() + 0.5) * h / DS_SCREEN_H as f32).floor(),
        ];
        // Turned back at the right and at the foot, so it never leaves the screen it is on.
        let size = [ARROW[0].len() as f32 * PIXEL, ARROW.len() as f32 * PIXEL];
        let back = [tip[0] + size[0] > x + w, tip[1] + size[1] > y + h];
        for (row, line) in ARROW.iter().enumerate() {
            let line = line.as_bytes();
            let mut from = 0;
            while from < line.len() {
                let run = line[from..].iter().take_while(|p| **p == line[from]).count();
                let colour = match line[from] {
                    b'#' => Some([0.0, 0.0, 0.0, 1.0]),
                    b'o' if self.down => Some(ink(CHECK_INK)),
                    b'o' => Some([1.0; 4]),
                    _ => None,
                };
                if let Some(colour) = colour {
                    let (w, h) = (run as f32 * PIXEL, PIXEL);
                    let off = [from as f32 * PIXEL, row as f32 * PIXEL];
                    let x = if back[0] { tip[0] + PIXEL - off[0] - w } else { tip[0] + off[0] };
                    let y = if back[1] { tip[1] + PIXEL - off[1] - h } else { tip[1] + off[1] };
                    out.push(Draw::Rect { x, y, w, h, colour });
                }
                from += run;
            }
        }
    }
}

fn ink([r, g, b]: [u8; 3]) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

const PIXEL: f32 = 2.0;

const ARROW: [&str; 12] = [
    "#.......",
    "##......",
    "#o#.....",
    "#oo#....",
    "#ooo#...",
    "#oooo#..",
    "#ooooo#.",
    "#ooo####",
    "#o#oo#..",
    "##.#oo#.",
    "#..#oo#.",
    "....##..",
];

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: [i16; 2] = [i16::MAX, 0];

    fn at(s: &mut Stylus) -> (u8, u8) {
        s.step([0, 0], true, 0.0).unwrap()
    }

    #[test]
    fn a_stick_at_rest_moves_nothing_and_shows_nothing() {
        let mut s = Stylus::default();
        for tilt in [[0, 0], [4000, -3000], [-5000, 0]] {
            assert_eq!(s.step(tilt, false, 0.1), None);
            assert!(!s.shown());
        }
        assert_eq!(at(&mut s), (128, 96));
    }

    #[test]
    fn it_stays_on_the_bottom_screen() {
        let mut s = Stylus::default();
        for (tilt, corner) in [([i16::MAX; 2], (255, 191)), ([i16::MIN; 2], (0, 0))] {
            for _ in 0..200 {
                s.step(tilt, false, 1.0 / 60.0);
            }
            assert_eq!(at(&mut s), corner);
        }
    }

    #[test]
    fn it_goes_as_far_whatever_the_frame_rate_and_as_fast_as_the_stick_leans() {
        let gone = |tilt: [i16; 2], frames: u32| {
            let mut s = Stylus::default();
            for _ in 0..frames {
                s.step(tilt, false, 0.5 / frames as f32);
            }
            s.at[0] - 128.0
        };
        assert!((gone(RIGHT, 30) - gone(RIGHT, 15)).abs() < 0.1);
        assert!((gone(RIGHT, 30) - 100.0).abs() < 0.5, "{}", gone(RIGHT, 30));
        let half = gone([i16::MAX / 2, 0], 30);
        assert!(half > 20.0 && half < 60.0, "{half}");
        let mut late = Stylus::default();
        late.step(RIGHT, false, 9.0);
        assert!(late.at[0] - 128.0 <= SPEED * LONGEST + 0.1, "a stall threw the stylus away");
    }

    #[test]
    fn held_down_it_drags_and_let_go_it_touches_nothing() {
        let mut s = Stylus::default();
        let first = s.step([0, 0], true, 0.02).unwrap();
        let then = s.step(RIGHT, true, 0.05).unwrap();
        assert!(then.0 > first.0 && then.1 == first.1);
        assert_eq!(s.step([0, 0], false, 0.02), None);
        s.step([0, 0], true, 0.02);
        s.lift();
        assert_eq!(s.touch(), None);
        assert!(!s.shown());
    }

    #[test]
    fn the_arrow_goes_two_seconds_after_the_last_move() {
        let mut s = Stylus::default();
        s.step(RIGHT, false, 0.02);
        for _ in 0..19 {
            s.step([0, 0], false, 0.1);
        }
        assert!(s.shown());
        for _ in 0..2 {
            s.step([0, 0], false, 0.1);
        }
        assert!(!s.shown());
    }

    #[test]
    fn the_arrow_stays_on_its_screen() {
        for screen in [[512.0, 276.0, 208.0, 156.0], [40.0, 0.0, 640.0, 480.0]] {
            let [x, y, w, h] = screen;
            for tilt in [[i16::MAX; 2], [i16::MIN; 2], [i16::MAX, i16::MIN], [i16::MIN, i16::MAX]] {
                let mut s = Stylus::default();
                for _ in 0..200 {
                    s.step(tilt, true, 1.0 / 60.0);
                }
                let mut out = Vec::new();
                s.draw(screen, &mut out);
                assert!(!out.is_empty());
                for d in out {
                    let Draw::Rect { x: rx, y: ry, w: rw, h: rh, .. } = d else { panic!("{d:?}") };
                    let on = rx >= x && ry >= y && rx + rw <= x + w + 1.0 && ry + rh <= y + h + 1.0;
                    assert!(on, "{d:?} leaves {screen:?}");
                }
            }
        }
    }
}
