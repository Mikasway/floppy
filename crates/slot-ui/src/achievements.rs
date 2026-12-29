//! RetroAchievements in the menus' pixel art: the shelf's trophy counter with the selected game's
//! count, the achievements sheet a game's menu opens, and the popup an unlock brings up. Every
//! piece is drawn on whole pixels at HUD_SCALE, in the menus' grey, highlight, shadow and gold.

use crate::draw::{Canvas, Draw, TexId};
use crate::icon::{check_gold, CHECK_LIGHT, CHECK_RIM};
use crate::message_frame::{draw_message_frame, FRAME_BORDER};
use crate::list_parts::{draw_row_label, draw_row_value, ink_w};
use crate::network_menu::{net_row_top, net_window};
use crate::readable;
use crate::lettering::{self, Size};
use crate::plate::{old_word, title_word, UndoFace, HUD_SCALE};
use crate::power_menu::MENU_H;
use crate::quick_menu::{
    draw_menu_ground, MenuGround, POINTER_BLEED, POINTER_GAP, QUICK_EDGE, QUICK_LABEL_X,
    SCROLL_INSET, SCROLL_W, TYPE_DROP,
};
use crate::series_header::{frame, GROUND_H, HEADER_H};
use crate::slot_chrome::MOUTH_H;
use crate::text;

pub const PLATE_GREY: [u8; 3] = [168, 170, 170];
pub const PLATE_LIGHT: [u8; 3] = [201, 204, 204];
pub const PLATE_SHADOW: [u8; 3] = [113, 118, 121];
pub const GOLD: [u8; 3] = [191, 155, 98];
const GOLD_DARK: [u8; 3] = [122, 92, 50];
const GOLD_SHINE: [u8; 3] = [238, 210, 152];
const SPARK: [u8; 3] = [255, 250, 232];
pub const PLATE_INK: [u8; 3] = [54, 58, 58];
const LOCK_INK: [u8; 3] = [0x9a, 0x9a, 0xa4];

/// A face uploaded: its texture and size.
pub type Face = (TexId, u32, u32);

/// How many frames the sparkle around a newly completed game's trophy plays.
pub const SPARKLE_FRAMES: u32 = 12;
/// The trophy counter's gap to the screen's right edge, the unlock popup's to the top edge
/// once down, and the least gap above the achievements sheet's header.
pub const TROPHY_EDGE: f32 = 10.0;
/// A badge's size in the sheet and the popup.
pub const BADGE_PX: u32 = 32;
const GAME_SCRIM: f32 = 0.8;
const DESCRIPTION_GAP: f32 = 8.0;

/// Pixel art in art units, each drawn as a HUD_SCALE square.
struct Art {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl Art {
    fn new(w: u32, h: u32) -> Art {
        Art {
            w,
            h,
            rgba: vec![0; (w * h * 4 * HUD_SCALE * HUD_SCALE) as usize],
        }
    }

    fn set(&mut self, x: i32, y: i32, ink: [u8; 3]) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h {
            return;
        }
        let stride = self.w * HUD_SCALE;
        for dy in 0..HUD_SCALE {
            for dx in 0..HUD_SCALE {
                let px = x as u32 * HUD_SCALE + dx;
                let py = y as u32 * HUD_SCALE + dy;
                let at = ((py * stride + px) * 4) as usize;
                self.rgba[at..at + 3].copy_from_slice(&ink);
                self.rgba[at + 3] = 255;
            }
        }
    }

    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, ink: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, ink);
            }
        }
    }

    /// Lays a face already at HUD scale (or any RGBA) at art unit (x, y), opaque pixels only.
    fn stamp(&mut self, face: &UndoFace, x: i32, y: i32) {
        let stride = self.w * HUD_SCALE;
        let (ox, oy) = (x * HUD_SCALE as i32, y * HUD_SCALE as i32);
        for fy in 0..face.h as i32 {
            for fx in 0..face.w as i32 {
                let (px, py) = (ox + fx, oy + fy);
                if px < 0 || py < 0 || px as u32 >= stride || py as u32 >= self.h * HUD_SCALE {
                    continue;
                }
                let from = ((fy as u32 * face.w + fx as u32) * 4) as usize;
                if face.rgba[from + 3] < 128 {
                    continue;
                }
                let to = ((py as u32 * stride + px as u32) * 4) as usize;
                self.rgba[to..to + 4].copy_from_slice(&face.rgba[from..from + 4]);
                self.rgba[to + 3] = 255;
            }
        }
    }

    fn face(self) -> UndoFace {
        UndoFace {
            w: self.w * HUD_SCALE,
            h: self.h * HUD_SCALE,
            rgba: self.rgba,
        }
    }
}

