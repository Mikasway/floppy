//! The colours the Ambience page gives the menus. The original ones change nothing drawn.

use std::sync::atomic::{AtomicU8, Ordering};

use slot_store::MenuColors;

use crate::quick_menu::plain_row_ink;
use crate::readable;

struct Tone {
    /// The chosen row, light enough to be read down to the shaded foot of a pixel letter.
    accent: [u8; 3],
    ground: [u8; 3],
}

/// How much of the wallpaper a coloured ground hides: more than the black one, that a white
/// wallpaper never leaves the grey rows short of contrast.
const VEIL: f32 = 0.92;

// The process's, like the pixel style: faces are drawn on threads of their own.
static COLORS: AtomicU8 = AtomicU8::new(0);

/// Faces already drawn keep the old colour, so slot starts again once the choice is made.
pub fn set(colors: MenuColors) {
    COLORS.store(colors as u8, Ordering::Relaxed);
}

pub fn current() -> MenuColors {
    MenuColors::ALL[usize::from(COLORS.load(Ordering::Relaxed)) % MenuColors::ALL.len()]
}

fn tone(colors: MenuColors) -> Option<Tone> {
    let (accent, ground) = match colors {
        MenuColors::Original => return None,
        MenuColors::Ocean => ([0x8f, 0xe3, 0xff], [0x04, 0x14, 0x26]),
        MenuColors::Forest => ([0xa8, 0xf0, 0x9c], [0x06, 0x1a, 0x0e]),
        MenuColors::Ember => ([0xff, 0xc9, 0x8a], [0x24, 0x0e, 0x06]),
        MenuColors::Plum => ([0xf3, 0xc4, 0xff], [0x1c, 0x0a, 0x24]),
    };
    Some(Tone { accent, ground })
}

/// The chosen row's ink in `colors`.
pub fn lit_ink(colors: MenuColors) -> [u8; 3] {
    tone(colors).map_or_else(|| plain_row_ink(true), |t| t.accent)
}

/// The arrow of the pixel style: the row's gold, or the menu colours'.
pub(crate) fn pointer_ink() -> [u8; 3] {
    tone(current()).map_or(crate::icon::CHECK_INK, |t| t.accent)
}

/// The veil between what is behind a menu and its rows: black and `alpha` dark in the original
/// colours. High Contrast keeps its black whatever the colours are.
pub fn veil(alpha: f32) -> [f32; 4] {
    match tone(current()).filter(|_| !readable::opaque()) {
        None => [0.0, 0.0, 0.0, readable::veil(alpha)],
        Some(t) => {
            let [r, g, b] = t.ground.map(|c| f32::from(c) / 255.0);
            [r, g, b, VEIL]
        }
    }
}

/// The ground of a menu with no wallpaper behind it.
pub(crate) fn bare(original: [f32; 4]) -> [f32; 4] {
    match current() {
        MenuColors::Original => original,
        _ => {
            let [r, g, b, _] = veil(1.0);
            [r, g, b, 1.0]
        }
    }
}
