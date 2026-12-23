use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use fontdue::{Font, FontSettings};

use crate::{pixel_icon, text, CartFace};

const SYMBOLS_TTF: &[u8] = include_bytes!("../assets/SymbolsNerdFontMono-Regular.ttf");

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Volume,
    VolumeZero,
    VolumeMuted,
    Brightness,
    BlueLight,
    FastForward,
    FastForwardLatched,
    Rewind,
    Alert,
    Charging,
    Headphones,
    HeadphonesMuted,
    Camera,
    Sunlight,
    Backspace,
    Return,
    Shift,
    Space,
    Kid,
}

impl Icon {
    pub const ALL: [Icon; 19] = [
        Icon::Volume,
        Icon::VolumeZero,
        Icon::VolumeMuted,
        Icon::Brightness,
        Icon::BlueLight,
        Icon::FastForward,
        Icon::FastForwardLatched,
        Icon::Rewind,
        Icon::Alert,
        Icon::Charging,
        Icon::Headphones,
        Icon::HeadphonesMuted,
        Icon::Camera,
        Icon::Sunlight,
        Icon::Backspace,
        Icon::Return,
        Icon::Shift,
        Icon::Space,
        Icon::Kid,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn glyph(self) -> char {
        match self {
            Icon::Volume => '\u{f028}',
            Icon::VolumeZero => '\u{f026}',
            Icon::VolumeMuted => '\u{f075f}',
            Icon::Brightness => '\u{f185}',
            Icon::BlueLight => '\u{f186}',
            Icon::FastForward => '\u{f06d2}',
            Icon::FastForwardLatched => '\u{f0211}',
            Icon::Rewind => '\u{f04a}',
            Icon::Alert => '\u{f0026}',
            Icon::Charging => '\u{f0e7}',
            Icon::Headphones => '\u{f025}',
            Icon::HeadphonesMuted => '\u{f07ce}',
            Icon::Camera => '\u{f030}',
            Icon::Sunlight => '\u{f0a72}',
            Icon::Backspace => '\u{f0b5c}',
            Icon::Return => '\u{f0311}',
            Icon::Shift => '\u{f0636}',
            Icon::Space => '\u{f1050}',
            Icon::Kid => '\u{f18fb}',
        }
    }
}

const HALO: [u8; 3] = [0x08, 0x08, 0x0a];
pub const HALO_PX: u32 = 1;

pub const WARNING_INK: [u8; 3] = [0xff, 0xb8, 0x2e];

/// The ink of something yellow: the finished check's gold in the pixel style, which has only
/// that one, `normal` in the normal style.
pub fn gold_ink(normal: [u8; 3]) -> [u8; 3] {
    match crate::text::pixel() {
        true => CHECK_INK,
        false => normal,
    }
}

pub fn haloed(cov: &[u8], cw: u32, ch: u32, colour: [u8; 3]) -> CartFace {
    haloed_with(cov, cw, ch, |_, _| colour)
}

pub fn haloed_with(
    cov: &[u8],
    cw: u32,
    ch: u32,
    colour_at: impl Fn(isize, isize) -> [u8; 3],
) -> CartFace {
    let pad = HALO_PX as usize;
    let (cw, ch) = (cw as usize, ch as usize);
    let (w, h) = (cw + 2 * pad, ch + 2 * pad);
    let at = |x: isize, y: isize| -> u8 {
        if x < 0 || y < 0 || x >= cw as isize || y >= ch as isize {
            0
        } else {
            cov[y as usize * cw + x as usize]
        }
    };

    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (gx, gy) = (x as isize - pad as isize, y as isize - pad as isize);
            let ink = at(gx, gy);
            let mut halo = 0u8;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    halo = halo.max(at(gx + dx, gy + dy));
                }
            }
            if ink > 0 {
                let colour = colour_at(gx, gy);
                let a = ink as u32;
                let inv = 255 - a;
                let mix = |c: u8, s: u8| ((c as u32 * a + s as u32 * inv) / 255) as u8;
                rgba.extend_from_slice(&[
                    mix(colour[0], HALO[0]),
                    mix(colour[1], HALO[1]),
                    mix(colour[2], HALO[2]),
                    ink.max(halo),
                ]);
            } else {
                rgba.extend_from_slice(&[HALO[0], HALO[1], HALO[2], halo]);
            }
        }
    }
    CartFace {
        rgba,
        w: w as u32,
        h: h as u32,
    }
}