/// How the trophy looks: an outline before the first unlock, gold once some are unlocked, gold
/// with its shine and a star once every one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrophyLook {
    Outline,
    Gold,
    Full,
}

impl TrophyLook {
    pub fn of(unlocked: u32, total: u32) -> TrophyLook {
        match unlocked {
            0 => TrophyLook::Outline,
            n if n >= total => TrophyLook::Full,
            _ => TrophyLook::Gold,
        }
    }
}

const TROPHY: [&str; 12] = [
    "..OOOOOOOOO..",
    "OOOLLGGGGGOOO",
    "O.OLGGGGGGO.O",
    "O.OLGGGGGGO.O",
    ".OOLGGGGGGOO.",
    "...OLGGGGO...",
    "....OGGGO....",
    ".....OGO.....",
    ".....OGO.....",
    "....OOOOO....",
    "...OGGGGGO...",
    "...OOOOOOO...",
];
pub const TROPHY_W: u32 = 13;
pub const TROPHY_H: u32 = 12;

/// The cells of `rows` that `hit`, in the gold of a finished game's check and its shades, its
/// rim one art unit all round.
fn gild(art: &mut Art, x: i32, y: i32, rows: &[&str], hit: impl Fn(u8) -> bool) {
    let inked = |cx: i32, cy: i32| {
        let row = usize::try_from(cy).ok().and_then(|cy| rows.get(cy));
        let cell = usize::try_from(cx).ok().and_then(|cx| row?.as_bytes().get(cx));
        cell.is_some_and(|c| hit(*c))
    };
    let across = rows.first().map_or(0, |r| r.len()) as i32;
    for cy in -1..=rows.len() as i32 {
        for cx in -1..=across {
            let ink = if inked(cx, cy) {
                check_gold(inked(cx, cy - 1), inked(cx, cy + 1))
            } else if (-1..=1).any(|dy| (-1..=1).any(|dx| inked(cx + dx, cy + dy))) {
                CHECK_RIM
            } else {
                continue;
            };
            art.set(x + cx, y + cy, ink);
        }
    }
}

/// The star on the cup of a game with every achievement unlocked, its middle at (x, y).
fn draw_star(art: &mut Art, x: i32, y: i32, ink: [u8; 3]) {
    for (dx, dy) in [(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1)] {
        art.set(x + dx, y + dy, ink);
    }
}

/// In the pixel style the trophy is the shelf counter's, rim and all: hollow before the first
/// unlock, a star on the cup once every one is.
fn draw_trophy(art: &mut Art, x: i32, y: i32, look: TrophyLook) {
    if text::pixel() {
        let hollow = look == TrophyLook::Outline;
        gild(art, x, y, &TROPHY, |c| c == b'O' || c != b'.' && !hollow);
        if look == TrophyLook::Full {
            draw_star(art, x + 6, y + 3, SPARK);
        }
        return;
    }
    for (row, line) in TROPHY.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            let ink = match (c, look) {
                (b'O', TrophyLook::Outline) => GOLD,
                (b'O', _) => GOLD_DARK,
                (b'G', TrophyLook::Outline) | (b'L', TrophyLook::Outline) => continue,
                (b'G', _) => GOLD,
                (b'L', TrophyLook::Full) => GOLD_SHINE,
                (b'L', _) => GOLD,
                _ => continue,
            };
            art.set(x + col as i32, y + row as i32, ink);
        }
    }
    if look == TrophyLook::Full {
        draw_star(art, x + 6, y + 3, SPARK);
    }
}

/// One sparkle at art unit (x, y), `phase` 0..4: a dot, a cross, a big cross, a cross, a dot.
fn draw_sparkle(art: &mut Art, x: i32, y: i32, phase: u32) {
    let arm = match phase {
        0 | 4 => 0,
        1 | 3 => 1,
        2 => 2,
        _ => return,
    };
    let shine = if text::pixel() { CHECK_LIGHT } else { GOLD_SHINE };
    art.set(x, y, SPARK);
    for d in 1..=arm {
        for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
            art.set(x + dx, y + dy, if d == 2 { shine } else { SPARK });
        }
    }
}

