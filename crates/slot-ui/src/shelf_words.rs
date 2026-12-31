//! Where the row's words stand: the game's title and its achievements' gauge, between the shelf's
//! name and the games. One height for every game, so that nothing jumps from one to the next.

use crate::draw::{Canvas, Draw};
use crate::slot_chrome::band_y;

/// Where the shelf's name ends.
const NAME_FOOT: f32 = 46.0;
/// From the top of the title's capitals to the foot of the gauge.
const WORDS_H: f32 = 44.0;
/// From the slot bar up to those capitals, where the words are drawn over a grid.
const OVER_BAR: f32 = 47.0;
/// The tallest usual game, a NES cartridge.
const TALLEST: f32 = 270.0;

/// The top of the words: with the tallest game, the same room over them, under them and under it.
fn words_top(canvas: Canvas) -> f32 {
    NAME_FOOT + ((band_y(canvas) - NAME_FOOT - WORDS_H - TALLEST) / 3.0).floor()
}

pub fn words_foot(canvas: Canvas) -> f32 {
    words_top(canvas) + WORDS_H
}

/// Takes the words drawn over the slot bar up over the games.
pub fn words_over_games(canvas: Canvas, words: &mut [Draw]) {
    let up = band_y(canvas) - OVER_BAR - words_top(canvas);
    for d in words {
        if let Draw::Tex { y, .. } | Draw::Part { y, .. } | Draw::Rect { y, .. } = d {
            *y -= up;
        }
    }
}