pub fn icon_face(icon: Icon, px: f32, colour: [u8; 3]) -> CartFace {
    let Some(r) = raster(icon, px) else {
        return CartFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    haloed(&r.cov, r.w, r.h, colour)
}

/// The charging bolt beside the battery, in the pixel style exactly the size it is drawn at.
pub fn bolt_face(colour: [u8; 3]) -> CartFace {
    if !text::pixel() {
        return icon_face(Icon::Charging, crate::BOLT_PX, colour);
    }
    let (w, h) = (crate::battery::BOLT_W as u32, crate::battery::BOLT_H as u32);
    let cov = pixel_icon::coverage(pixel_icon::icon(Icon::Charging), w, h);
    let rgba = cov.iter().flat_map(|a| [colour[0], colour[1], colour[2], *a]).collect();
    CartFace { rgba, w, h }
}

pub fn icon_box(px: f32) -> (u32, u32) {
    match raster(Icon::Volume, px) {
        Some(r) => (r.w + 2 * HALO_PX, r.h + 2 * HALO_PX),
        None => (0, 0),
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Badge {
    Link,
    LinkBroken,
}

impl Badge {
    pub fn glyph(self) -> char {
        match self {
            Badge::Link => '\u{f0339}',
            Badge::LinkBroken => '\u{f033a}',
        }
    }
}

const HEART: [&str; 8] = [
    ".##...##.",
    "####.####",
    "#########",
    "#########",
    ".#######.",
    "..#####..",
    "...###...",
    "....#....",
];

/// The check of a finished game, in pixels: two strokes, three wide.
const CHECK: [&str; 9] = [
    "..........###",
    ".........####",
    "........####.",
    ".......####..",
    "###...####...",
    "####.####....",
    ".#######.....",
    "..#####......",
    "...###.......",
];
/// Gold of the finished check, shared by everything else drawn in that gold.
pub const CHECK_INK: [u8; 3] = [0xff, 0xd2, 0x3f];
pub(crate) const CHECK_LIGHT: [u8; 3] = [0xff, 0xf0, 0x9a];
/// Darker gold along the lower edge of the finished check.
pub const CHECK_SHADE: [u8; 3] = [0xd8, 0x96, 0x00];
/// The dark rim round the check, and round everything else drawn in its gold.
pub(crate) const CHECK_RIM: [u8; 3] = [0x2b, 0x1d, 0x00];

/// The check's gold for one cell of a shape, by whether the shape goes on above and below it:
/// light on the shape's top row, shade on its bottom row. The one gold of the finished check,
/// the trophy counter and the Finished shelf's emblem.
pub(crate) fn check_gold(inked_above: bool, inked_below: bool) -> [u8; 3] {
    match (inked_above, inked_below) {
        (false, _) => CHECK_LIGHT,
        (_, false) => CHECK_SHADE,
        _ => CHECK_INK,
    }
}

/// Repaints pixel art drawn on a grid of `cell`-pixel squares (bright ink in a dark rim, as the
/// Finished shelf's emblem) in the check's gold: each inked cell by [`check_gold`], every other
/// opaque pixel in [`CHECK_RIM`].
pub(crate) fn gild(rgba: &mut [u8], w: u32, h: u32, cell: u32) {
    let at = |x: u32, y: u32| ((y * w + x) * 4) as usize;
    let inked = |cx: i64, cy: i64| {
        let (x, y) = (cx * cell as i64, cy * cell as i64);
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            return false;
        }
        let p = &rgba[at(x as u32, y as u32)..][..4];
        p[3] >= 128 && p[..3].iter().any(|c| *c >= 0x40)
    };
    let tone: Vec<Option<[u8; 3]>> = (0..w * h)
        .map(|i| {
            let (cx, cy) = (((i % w) / cell) as i64, ((i / w) / cell) as i64);
            if rgba[i as usize * 4 + 3] < 128 {
                None
            } else if inked(cx, cy) {
                Some(check_gold(inked(cx, cy - 1), inked(cx, cy + 1)))
            } else {
                Some(CHECK_RIM)
            }
        })
        .collect();
    for (i, c) in tone.into_iter().enumerate() {
        if let Some(c) = c {
            rgba[i * 4..i * 4 + 3].copy_from_slice(&c);
        }
    }
}

/// A yellow pixel-art check with a dark rim and a drop shadow, for a game marked finished.
pub fn check_face(scale: u32) -> CartFace {
    let (gw, gh) = (CHECK[0].len() as i32, CHECK.len() as i32);
    let ink = |x: i32, y: i32| {
        (0..gw).contains(&x)
            && (0..gh).contains(&y)
            && CHECK[y as usize].as_bytes()[x as usize] == b'#'
    };
    let rim = |x: i32, y: i32| {
        !ink(x, y) && (-1..=1).any(|dy| (-1..=1).any(|dx| ink(x + dx, y + dy)))
    };
    // One grid cell of rim all round, one more below and right for the shadow.
    let (cols, rows) = (gw + 3, gh + 3);
    let (w, h) = (cols as u32 * scale, rows as u32 * scale);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let (x, y) = ((px / scale) as i32 - 1, (py / scale) as i32 - 1);
            let c = if ink(x, y) {
                let colour = check_gold(ink(x, y - 1), ink(x, y + 1));
                [colour[0], colour[1], colour[2], 255]
            } else if rim(x, y) {
                [CHECK_RIM[0], CHECK_RIM[1], CHECK_RIM[2], 255]
            } else if rim(x - 1, y - 1) || ink(x - 1, y - 1) {
                [0, 0, 0, 110]
            } else {
                continue;
            };
            let o = ((py * w + px) * 4) as usize;
            rgba[o..o + 4].copy_from_slice(&c);
        }
    }
    CartFace { rgba, w, h }
}