/// A plate in the menus' grey with a light top-left edge, a shadow bottom-right edge and
/// clipped corners, `w` by `h` art units at (x, y).
fn draw_plate(art: &mut Art, x: i32, y: i32, w: i32, h: i32) {
    art.fill(x + 1, y + 1, w - 2, h - 2, PLATE_GREY);
    art.fill(x + 1, y, w - 2, 1, PLATE_LIGHT);
    art.fill(x, y + 1, 1, h - 2, PLATE_LIGHT);
    art.fill(x + 1, y + h - 1, w - 2, 1, PLATE_SHADOW);
    art.fill(x + w - 1, y + 1, 1, h - 2, PLATE_SHADOW);
}

/// Around the trophy, in art units, where its sparkle can reach.
const SPARKLE_ROOM: i32 = 3;
/// The counter's insides, across: from the frame's outer edge to the trophy's rim, from the
/// rim to the count's ink, and from the count's ink to the frame's outer edge (its shadow in it).
const COUNTER_LEAD: u32 = 12;
const COUNTER_GAP: u32 = 6;
const COUNTER_TAIL: u32 = 16;
const PIXEL_COUNTER_TAIL: u32 = 12;
/// On either side of the slash in the pixel style: close, as every pixel the counter takes is
/// taken twice from the series header beside it.
const SLASH_GAP: u32 = 4;
/// The count in white over its black shadow, down and right of it, as the series header's name.
const COUNT_INK: [u8; 3] = [0xff, 0xff, 0xff];
const COUNT_SHADOW: i32 = 2;

/// The trophy in the gold of a finished game's check, its rim one art unit all round, and the
/// burst a newly completed game plays once (`sparkle`, a frame below SPARKLE_FRAMES) around it:
/// SPARKLE_ROOM art units of margin, the trophy at (SPARKLE_ROOM, SPARKLE_ROOM).
fn gold_trophy(sparkle: Option<u32>) -> UndoFace {
    let (m, tw, th) = (SPARKLE_ROOM, TROPHY_W as i32, TROPHY_H as i32);
    let mut art = Art::new((tw + 2 * m) as u32, (th + 2 * m) as u32);
    gild(&mut art, m, m, &TROPHY, |c| c != b'.');
    if let Some(frame) = sparkle.filter(|f| *f < SPARKLE_FRAMES) {
        let spots = [
            (m - 2, m - 1, 0),
            (m + tw + 1, m + 1, 3),
            (m + 6, m - 3, 6),
            (m - 1, m + th - 2, 8),
            (m + tw, m + th - 1, 5),
        ];
        for (x, y, start) in spots {
            if let Some(phase) = frame.checked_sub(start).filter(|p| *p <= 4) {
                draw_sparkle(&mut art, x, y, phase);
            }
        }
    }
    art.face()
}

/// Where `face` has ink: its first column and width, its first row and height.
fn ink_box(face: &UndoFace) -> (i32, u32, i32, u32) {
    let opaque = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4 + 3) as usize] >= 128;
    let cols: Vec<u32> = (0..face.w)
        .filter(|x| (0..face.h).any(|y| opaque(*x, y)))
        .collect();
    let rows: Vec<u32> = (0..face.h)
        .filter(|y| (0..face.w).any(|x| opaque(x, *y)))
        .collect();
    match (cols.first(), cols.last(), rows.first(), rows.last()) {
        (Some(l), Some(r), Some(t), Some(b)) => (*l as i32, r - l + 1, *t as i32, b - t + 1),
        _ => (0, 0, 0, 0),
    }
}

/// `src`'s opaque pixels onto `dst` (`w` wide) at (x, y), only inside `clip` (x0, y0, x1, y1).
fn lay(dst: &mut [u8], w: u32, src: &UndoFace, (x, y): (i32, i32), clip: [i32; 4]) {
    for sy in 0..src.h as i32 {
        for sx in 0..src.w as i32 {
            let (dx, dy) = (x + sx, y + sy);
            let from = ((sy as u32 * src.w + sx as u32) * 4) as usize;
            if dx < clip[0]
                || dy < clip[1]
                || dx >= clip[2]
                || dy >= clip[3]
                || src.rgba[from + 3] < 128
            {
                continue;
            }
            let to = ((dy as u32 * w + dx as u32) * 4) as usize;
            dst[to..to + 3].copy_from_slice(&src.rgba[from..from + 3]);
            dst[to + 3] = 255;
        }
    }
}

