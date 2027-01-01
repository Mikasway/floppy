//! Where the two screens of a DS game go on a console that has one panel.

use slot_gfx::{Canvas, DS_SCREEN_H, DS_SCREEN_W};

/// What the Layout row says: one screen alone, or both.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    Top,
    Bottom,
    #[default]
    Both,
}

impl Shown {
    pub const ALL: [Shown; 3] = [Shown::Top, Shown::Bottom, Shown::Both];

    /// Its name in `Config/game_controls.json`.
    pub fn key(self) -> &'static str {
        match self {
            Shown::Top => "top",
            Shown::Bottom => "bottom",
            Shown::Both => "both",
        }
    }

    pub fn parse(key: &str) -> Option<Shown> {
        Shown::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn step(self, forward: bool) -> Shown {
        let by = if forward { 1 } else { Shown::ALL.len() - 1 };
        Shown::ALL[(self as usize + by) % Shown::ALL.len()]
    }

    /// `switched`: the player asked for the other screen since the game went in.
    pub fn view(self, switched: bool) -> View {
        View {
            both: self == Shown::Both,
            top: (self != Shown::Bottom) != switched,
        }
    }
}

/// `top`: the top screen is the large one, or the one shown alone.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub both: bool,
    pub top: bool,
}

/// The least width that keeps the small screen readable.
const SMALLEST: f32 = 128.0;

/// The large screen and the small one on `canvas`, as x, y, w and h. The large one takes a whole
/// number of pixels per pixel; the small one takes the room left on its right, their feet on one
/// line, or the room under it when that is larger.
pub fn both(canvas: Canvas) -> [[f32; 4]; 2] {
    let (w, h) = (DS_SCREEN_W as f32, DS_SCREEN_H as f32);
    let most = (canvas.w / w).min(canvas.h / h).floor().max(1.0) as u32;
    let room = |k: u32| {
        let (bw, bh) = (w * k as f32, h * k as f32);
        // Its height stays whole, as its width.
        let whole = |width: f32| (width.min(bw) / 4.0).floor() * 4.0;
        (bw, bh, whole(canvas.w - bw), whole((canvas.h - bh) * w / h))
    };
    let (bw, bh, beside, under) = (1..=most)
        .rev()
        .map(room)
        .find(|(_, _, beside, under)| beside.max(*under) >= SMALLEST)
        .unwrap_or_else(|| room(1));
    if beside >= under {
        let sh = beside * h / w;
        let x = ((canvas.w - bw - beside) / 2.0).floor();
        let y = ((canvas.h - bh) / 2.0).floor();
        return [[x, y, bw, bh], [x + bw, y + bh - sh, beside, sh]];
    }
    let sh = under * h / w;
    let y = ((canvas.h - bh - sh) / 2.0).floor();
    let across = |w: f32| ((canvas.w - w) / 2.0).floor();
    [[across(bw), y, bw, bh], [across(under), y + bh, under, sh]]
}

/// Where the bottom screen is, the one that is touched: `alone` is the place of a screen shown
/// by itself. `None` when it is not on the panel.
pub fn touched(view: View, canvas: Canvas, alone: [f32; 4]) -> Option<[f32; 4]> {
    let [large, small] = both(canvas);
    match (view.both, view.top) {
        (true, true) => Some(small),
        (true, false) => Some(large),
        (false, true) => None,
        (false, false) => Some(alone),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANELS: [(u32, u32); 3] = [(720, 480), (640, 480), (720, 720)];

    #[test]
    fn the_two_screens_never_overlap_nor_leave_the_panel() {
        for panel in PANELS {
            let c = Canvas::of(panel);
            let [a, b] = both(c);
            for [x, y, w, h] in [a, b] {
                assert!(x >= 0.0 && y >= 0.0 && x + w <= c.w && y + h <= c.h, "{panel:?}: {x} {y} {w} {h}");
                assert_eq!(w * 3.0, h * 4.0, "{panel:?} is not 4:3");
                assert!([x, y, w, h].iter().all(|v| v.fract() == 0.0), "{panel:?} blurs an edge");
            }
            let apart = a[0] + a[2] <= b[0] || a[1] + a[3] <= b[1];
            assert!(apart, "{panel:?}: {a:?} over {b:?}");
            assert_eq!(a[2] % DS_SCREEN_W as f32, 0.0, "{panel:?}: the large screen is not sharp");
        }
    }

    #[test]
    fn each_panel_gets_the_places_agreed() {
        let at = |panel| both(Canvas::of(panel));
        assert_eq!(at((720, 480)), [[0.0, 48.0, 512.0, 384.0], [512.0, 276.0, 208.0, 156.0]]);
        assert_eq!(at((640, 480)), [[0.0, 48.0, 512.0, 384.0], [512.0, 336.0, 128.0, 96.0]]);
        assert_eq!(at((720, 720)), [[104.0, 0.0, 512.0, 384.0], [136.0, 384.0, 448.0, 336.0]]);
    }

    #[test]
    fn switching_shows_the_other_screen_and_switching_again_gives_it_back() {
        for shown in Shown::ALL {
            let (first, other) = (shown.view(false), shown.view(true));
            assert_eq!(first.both, other.both);
            assert_ne!(first.top, other.top);
        }
        assert!(Shown::default().view(false).top && Shown::default().view(false).both);
        assert!(!Shown::Bottom.view(false).top);
    }

    #[test]
    fn the_row_goes_round_and_its_words_are_read_again() {
        for shown in Shown::ALL {
            assert_eq!(shown.step(true).step(false), shown);
            assert_eq!(Shown::parse(shown.key()), Some(shown));
        }
        assert_eq!(Shown::parse("side"), None);
    }

    #[test]
    fn the_top_screen_alone_leaves_nothing_to_touch() {
        let c = Canvas::of((720, 480));
        let alone = [40.0, 0.0, 640.0, 480.0];
        assert_eq!(touched(Shown::Top.view(false), c, alone), None);
        assert_eq!(touched(Shown::Top.view(true), c, alone), Some(alone));
        assert_eq!(touched(Shown::Both.view(false), c, alone), Some(both(c)[1]));
        assert_eq!(touched(Shown::Both.view(true), c, alone), Some(both(c)[0]));
    }
}
