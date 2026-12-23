//! The pixel style's icons, drawn by hand on a grid of squares: no edge is ever softened.

use crate::icon::{Badge, Icon};

type Art = &'static [&'static str];

/// A square of the art on screen, as the lettering's.
pub(crate) const CELL: u32 = 2;

const VOLUME: Art = &[
    "....#......",
    "...##....#.",
    "..###..#..#",
    "#####...#.#",
    "#####...#.#",
    "#####...#.#",
    "#####...#.#",
    "#####...#.#",
    "..###..#..#",
    "...##....#.",
    "....#......",
];
const VOLUME_ZERO: Art = &[
    "....#......",
    "...##......",
    "..###......",
    "#####......",
    "#####......",
    "#####......",
    "#####......",
    "#####......",
    "..###......",
    "...##......",
    "....#......",
];
const VOLUME_MUTED: Art = &[
    "....#......",
    "...##......",
    "..###......",
    "#####.#...#",
    "#####..#.#.",
    "#####...#..",
    "#####..#.#.",
    "#####.#...#",
    "..###......",
    "...##......",
    "....#......",
];
const BRIGHTNESS: Art = &[
    ".....#.....",
    ".#...#...#.",
    "..#.....#..",
    "....###....",
    "...#####...",
    "##.#####.##",
    "...#####...",
    "....###....",
    "..#.....#..",
    ".#...#...#.",
    ".....#.....",
];
const BLUE_LIGHT: Art = &[
    "...####....",
    ".####......",
    ".###.......",
    "###........",
    "###........",
    "###........",
    "####......#",
    ".####....##",
    ".##########",
    "..########.",
    "....####...",
];
const FAST_FORWARD: Art = &[
    "#.....#....",
    "##....##...",
    "#.#...#.#..",
    "#..#..#..#.",
    "#...#.#...#",
    "#..#..#..#.",
    "#.#...#.#..",
    "##....##...",
    "#.....#....",
];
const FAST_FORWARD_LATCHED: Art = &[
    "#.....#....",
    "##....##...",
    "###...###..",
    "####..####.",
    "#####.#####",
    "####..####.",
    "###...###..",
    "##....##...",
    "#.....#....",
];
const REWIND: Art = &[
    "....#.....#",
    "...##....##",
    "..###...###",
    ".####..####",
    "#####.#####",
    ".####..####",
    "..###...###",
    "...##....##",
    "....#.....#",
];
const ALERT: Art = &[
    "....#....",
    "...###...",
    "...###...",
    "..##.##..",
    "..##.##..",
    ".###.###.",
    ".#######.",
    "####.####",
    "#########",
];
const CHARGING: Art = &[
    "....##.",
    "...##..",
    "..##...",
    ".#####.",
    "...##..",
    "..##...",
    ".##....",
];
const HEADPHONES: Art = &[
    "...#####...",
    "..#.....#..",
    ".#.......#.",
    "#.........#",
    "#.........#",
    "##.......##",
    "###.....###",
    "###.....###",
    "###.....###",
    ".##.....##.",
];
const HEADPHONES_MUTED: Art = &[
    "...#####...",
    "..#.....#..",
    ".#.......#.",
    "#.........#",
    "#.........#",
    "##.#...#.##",
    "##..#.#..##",
    "##...#...##",
    "##..#.#..##",
    "##.#...#.##",
];
const CAMERA: Art = &[
    "....###....",
    "###########",
    "###.....###",
    "##..###..##",
    "##.#####.##",
    "##..###..##",
    "###.....###",
    "###########",
];
/// A quarter of the sun and a spark: the light a solar cart feels.
const SUNLIGHT: Art = &[
    "####.##....",
    "####.......",
    "####.......",
    "###..#.....",
    "......#.##.",
    "#......##..",
    "#.....##...",
    ".....#####.",
    ".......##..",
    "......##...",
    ".....##....",
];
// The keys' icons: strokes of two squares, as the letters beside them.
const BACKSPACE: Art = &[
    "....##########",
    "...###########",
    "..####..##..##",
    ".######....###",
    "########..####",
    "########..####",
    ".######....###",
    "..####..##..##",
    "...###########",
    "....##########",
];
const RETURN: Art = &[
    "....##......##",
    "...###......##",
    "..####......##",
    ".#####......##",
    "##############",
    "##############",
    ".#####........",
    "..####........",
    "...###........",
    "....##........",
];
const SHIFT: Art = &[
    "......##......",
    ".....####.....",
    "....######....",
    "...###..###...",
    "..###....###..",
    ".###......###.",
    "#####....#####",
    "#####....#####",
    "...##....##...",
    "...##....##...",
    "...########...",
    "...########...",
];
const SPACE: Art = &[
    "##..........##",
    "##..........##",
    "##..........##",
    "##..........##",
    "##############",
    "##############",
];
const KID: Art = &[
    ".##....##.",
    "####..####",
    "##########",
    ".########.",
    ".##.##.##.",
    ".########.",
    ".###..###.",
    ".########.",
    "..######..",
];
const LINK: Art = &[
    ".####..####.",
    "#....##....#",
    "#..######..#",
    "#....##....#",
    ".####..####.",
];
const LINK_BROKEN: Art = &[
    "....#..#....",
    ".###....###.",
    "#..........#",
    "#..##..##..#",
    "#..........#",
    ".###....###.",
    "....#..#....",
];
pub(crate) const LOCK: Art = &[
    "..#####..",
    ".##...##.",
    ".##...##.",
    ".##...##.",
    "#########",
    "#########",
    "####.####",
    "####.####",
    "#########",
    "#########",
];