/// The shelf's trophy counter: the series header's frame hanging from the top edge, the trophy
/// in the finished check's gold and `unlocked / total` in white, both in the middle of the
/// ground. `sparkle` is the frame (below SPARKLE_FRAMES) of the burst a newly completed game
/// plays once.
pub fn trophy_plate_face(unlocked: u32, total: u32, sparkle: Option<u32>) -> UndoFace {
    let count = Count::of(unlocked, total);
    let rimmed = |cells: u32| (cells + 2) * HUD_SCALE;
    let (trophy_w, trophy_h) = (rimmed(TROPHY_W), rimmed(TROPHY_H));
    let (w, h) = (
        COUNTER_LEAD + trophy_w + COUNTER_GAP + count.ink_w() + count.tail(),
        HEADER_H,
    );
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    frame(&mut rgba, w, h);
    // The ground: inside the frame's sides, above its bottom layers.
    let side = (HEADER_H - GROUND_H) as i32;
    let ground = [side, 0, w as i32 - side, GROUND_H as i32];
    let rim_at = (SPARKLE_ROOM - 1) * HUD_SCALE as i32;
    let trophy_y = (count.middle() - trophy_h / 2) as i32;
    lay(
        &mut rgba,
        w,
        &gold_trophy(sparkle),
        (COUNTER_LEAD as i32 - rim_at, trophy_y - rim_at),
        ground,
    );
    let x = (COUNTER_LEAD + trophy_w + COUNTER_GAP) as i32;
    count.lay(&mut rgba, w, x, ground);
    UndoFace { rgba, w, h }
}

/// The counter's count, white over its black shadow.
enum Count {
    /// The titles' letters, on the row the series header's name stands on: the two numbers
    /// and the slash between them.
    Lettered([text::Layout; 3], Size),
    /// The normal style's: the word and its shadow.
    Plain(UndoFace, UndoFace),
}

impl Count {
    fn of(unlocked: u32, total: u32) -> Count {
        if text::pixel() {
            let size = Size::T3X2;
            let parts = [unlocked.to_string(), "/".into(), total.to_string()];
            let laid = |s: String| lettering::fit_verbatim_at(&s, f32::INFINITY, size);
            return Count::Lettered(parts.map(laid), size);
        }
        let count = format!("{unlocked} / {total}");
        Count::Plain(old_word(&count, COUNT_INK), old_word(&count, [0, 0, 0]))
    }

    /// The pieces' starts, from the first one's, and where the last one's shadow ends.
    fn starts(parts: &[text::Layout; 3], size: Size) -> ([u32; 3], u32) {
        let mut end = 0;
        let starts = std::array::from_fn(|i| {
            let start = if i == 0 { 0 } else { end + SLASH_GAP };
            let line = parts[i].lines.first().map_or("", String::as_str);
            end = start + lettering::pen_px(size, line);
            start
        });
        (starts, end + size.scale)
    }

    fn ink_w(&self) -> u32 {
        match self {
            Count::Lettered(parts, size) => Self::starts(parts, *size).1,
            Count::Plain(white, _) => ink_box(white).1,
        }
    }

    /// From the count's ink to the frame's outer edge.
    fn tail(&self) -> u32 {
        match self {
            Count::Lettered(..) => PIXEL_COUNTER_TAIL,
            Count::Plain(..) => COUNTER_TAIL,
        }
    }

    /// The row the digits' middle is on, the trophy's too.
    fn middle(&self) -> u32 {
        match self {
            Count::Lettered(_, size) => lettering::cap_centre(*size, GROUND_H) as u32,
            Count::Plain(..) => GROUND_H / 2,
        }
    }

    /// The count, its ink from `x`, only inside `ground` (x0, y0, x1, y1).
    fn lay(&self, dst: &mut [u8], w: u32, x: i32, ground: [i32; 4]) {
        let (white, shadow) = match self {
            Count::Lettered(parts, size) => {
                for (part, at) in parts.iter().zip(Self::starts(parts, *size).0) {
                    let left = Some(x as f32 + at as f32);
                    lettering::draw(dst, w, GROUND_H, part, *size, COUNT_INK, left);
                }
                return;
            }
            Count::Plain(white, shadow) => (white, shadow),
        };
        let (ink_x, _, ink_y, _) = ink_box(white);
        // Placed by a digit's ink, as the header's name by a capital's: the slash reaches lower.
        let digit_h = ink_box(&old_word("0", COUNT_INK)).3;
        let (x, y) = (x - ink_x, (GROUND_H - digit_h) as i32 / 2 - ink_y);
        lay(dst, w, shadow, (x + COUNT_SHADOW, y + COUNT_SHADOW), ground);
        lay(dst, w, white, (x, y), ground);
    }
}

