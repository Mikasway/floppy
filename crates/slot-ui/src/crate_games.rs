//! The games stood in a crate of the wall of collections: side by side, upright, their feet behind
//! its front. When they are too many for its width they first go over each other's plastic, then all
//! get smaller: a label is never covered from the side nor from above.

use slot_store::Platform;

use crate::cart::shelf_mould;
use crate::home::HomeMould;
use crate::shelf::Shelf;
use crate::silhouette::GbShell;

/// The most of a game that stands out of its crate.
const OUT: f32 = 66.0;
/// What of it is always down behind the front.
const DOWN: f32 = 4.0;
/// From the sides of the crate to its games.
const SIDE: i32 = 10;
/// How much lower than the highest each stands.
const LOWER: [f32; 3] = [2.0, 0.0, 4.0];
/// Kept clear beside a label another game goes near.
const CLEAR: f32 = 3.0;

/// What a game's outline is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GameShape {
    platform: Platform,
    mould: Option<HomeMould>,
    shell: Option<GbShell>,
}

impl GameShape {
    /// Whether the game is there, at these shares of its picture's sides.
    pub(crate) fn covers(&self, u: f32, v: f32) -> bool {
        let ((w, h), _, mask) = shelf_mould(self.platform, self.mould, self.shell);
        let (x, y) = ((u * w as f32) as u32, (v * h as f32) as u32);
        x < w && y < h && mask.get((y * w + x) as usize).is_some_and(|a| *a > 127)
    }

    /// Where its label is, x, y, w and h, in shares of its picture's sides.
    pub(crate) fn label_shares(&self) -> [f32; 4] {
        let ((w, h), (x, y, lw, lh), _) = shelf_mould(self.platform, self.mould, self.shell);
        let (w, h) = (w as f32, h as f32);
        [x as f32 / w, y as f32 / h, lw as f32 / w, lh as f32 / h]
    }
}

/// A game in its crate: its picture's rect, from the top left corner of the crate's front.
#[derive(Clone, Debug, PartialEq)]
pub struct CrateGame {
    /// Its place on its shelf.
    pub index: usize,
    pub rect: [i32; 4],
    pub shape: GameShape,
    /// Where its label is from, across, and to.
    pub label: (f32, f32),
}

/// How wide a game is where it has the room.
fn natural_w(platform: Platform) -> f32 {
    match platform {
        Platform::Snes | Platform::NeoGeo => 108.0,
        Platform::Gba | Platform::Gbav => 100.0,
        Platform::Md | Platform::Sms => 96.0,
        Platform::Nes | Platform::Ps1 | Platform::Dc | Platform::Port | Platform::Tic80 | Platform::Psp => 84.0,
        Platform::Gb | Platform::Gbc | Platform::Gg => 76.0,
        #[cfg(feature = "nds")]
        Platform::Nds => 68.0,
    }
}

fn even(v: f32) -> i32 {
    (v / 2.0).round() as i32 * 2
}

/// `games` of `shelf` in a crate `crate_w` wide, `rise` up out of it, in the order they are drawn.
pub fn crate_games(shelf: &Shelf, games: &[usize], crate_w: u32, rise: i32) -> Vec<CrateGame> {
    struct One {
        index: usize,
        shape: GameShape,
        w: f32,
        tall: f32,
        above: f32,
        left: f32,
        right: f32,
    }
    let ones: Vec<One> = games
        .iter()
        .filter_map(|&index| {
            let platform = shelf.carts.get(index)?.platform;
            let shape = GameShape { platform, mould: shelf.mould(index), shell: shelf.shell(index) };
            let ((w, h), label, _) = shelf_mould(platform, shape.mould, shape.shell);
            let (w, h) = (w as f32, h as f32);
            Some(One {
                index,
                shape,
                w: natural_w(platform),
                tall: h / w,
                above: shape.mould.map_or(0.0, |m| m.top_share()),
                left: label.0 as f32 / w,
                right: 1.0 - (label.0 + label.2) as f32 / w,
            })
        })
        .collect();
    // Between two, the wider plastic is the one covered: how much of it, and whether by the second.
    let pairs: Vec<(f32, bool)> = ones
        .windows(2)
        .map(|two| {
            let (first, second) = (two[0].right * two[0].w - CLEAR, two[1].left * two[1].w - CLEAR);
            (first.max(second).max(0.0), first >= second)
        })
        .collect();
    let room = crate_w as f32 - 2.0 * SIDE as f32;
    let (total, spare): (f32, f32) = (ones.iter().map(|o| o.w).sum(), pairs.iter().map(|p| p.0).sum());
    let (scale, tight) = match total - room {
        over if over <= 0.0 => (1.0, 0.0),
        over if over <= spare => (1.0, over / spare),
        _ => (room / (total - spare), 1.0),
    };
    let mut x = SIDE as f32 + (room - (total - spare * tight) * scale) / 2.0;
    let (mut depth, mut placed) = (0, Vec::new());
    for (i, one) in ones.iter().enumerate() {
        let (w, h) = (one.w * scale, one.w * scale * one.tall);
        let out = OUT.min(h * (1.0 - one.above) - DOWN) - LOWER[i % LOWER.len()];
        let rect = [even(x), even(-out - h * one.above) - rise, even(w), even(h)];
        let label = (one.left, 1.0 - one.right);
        placed.push((depth, CrateGame { index: one.index, rect, shape: one.shape, label }));
        if let Some((over, by_second)) = pairs.get(i) {
            x += w - over * tight * scale;
            depth += if *by_second { 1 } else { -1 };
        }
    }
    placed.sort_by_key(|(depth, _)| *depth);
    placed.into_iter().map(|(_, game)| game).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::Cart;

    #[test]
    fn no_label_is_covered_by_a_neighbour_and_no_game_leaves_the_crate() {
        let all = [
            Platform::Gba,
            Platform::Gb,
            Platform::Gbc,
            Platform::Snes,
            Platform::Nes,
            Platform::Md,
            Platform::Sms,
            Platform::Gg,
            Platform::NeoGeo,
            Platform::Ps1,
            Platform::Dc,
            Platform::Psp,
            Platform::Port,
            Platform::Tic80,
        ];
        let cart = |platform: &Platform| Cart {
            platform: *platform,
            stem: "A game".into(),
            rom: Default::default(),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let shelf = Shelf::new(all.iter().map(cart).collect());
        let n = all.len();
        for crate_w in [184, 208] {
            for i in 0..n * n * n {
                let games = [i % n, i / n % n, i / n / n];
                for count in 1..=3 {
                    let placed = crate_games(&shelf, &games[..count], crate_w, 0);
                    assert_eq!(placed.len(), count);
                    for (z, game) in placed.iter().enumerate() {
                        let [x, y, w, h] = game.rect;
                        assert!(x >= 4 && x + w <= crate_w as i32 - 4, "{games:?}: {placed:?}");
                        assert!((-(OUT as i32) - 2..0).contains(&(y + (h as f32 * game.shape.mould.map_or(0.0, |m| m.top_share())) as i32)));
                        assert!(y + h > 0 && y + h < 76, "its foot is behind the front: {placed:?}");
                        let label = [game.label.0, game.label.1].map(|at| x as f32 + at * w as f32);
                        for over in &placed[z + 1..] {
                            let [ox, _, ow, _] = over.rect.map(|v| v as f32);
                            assert!(ox + ow <= label[0] + 1.0 || ox >= label[1] - 1.0, "{games:?}: {placed:?}");
                        }
                    }
                }
            }
        }
    }
}