pub(crate) fn icon(icon: Icon) -> Art {
    match icon {
        Icon::Volume => VOLUME,
        Icon::VolumeZero => VOLUME_ZERO,
        Icon::VolumeMuted => VOLUME_MUTED,
        Icon::Brightness => BRIGHTNESS,
        Icon::BlueLight => BLUE_LIGHT,
        Icon::FastForward => FAST_FORWARD,
        Icon::FastForwardLatched => FAST_FORWARD_LATCHED,
        Icon::Rewind => REWIND,
        Icon::Alert => ALERT,
        Icon::Charging => CHARGING,
        Icon::Headphones => HEADPHONES,
        Icon::HeadphonesMuted => HEADPHONES_MUTED,
        Icon::Camera => CAMERA,
        Icon::Sunlight => SUNLIGHT,
        Icon::Backspace => BACKSPACE,
        Icon::Return => RETURN,
        Icon::Shift => SHIFT,
        Icon::Space => SPACE,
        Icon::Kid => KID,
    }
}

pub(crate) fn badge(badge: Badge) -> Art {
    match badge {
        Badge::Link => LINK,
        Badge::LinkBroken => LINK_BROKEN,
    }
}

/// The art's coverage, 0 or 255, in the middle of a `w` x `h` box: its squares are [`CELL`]
/// pixels wide, or more by whole steps when the box has the room (the card's alert).
pub(crate) fn coverage(art: Art, w: u32, h: u32) -> Vec<u8> {
    let (cols, rows) = (art[0].len() as u32, art.len() as u32);
    let k = (w / cols).min(h / rows) / CELL * CELL;
    let k = k.max(1);
    let start = |room: u32, art: u32| room.saturating_sub(art * k) / 2;
    let (x0, y0) = (start(w, cols), start(h, rows));
    let mut out = vec![0u8; (w * h) as usize];
    for y in y0..(y0 + rows * k).min(h) {
        for x in x0..(x0 + cols * k).min(w) {
            if art[((y - y0) / k) as usize].as_bytes()[((x - x0) / k) as usize] == b'#' {
                out[(y * w + x) as usize] = 255;
            }
        }
    }
    out
}

/// A soft shape on the grid: each [`CELL`] square of it whole or empty, as its half-size drawing
/// covers it or not, cut to `w` x `h`.
pub(crate) fn stepped(half: &crate::CartFace, w: u32, h: u32) -> crate::CartFace {
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let from = ((y / CELL * half.w + x / CELL) * 4) as usize;
            if half.rgba[from + 3] >= 128 {
                let at = ((y * w + x) * 4) as usize;
                rgba[at..at + 3].copy_from_slice(&half.rgba[from..from + 3]);
                rgba[at + 3] = 255;
            }
        }
    }
    crate::CartFace { rgba, w, h }
}