/// The counter at the top right, hanging from the top edge as the series header does.
pub fn trophy_plate_rect(canvas: Canvas, face: Face) -> [f32; 4] {
    let (w, h) = (face.1 as f32, face.2 as f32);
    [(canvas.w - TROPHY_EDGE - w).round(), 0.0, w, h]
}

/// Whether the counter `plate` stays clear of the series header `header` (none: always): it
/// is hidden rather than drawn over the header.
pub fn trophy_plate_clear_of(canvas: Canvas, plate: Face, header: Option<Face>) -> bool {
    header.is_none_or(|(_, w, h)| {
        let [hx, _, hw, _] = crate::series_header::series_header_rect(canvas, w, h);
        hx + hw <= trophy_plate_rect(canvas, plate)[0]
    })
}

pub fn draw_trophy_plate(canvas: Canvas, face: Option<Face>, out: &mut Vec<Draw>) {
    let Some(face) = face else {
        return;
    };
    let [x, y, w, h] = trophy_plate_rect(canvas, face);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex: face.0,
        alpha: 1.0,
    });
}

/// A badge `size` pixels square: the server's image averaged down, greyed and darkened when
/// the achievement is still locked.
pub fn achievement_badge_face(rgba: &[u8], w: u32, h: u32, locked: bool, size: u32) -> UndoFace {
    let mut out = vec![0u8; (size * size * 4) as usize];
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return UndoFace {
            rgba: out,
            w: size,
            h: size,
        };
    }
    for y in 0..size {
        for x in 0..size {
            let (x0, x1) = (x * w / size, ((x + 1) * w / size).max(x * w / size + 1));
            let (y0, y1) = (y * h / size, ((y + 1) * h / size).max(y * h / size + 1));
            let mut sum = [0u32; 4];
            let mut n = 0;
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let at = ((sy * w + sx) * 4) as usize;
                    for (s, v) in sum.iter_mut().zip(&rgba[at..at + 4]) {
                        *s += u32::from(*v);
                    }
                    n += 1;
                }
            }
            let mut px = sum.map(|s| (s / n.max(1)) as u8);
            if locked {
                let grey =
                    (u32::from(px[0]) * 30 + u32::from(px[1]) * 59 + u32::from(px[2]) * 11) / 100;
                let dim = (grey * 55 / 100) as u8;
                px = [dim, dim, dim, px[3]];
            }
            let at = ((y * size + x) * 4) as usize;
            out[at..at + 4].copy_from_slice(&px);
        }
    }
    UndoFace {
        rgba: out,
        w: size,
        h: size,
    }
}

/// The trophy alone as a badge, for a game or achievement without a cached image.
pub fn trophy_badge_face(look: TrophyLook) -> UndoFace {
    let side = BADGE_PX / HUD_SCALE;
    let mut art = Art::new(side, side);
    draw_trophy(
        &mut art,
        (side as i32 - TROPHY_W as i32) / 2,
        (side as i32 - TROPHY_H as i32) / 2,
        look,
    );
    art.face()
}

const CHECK: [&str; 7] = [
    "......OO", ".....OGO", "O...OGO.", "OO.OGO..", "OGOGO...", ".OGO....", "..O.....",
];
const PADLOCK: [&str; 8] = [
    "..XXXX..", ".X....X.", ".X....X.", "XXXXXXXX", "XXX..XXX", "XXXX.XXX", "XXXXXXXX", "XXXXXXXX",
];

/// The sheet's marks: a gold check for an unlocked achievement, a padlock for a locked one.
/// In the pixel style the check has the finished check's rim, and the padlock the same room
/// around it, so both stand on one column.
pub fn sheet_mark_face(unlocked: bool) -> UndoFace {
    if !unlocked {
        return padlock_face(LOCK_INK);
    }
    if text::pixel() {
        let mut art = Art::new(10, CHECK.len() as u32 + 2);
        gild(&mut art, 1, 1, &CHECK, |c| c != b'.');
        return art.face();
    }
    let mut art = Art::new(8, CHECK.len() as u32);
    for (y, line) in CHECK.iter().enumerate() {
        for (x, c) in line.bytes().enumerate() {
            let ink = match c {
                b'O' => GOLD_DARK,
                b'G' => GOLD,
                _ => continue,
            };
            art.set(x as i32, y as i32, ink);
        }
    }
    art.face()
}

