//! How large a game stands on the shelf, and where: none smaller than a PlayStation case nor
//! larger than a Game Boy Advance cartridge, each console's usual one halfway between the game's
//! title and the slot bar. The pictures and the moulds keep their own sizes.

use slot_store::Platform;

use crate::cart::cart_box;
use crate::draw::Canvas;
use crate::home::{HomeMould, HOME_CART_W};
use crate::shelf_words::words_foot;
use crate::slot_chrome::band_y;

/// The tall ones are this wide.
const TALL_W: f32 = 240.0;

/// The size a game is drawn at on the shelf, of its picture's: `mould` is the one it was drawn with.
pub fn shelf_scale(platform: Platform, mould: Option<HomeMould>) -> f32 {
    use HomeMould::*;
    let tall = match platform {
        Platform::Nes | Platform::Gb | Platform::Gbc | Platform::Gg => true,
        _ => matches!(
            mould,
            Some(MegaDriveEa | MegaDriveAccolade | MegaDriveCodemasters | MegaDriveVr | MasterSystemJp)
        ),
    };
    if tall { TALL_W / HOME_CART_W as f32 } else { 1.0 }
}

/// The least room between the words and a game.
const CLEAR: f32 = 8.0;

/// Where a console's games stand, all of them on the one line: lower when its tallest one, a
/// Japanese Master System cartridge say, would reach the words.
pub fn foot_y(canvas: Canvas, platform: Platform) -> f32 {
    let usual = HomeMould::default_for(platform);
    let h = usual.map_or(cart_box(platform).1, |m| m.own_size().1) as f32 * shelf_scale(platform, usual);
    let tallest = HomeMould::ALL.iter().filter(|m| m.platform() == platform);
    let tallest = tallest.map(|m| m.own_size().1 as f32 * shelf_scale(platform, Some(*m))).fold(h, f32::max);
    let words = words_foot(canvas);
    ((words + band_y(canvas) + h) / 2.0).max(words + CLEAR + tallest).ceil()
}
