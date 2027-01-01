//! What the music's things stand on: the player's own wallpaper, a little darker, and a floor of
//! planks over it, wider the nearer they are.

use super::sheet::{ink, mix, Sheet};
use super::Room;

const WOOD: [u8; 3] = ink(0x3a2a3c);
const GLOW: [u8; 3] = [255, 220, 220];
const DEEP: [u8; 3] = [0, 0, 10];

/// `top`: where the floor starts, on the smallest screen.
pub fn draw(sheet: &mut Sheet, room: &Room, top: i32) {
    let (w, h, top) = (sheet.w, sheet.h, room.inset + top);
    sheet.veil(0, 0, w, h, [0, 0, 0, 51]);
    let (light, dark) = (mix(WOOD, GLOW, 0.16), mix(WOOD, DEEP, 0.45));
    sheet.rect(0, top - 3, w, 3, dark);
    sheet.rect(0, top - 3, w, 1, mix(WOOD, GLOW, 0.35));
    // The joints come round once past the screen's edge.
    let round = (w + 40).max(400);
    let (mut y, mut n, mut deep) = (top, 0, 6.0f32);
    while y < h {
        let end = ((y as f32 + deep).round_ties_even() as i32).min(h);
        let (tall, half) = (end - y, y + (end - y) / 2);
        let plank = mix(WOOD, DEEP, 0.10 * (n % 2) as f32 + 0.004 * (y - top) as f32);
        let grain = mix(plank, dark, 0.4);
        sheet.rect(0, y, w, tall, plank);
        sheet.rect(0, y, w, 1, mix(plank, light, 0.5));
        sheet.rect(0, end - 1, w, 1, dark);
        for i in -1..(w / 97 + 2) {
            let x = (i * 97 + n * 41).rem_euclid(round);
            sheet.rect(x, y, 1, tall, dark);
            sheet.rect(x + 14, half, 22, 1, grain);
            sheet.rect(x + 50, half + 1, 13, 1, grain);
            sheet.rect(x + 3, y + 2, 1, 1, dark);
            sheet.rect(x - 3, y + 2, 1, 1, dark);
        }
        (y, n, deep) = (end, n + 1, deep * 1.22);
    }
}