/// A padlock in one ink, with the room of the pixel check's rim around it in that style.
pub(crate) fn padlock_face(ink: [u8; 3]) -> UndoFace {
    let rim = u32::from(text::pixel());
    let mut art = Art::new(8 + 2 * rim, PADLOCK.len() as u32 + 2 * rim);
    stencil(&mut art, rim as i32, rim as i32, &PADLOCK, ink);
    art.face()
}

/// `rows`' cells that are not dots, in one ink.
fn stencil(art: &mut Art, x: i32, y: i32, rows: &[&str], ink: [u8; 3]) {
    for (cy, line) in rows.iter().enumerate() {
        for (cx, _) in line.bytes().enumerate().filter(|(_, c)| *c != b'.') {
            art.set(x + cx as i32, y + cy as i32, ink);
        }
    }
}

/// The pixel style's heading: eight rows for an accent and the free row under it, the 20 of
/// the capitals, and four for the trophy's foot and its rim.
const PIXEL_HEADING_H: u32 = 32;
/// Between the trophy's rim and the word, in art units.
const PIXEL_HEADING_GAP: i32 = 4;
/// Between the word and the count, wider than the count's own spaces.
const PIXEL_COUNT_GAP: i32 = 10;

/// The sheet's heading: the trophy, the word and the count, in the menus' white.
pub fn sheet_header_face(word: &str, unlocked: u32, total: u32) -> UndoFace {
    let count = format!("{unlocked} / {total}");
    if text::pixel() {
        return pixel_heading(word, &count, TrophyLook::of(unlocked, total));
    }
    let text = old_word(&format!("{word}  {count}"), crate::power_menu::MENU_INK);
    let text_w = (text.w / HUD_SCALE) as i32;
    let rows = (text.h / HUD_SCALE) as i32;
    let mut art = Art::new(
        (TROPHY_W as i32 + 4 + text_w) as u32,
        rows.max(TROPHY_H as i32) as u32,
    );
    draw_trophy(
        &mut art,
        0,
        (rows - TROPHY_H as i32).max(0) / 2,
        TrophyLook::of(unlocked, total),
    );
    art.stamp(&text, TROPHY_W as i32 + 4, 0);
    art.face()
}

/// The heading in the pixel style: the titles' letters, the trophy in the middle of their
/// capitals.
fn pixel_heading(word: &str, count: &str, look: TrophyLook) -> UndoFace {
    let [word, count] =
        [word, count].map(|text| title_word(text, crate::power_menu::MENU_INK, PIXEL_HEADING_H));
    let unit = HUD_SCALE as i32;
    let word_x = TROPHY_W as i32 + 2 + PIXEL_HEADING_GAP;
    let count_x = word_x + word.w as i32 / unit + PIXEL_COUNT_GAP;
    let mut art = Art::new(
        count_x as u32 + count.w / HUD_SCALE,
        PIXEL_HEADING_H / HUD_SCALE,
    );
    let middle = lettering::cap_centre(Size::T3X2, PIXEL_HEADING_H) as i32 / unit;
    draw_trophy(&mut art, 1, middle - TROPHY_H as i32 / 2, look);
    art.stamp(&word, word_x, 0);
    art.stamp(&count, count_x, 0);
    art.face()
}

