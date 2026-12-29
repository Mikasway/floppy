use slot_gfx::{Canvas, Draw};
use slot_input::Millis;

const DELAY: Millis = 30_000;
const FRAME: Millis = 250;

#[derive(Default)]
pub(crate) struct IdleTv {
    since: Option<Millis>,
}

impl IdleTv {
    pub(crate) fn update(&mut self, now: Millis, eligible: bool) {
        if eligible {
            self.since.get_or_insert(now);
        } else {
            self.since = None;
        }
    }

    pub(crate) fn frame(&self, now: Millis) -> Option<u64> {
        let age = now.saturating_sub(self.since?);
        age.checked_sub(DELAY).map(|elapsed| elapsed / FRAME)
    }

    pub(crate) fn wake(&mut self, now: Millis) -> bool {
        let was_showing = self.frame(now).is_some();
        self.since = None;
        was_showing
    }
}

pub(crate) fn draw(canvas: Canvas, frame: u64, pixel: bool, out: &mut Vec<Draw>) {
    let (w, h) = (canvas.w, canvas.h);
    let scale = (w / 640.0).min(h / 480.0);
    let (set_w, set_h) = (252.0 * scale, 188.0 * scale);
    let (x, y) = ((w - set_w) * 0.5, (h - set_h) * 0.5);
    let ink = if pixel {
        [0.20, 0.22, 0.25, 1.0]
    } else {
        [0.15, 0.17, 0.21, 1.0]
    };
    let mut rect = |x, y, w, h, colour| out.push(Draw::Rect { x, y, w, h, colour });
    rect(0.0, 0.0, w, h, [0.035, 0.039, 0.047, 1.0]);
    rect(x + 33.0 * scale, y + set_h, 24.0 * scale, 8.0 * scale, ink);
    rect(
        x + set_w - 57.0 * scale,
        y + set_h,
        24.0 * scale,
        8.0 * scale,
        ink,
    );
    rect(x, y, set_w, set_h, ink);
    let (sx, sy) = (x + 12.0 * scale, y + 12.0 * scale);
    let (sw, sh) = (201.0 * scale, 164.0 * scale);
    rect(sx, sy, sw, sh, [0.053, 0.065, 0.08, 1.0]);
    let colours = [
        [0.38, 0.47, 0.48, 1.0],
        [0.34, 0.43, 0.55, 1.0],
        [0.48, 0.37, 0.51, 1.0],
        [0.49, 0.39, 0.35, 1.0],
    ];
    for (i, colour) in colours.into_iter().enumerate() {
        let bar = sw * 0.25;
        rect(sx + i as f32 * bar, sy, bar, sh * 0.72, colour);
    }
    let scan = (frame % 64) as f32 / 64.0;
    rect(sx, sy + scan * sh, sw, scale, [0.82, 0.88, 0.9, 0.13]);
    for n in 0..5 {
        rect(
            x + 224.0 * scale,
            y + (62.0 + n as f32 * 7.0) * scale,
            16.0 * scale,
            2.0 * scale,
            [0.05, 0.06, 0.07, 1.0],
        );
    }
    rect(
        x + 231.0 * scale,
        y + 157.0 * scale,
        3.0 * scale,
        3.0 * scale,
        [0.41, 0.58, 0.41, 1.0],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_continuously_idle_shelf_starts_the_television() {
        let mut tv = IdleTv::default();
        assert_eq!(tv.frame(60_000), None);
        tv.update(60_000, true);
        assert_eq!(tv.frame(89_999), None);
        assert_eq!(tv.frame(90_000), Some(0));
        assert_eq!(tv.frame(90_249), Some(0));
        assert_eq!(tv.frame(90_250), Some(1));
        assert!(tv.wake(90_250));
        assert_eq!(tv.frame(90_250), None);
        tv.update(90_251, true);
        tv.update(99_000, false);
        assert_eq!(tv.frame(140_000), None);
    }
}