pub fn heart_face(scale: u32, colour: [u8; 3]) -> CartFace {
    let (gw, gh) = (HEART[0].len() as i32, HEART.len() as i32);
    let ink = |x: i32, y: i32| {
        (0..gw).contains(&x)
            && (0..gh).contains(&y)
            && HEART[y as usize].as_bytes()[x as usize] == b'#'
    };
    let (w, h) = ((gw + 2) as u32 * scale, (gh + 2) as u32 * scale);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let (x, y) = ((px / scale) as i32 - 1, (py / scale) as i32 - 1);
            let rim = [(0, -1), (0, 1), (-1, 0), (1, 0)]
                .iter()
                .any(|(dx, dy)| ink(x + dx, y + dy));
            let c = match (ink(x, y), rim) {
                (true, _) => [colour[0], colour[1], colour[2], 255],
                (false, true) => [HALO[0], HALO[1], HALO[2], 255],
                _ => continue,
            };
            let o = ((py * w + px) * 4) as usize;
            rgba[o..o + 4].copy_from_slice(&c);
        }
    }
    CartFace { rgba, w, h }
}

pub fn badge_face(badge: Badge, px: f32, colour: [u8; 3]) -> CartFace {
    let Some(font) = symbols_font() else {
        return CartFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let f = frame(font, px);
    if text::pixel() {
        let cov = pixel_icon::coverage(pixel_icon::badge(badge), f.w, f.h);
        return haloed(&cov, f.w, f.h, colour);
    }
    let (m, cov) = font.rasterize(badge.glyph(), px);
    let x0 = m.xmin - f.left;
    let y0 = f.top - (m.ymin + m.height as i32);
    let mut out = vec![0u8; (f.w * f.h) as usize];
    for gy in 0..m.height {
        for gx in 0..m.width {
            let (dx, dy) = (x0 + gx as i32, y0 + gy as i32);
            if dx < 0 || dy < 0 || dx >= f.w as i32 || dy >= f.h as i32 {
                continue;
            }
            out[(dy as u32 * f.w + dx as u32) as usize] = cov[gy * m.width + gx];
        }
    }
    haloed(&out, f.w, f.h, colour)
}

struct Raster {
    cov: Vec<u8>,
    w: u32,
    h: u32,
}

type Cache = Mutex<HashMap<(Icon, u32, bool), Arc<Raster>>>;

pub(crate) fn icon_coverage(icon: Icon, px: f32) -> Option<(Vec<u8>, u32, u32)> {
    raster(icon, px).map(|r| (r.cov.clone(), r.w, r.h))
}

fn raster(icon: Icon, px: f32) -> Option<Arc<Raster>> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    let key = (icon, px.to_bits(), text::pixel());
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = cache.get(&key) {
        return Some(r.clone());
    }
    let r = Arc::new(rasterise(icon, px)?);
    cache.insert(key, r.clone());
    Some(r)
}

fn rasterise(icon: Icon, px: f32) -> Option<Raster> {
    let font = symbols_font()?;
    let f = frame(font, px);
    if text::pixel() {
        return Some(Raster {
            cov: pixel_icon::coverage(pixel_icon::icon(icon), f.w, f.h),
            w: f.w,
            h: f.h,
        });
    }
    let (m, cov) = font.rasterize(icon.glyph(), px);
    let x0 = m.xmin - f.left;
    let y0 = f.top - (m.ymin + m.height as i32);

    let mut out = vec![0u8; (f.w * f.h) as usize];
    for gy in 0..m.height {
        for gx in 0..m.width {
            let (dx, dy) = ((x0 + gx as i32) as u32, (y0 + gy as i32) as u32);
            out[(dy * f.w + dx) as usize] = cov[gy * m.width + gx];
        }
    }
    Some(Raster {
        cov: out,
        w: f.w,
        h: f.h,
    })
}

struct Frame {
    w: u32,
    h: u32,
    left: i32,
    top: i32,
}

fn frame(font: &Font, px: f32) -> Frame {
    let (mut left, mut right, mut top, mut bottom) = (i32::MAX, i32::MIN, i32::MIN, i32::MAX);
    for icon in Icon::ALL {
        let m = font.metrics(icon.glyph(), px);
        left = left.min(m.xmin);
        right = right.max((m.xmin + m.width as i32).max(m.advance_width.ceil() as i32));
        top = top.max(m.ymin + m.height as i32);
        bottom = bottom.min(m.ymin);
    }
    let (w, h) = ((right - left).max(1) as u32, (top - bottom).max(1) as u32);
    // An even box is centred on whole pixels: half a pixel off, every edge would soften.
    let even = |v: u32| if text::pixel() { v.next_multiple_of(2) } else { v };
    Frame {
        w: even(w),
        h: even(h),
        left,
        top,
    }
}

pub fn warm_fonts() {
    let _ = symbols_font();
    let _ = crate::text::label_font();
}

pub(crate) fn symbols_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| Font::from_bytes(SYMBOLS_TTF, FontSettings::default()).ok())
        .as_ref()
}