/// The popup an unlock brings up: the badge, the achievement's name at HUD size and its
/// points under it, on the shelf plate's grey. `badge` is BADGE_PX square.
pub fn unlock_popup_face(badge: &UndoFace, title: &str, detail: &str, max_w: u32) -> UndoFace {
    let unit = HUD_SCALE as i32;
    let fixed = 1 + 3 + (BADGE_PX as i32 / unit) + 4 + 3 + 1;
    let room = (max_w as i32 / unit - fixed).max(8) as u32 * HUD_SCALE;
    // In the pixel style the words are read on the messages' dark frame, drawn under the face.
    let framed = crate::text::pixel();
    let (ink, faint) = match framed {
        true => (crate::hud::HUD_INK, LOCK_INK),
        false => (PLATE_INK, PLATE_SHADOW),
    };
    let title = fitted(title, ink, room, old_word);
    let detail = fitted(detail, faint, room, small_word);
    let text_w = (title.w.max(detail.w) / HUD_SCALE) as i32;
    let text_h = (title.h + detail.h) as i32 / unit;
    let inner = text_h.max(BADGE_PX as i32 / unit);
    let w = fixed + text_w;
    let h = 1 + 2 + inner + 2 + 1;
    let mut art = Art::new(w as u32, h as u32);
    if !framed {
        draw_plate(&mut art, 0, 0, w, h);
    }
    let badge_y = 3 + (inner - BADGE_PX as i32 / unit) / 2;
    art.stamp(badge, 4, badge_y);
    let tx = 4 + BADGE_PX as i32 / unit + 4;
    let ty = 3 + (inner - text_h) / 2;
    art.stamp(&title, tx, ty);
    art.stamp(&detail, tx, ty + title.h as i32 / unit);
    art.face()
}

/// The pixel font at its own size (one art unit per pixel doubled is too big for a detail).
fn small_word(text: &str, ink: [u8; 3]) -> UndoFace {
    let big = old_word(text, ink);
    // Halve the HUD face: every glyph pixel was a HUD_SCALE square.
    let (w, h) = (big.w / HUD_SCALE, big.h / HUD_SCALE);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let from = (((y * HUD_SCALE) * big.w + x * HUD_SCALE) * 4) as usize;
            let to = ((y * w + x) * 4) as usize;
            rgba[to..to + 4].copy_from_slice(&big.rgba[from..from + 4]);
        }
    }
    // Back to HUD scale so the art stays on whole units: one font pixel per unit of 2x2 would be
    // the big face again, so keep it at one screen pixel per font pixel, padded to even sizes.
    let (ew, eh) = (w + w % 2, h + h % 2);
    let mut even = vec![0u8; (ew * eh * 4) as usize];
    for y in 0..h {
        let (from, to) = (((y * w) * 4) as usize, ((y * ew) * 4) as usize);
        even[to..to + (w * 4) as usize].copy_from_slice(&rgba[from..from + (w * 4) as usize]);
    }
    UndoFace {
        rgba: even,
        w: ew,
        h: eh,
    }
}

/// `text` drawn by `draw`, cut short with an ellipsis until it fits `max_w` pixels.
fn fitted(text: &str, ink: [u8; 3], max_w: u32, draw: fn(&str, [u8; 3]) -> UndoFace) -> UndoFace {
    let mut face = draw(text, ink);
    let mut chars: Vec<char> = text.chars().collect();
    while face.w > max_w && chars.len() > 1 {
        chars.pop();
        while chars.last() == Some(&' ') {
            chars.pop();
        }
        face = draw(&format!("{}...", chars.iter().collect::<String>()), ink);
    }
    face
}

