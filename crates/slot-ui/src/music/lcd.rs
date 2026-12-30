//! The green screen: the boombox's own, and the strip that says what is in the player.

use super::sheet::{cut, ink, width, Ink, Sheet, At, OUTLINE, SMALL, TITLE};
use super::{button, Strip};
use crate::bitmaps::ButtonLegend;
use crate::i18n::tr;

/// What is lit on it, and what could be.
pub const LIT: Ink = ink(0x1f3018);
pub const UNLIT: Ink = ink(0x86a84c);

pub fn draw(sheet: &mut Sheet, x: i32, y: i32, w: i32, h: i32) {
    sheet.round2(x - 3, y - 3, w + 6, h + 6, OUTLINE);
    sheet.round2(x - 2, y - 2, w + 4, h + 4, ink(0x2c1a20));
    sheet.round(x - 1, y - 1, w + 2, h + 2, ink(0x141a10));
    sheet.rect(x, y, w, h, ink(0x9cbf5a));
    for j in (y + 2..y + h).step_by(2) {
        sheet.rect(x + 1, j, w - 1, 1, ink(0xa6c964));
    }
    let shade = ink(0x7a9a44);
    sheet.rect(x, y, w, 2, shade);
    sheet.rect(x, y, 1, h, shade);
}

/// The track in the player, over the slot bar.
pub fn strip(sheet: &mut Sheet, y: i32, strip: &Strip) {
    let (x, w) = (14, sheet.w - 28);
    draw(sheet, x, y, w, 14);
    if strip.playing {
        for i in 0..4 {
            sheet.rect(x + 6 + i, y + 3 + i, 1, 8 - 2 * i, LIT);
        }
    } else {
        sheet.rect(x + 5, y + 3, 2, 8, LIT);
        sheet.rect(x + 9, y + 3, 2, 8, LIT);
    }
    let word = tr("Player");
    let key = x + w - 47;
    button(sheet, ButtonLegend::Start, key, y - 7);
    let end = key - 5 - width(SMALL, &word);
    sheet.text(SMALL, &word, end, y + 4, LIT, At::Left);
    sheet.text(TITLE, &cut(TITLE, &strip.title, end - 8 - (x + 16)), x + 16, y + 3, LIT, At::Left);
}