/// The popup at the top centre, sliding in and out: `shown` is 0 (hidden above) to 1.
pub fn draw_unlock_popup(canvas: Canvas, face: Option<Face>, shown: f32, out: &mut Vec<Draw>) {
    let Some((tex, w, h)) = face else {
        return;
    };
    let shown = shown.clamp(0.0, 1.0);
    if shown <= 0.0 {
        return;
    }
    let framed = crate::text::pixel();
    let hidden = h as f32 + if framed { FRAME_BORDER } else { 0.0 };
    let y = -hidden + (hidden + TROPHY_EDGE) * shown;
    if framed {
        let (w, h) = (w as f32 + 2.0 * FRAME_BORDER, h as f32 + 2.0 * FRAME_BORDER);
        let rect = (canvas.centred(w), y.round() - FRAME_BORDER, w, h);
        draw_message_frame(rect, None, 1.0, out);
    }
    out.push(Draw::Tex {
        x: canvas.centred(w as f32).round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

/// One achievement in the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetLine {
    pub badge: Option<Face>,
    pub title: [Face; 2],
    /// Where the title may be cut short.
    pub cuts: crate::LabelCuts,
    pub points: [Face; 2],
    pub unlocked: bool,
}

/// A game's achievements, listed like the quick menus: centred rows, the pointer on the one
/// selected, its description under the list.
pub struct AchievementSheet<'a> {
    pub header: Option<Face>,
    pub lines: &'a [SheetLine],
    pub marks: Option<[Face; 2]>,
    pub selected: usize,
    pub description: Option<Face>,
    pub pointer: Option<Face>,
    pub ground: Option<MenuGround>,
    pub over_game: bool,
    pub canvas: Canvas,
}

fn push(out: &mut Vec<Draw>, (tex, w, h): Face, x: f32, y: f32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

impl AchievementSheet<'_> {
    /// The sheet still: the selected title cut short like the others.
    pub fn draw(&self, out: &mut Vec<Draw>) {
        self.draw_rows(out, None);
    }

    /// `focused_ms` is the time since the selected achievement took focus.
    pub fn draw_at(&self, out: &mut Vec<Draw>, focused_ms: u64) {
        self.draw_rows(out, Some(focused_ms));
    }

    fn draw_rows(&self, out: &mut Vec<Draw>, focused_ms: Option<u64>) {
        match self.over_game {
            false => draw_menu_ground(self.canvas, self.ground, out),
            true => out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: self.canvas.w,
                h: self.canvas.h,
                colour: [0.0, 0.0, 0.0, readable::veil(GAME_SCRIM)],
            }),
        }
        let count = self.lines.len();
        let (start, len) = net_window(self.canvas, count, self.selected);
        if let Some(header) = self.header {
            let first = net_row_top(self.canvas, count, self.selected, start);
            let y = (first - header.2 as f32 - 8.0).max(TROPHY_EDGE);
            push(out, header, self.canvas.centred(header.1 as f32), y);
        }
        let right = self.canvas.w - QUICK_EDGE;
        for at in start..start + len {
            let Some(line) = self.lines.get(at) else {
                continue;
            };
            let top = net_row_top(self.canvas, count, self.selected, at) + readable::lead(readable::pitch());
            let lit = at == self.selected;
            let y = top + TYPE_DROP;
            let mid = y + MENU_H as f32 / 2.0;
            if let Some(badge) = line.badge {
                push(out, badge, QUICK_LABEL_X, mid - badge.2 as f32 / 2.0);
            }
            let mut end = right;
            if let Some(marks) = self.marks {
                let mark = marks[line.unlocked as usize];
                end -= mark.1 as f32;
                push(out, mark, end, mid - mark.2 as f32 / 2.0);
                end -= QUICK_VALUE_GAP_SMALL;
            }
            let label_x = QUICK_LABEL_X + BADGE_PX as f32 + 12.0;
            let face = line.title[lit as usize];
            let room = end - label_x - ink_w(face) - QUICK_VALUE_GAP_SMALL;
            end = draw_row_value(out, line.points[lit as usize], end, y, room) - QUICK_VALUE_GAP_SMALL;
            draw_row_label(out, face, &line.cuts, label_x, y, end - label_x, lit, focused_ms);
            if lit {
                if let Some(pointer) = self.pointer {
                    let x = QUICK_LABEL_X - POINTER_GAP - pointer.1 as f32;
                    push(out, pointer, x, y - POINTER_BLEED as f32);
                }
            }
        }
        if len < count {
            let x = self.canvas.w - SCROLL_INSET - SCROLL_W;
            let y = net_row_top(self.canvas, count, self.selected, start);
            let h = readable::pitch() * len as f32;
            let thumb_h = h / count as f32;
            let along = self.selected as f32 / (count - 1) as f32;
            let dim = LOCK_INK.map(|c| f32::from(c) / 255.0);
            out.push(Draw::Rect {
                x,
                y,
                w: SCROLL_W,
                h,
                colour: [dim[0], dim[1], dim[2], 0.3],
            });
            let lit = crate::hud::HUD_INK.map(|c| f32::from(c) / 255.0);
            out.push(Draw::Rect {
                x,
                y: y + (h - thumb_h) * along,
                w: SCROLL_W,
                h: thumb_h,
                colour: [lit[0], lit[1], lit[2], 1.0],
            });
        }
        if let Some((tex, w, h)) = self.description {
            let (w, h) = (w as f32, h as f32);
            let s = readable::scale(w, h, self.canvas.w - 2.0 * DESCRIPTION_GAP, f32::INFINITY);
            out.push(Draw::Tex {
                x: self.canvas.centred(w * s).round(),
                y: (self.canvas.h - MOUTH_H - h * s - DESCRIPTION_GAP).round(),
                w: w * s,
                h: h * s,
                tex,
                alpha: 1.0,
            });
        }
    }
}

const QUICK_VALUE_GAP_SMALL: f32 = 12.0;
