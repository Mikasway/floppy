//! RetroAchievements in the menus' pixel art: the shelf's gauge with the selected game's count, the achievements sheet a game's menu opens, and the popup an unlock brings up. Every
//! piece is drawn on whole pixels at HUD_SCALE, in the menus' grey, highlight, shadow and gold.

use crate::draw::{Canvas, Draw, TexId};
use crate::engraved;
use crate::icon::{check_gold, CHECK_INK, CHECK_LIGHT, CHECK_RIM, CHECK_SHADE};
use crate::list_parts::{draw_row_label, draw_row_value, ink_w};
use crate::music::sheet::{width, At, Sheet, SMALL, TALL, TITLE, WHITE};
use crate::network_menu::{net_row_top, net_window};
use crate::readable;
use crate::lettering::{self, Size};
use crate::plate::{title_word, UndoFace, HUD_SCALE};
use crate::power_menu::MENU_H;
use crate::quick_menu::{
    draw_menu_ground, MenuGround, POINTER_BLEED, POINTER_GAP, QUICK_EDGE, QUICK_LABEL_X,
    SCROLL_INSET, SCROLL_W, TYPE_DROP,
};
use crate::shelf_header::cut_to;
use crate::slot_chrome::{band_y, MOUTH_H};

const SPARK: [u8; 3] = [255, 250, 232];
const LOCK_INK: [u8; 3] = [0x9a, 0x9a, 0xa4];

/// A face uploaded: its texture and size.
pub type Face = (TexId, u32, u32);

/// How many frames the sparkle around a newly completed game's trophy plays.
pub const SPARKLE_FRAMES: u32 = 12;
/// The unlock popup's gap to the top edge once down, and the least gap above the achievements
/// sheet's header.
pub const TROPHY_EDGE: f32 = 10.0;
/// A badge's size in the sheet, and in the popup.
pub const BADGE_PX: u32 = 32;
pub const POPUP_BADGE_PX: u32 = 56;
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
    let hollow = look == TrophyLook::Outline;
    gild(art, x, y, &TROPHY, |c| c == b'O' || c != b'.' && !hollow);
    if look == TrophyLook::Full {
        draw_star(art, x + 6, y + 3, SPARK);
    }
}

/// One sparkle at (x, y), `phase` 0..4: a dot, a cross, a big cross, a cross, a dot.
fn draw_sparkle(sheet: &mut Sheet, x: i32, y: i32, phase: u32) {
    let arm = match phase {
        0 | 4 => 0,
        1 | 3 => 1,
        2 => 2,
        _ => return,
    };
    sheet.rect(x, y, 1, 1, SPARK);
    for d in 1..=arm {
        for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
            sheet.rect(x + dx, y + dy, 1, 1, if d == 2 { CHECK_LIGHT } else { SPARK });
        }
    }
}

/// The gauge: its parts, each `PART_W` pixels of two and a dark one after it.
const PARTS: u32 = 12;
const PART_W: i32 = 3;
const GAUGE_H: i32 = 6;
const GAUGE_GAP: i32 = 4;
/// The sheet, tall enough for the sparkle around the cup, and the cup's top on it.
const LINE_H: i32 = 12;
const CUP_TOP: i32 = 2;
const EMPTY: [[u8; 3]; 2] = [[0x5c, 0x54, 0x60], [0x44, 0x3e, 0x4a]];

/// How many parts are lit: one from the first unlock on, all of them only once every one is.
fn lit(unlocked: u32, total: u32) -> u32 {
    let share = u64::from(unlocked.min(total)) * u64::from(PARTS) / u64::from(total.max(1));
    (share as u32).max(u32::from(unlocked > 0 && total > 0))
}

/// The selected game's achievements, the way a game shows its hero's experience: the gold cup, a
/// gauge that fills, the count. `sparkle` is the frame (below SPARKLE_FRAMES) of the burst a newly
/// completed game plays once.
pub fn trophy_gauge_face(unlocked: u32, total: u32, sparkle: Option<u32>) -> UndoFace {
    let count = format!("{unlocked}/{total}");
    let bar = PARTS as i32 * (PART_W + 1) + 1;
    let (cup, gauge) = (3, 3 + engraved::CUP_W + GAUGE_GAP);
    let words = gauge + bar + GAUGE_GAP;
    let mut sheet = Sheet::new(words + width(SMALL, &count) + 2, LINE_H);
    engraved::cup(&mut sheet, (cup, CUP_TOP), 1, true);
    let top = CUP_TOP + (engraved::CUP_H - GAUGE_H) / 2;
    sheet.rect(gauge, top, bar, GAUGE_H, CHECK_RIM);
    let lit = lit(unlocked, total) as i32;
    for part in 0..PARTS as i32 {
        let [upper, lower] = if part < lit { [CHECK_INK, CHECK_SHADE] } else { EMPTY };
        let x = gauge + 1 + part * (PART_W + 1);
        sheet.rect(x, top + 1, PART_W, 2, upper);
        sheet.rect(x, top + 3, PART_W, 2, lower);
    }
    let y = CUP_TOP + (engraved::CUP_H - engraved::cap(SMALL)) / 2;
    sheet.text(SMALL, &count, words, y, WHITE, At::Left);
    if let Some(frame) = sparkle.filter(|f| *f < SPARKLE_FRAMES) {
        let (w, h) = (engraved::CUP_W, engraved::CUP_H);
        for (dx, dy, start) in [(-2, -1, 0), (w + 1, 1, 3), (4, -2, 6), (-1, h - 2, 8), (w, h - 1, 5)] {
            if let Some(phase) = frame.checked_sub(start).filter(|p| *p <= 4) {
                draw_sparkle(&mut sheet, cup + dx, CUP_TOP + dy, phase);
            }
        }
    }
    engraved::doubled(&sheet)
}

/// The gauge around the column `cx`, on the line between the title and the bar.
pub fn trophy_gauge_rect(canvas: Canvas, cx: f32, face: Face) -> [f32; 4] {
    let (w, h) = (face.1 as f32, face.2 as f32);
    [(cx - w / 2.0).round(), band_y(canvas) - h, w, h]
}

pub fn draw_trophy_gauge(canvas: Canvas, cx: f32, face: Face, alpha: f32, out: &mut Vec<Draw>) {
    if alpha <= 0.0 {
        return;
    }
    let [x, y, w, h] = trophy_gauge_rect(canvas, cx, face);
    out.push(Draw::Tex { x, y, w, h, tex: face.0, alpha });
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
    let mut art = Art::new(10, CHECK.len() as u32 + 2);
    gild(&mut art, 1, 1, &CHECK, |c| c != b'.');
    art.face()
}

/// A padlock in one ink, with the room of the pixel check's rim around it in that style.
pub(crate) fn padlock_face(ink: [u8; 3]) -> UndoFace {
    let rim = 1;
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
    pixel_heading(word, &count, TrophyLook::of(unlocked, total))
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

/// The popup's plate in pixels of two, its black line and its shadow left out: wider for a long name.
const POPUP_W: i32 = 236;
const POPUP_H: i32 = 42;
/// The hollow of the badge, and where the words start.
const POPUP_WELL: (i32, i32, i32, i32) = (7, 6, 34, 29);
const POPUP_WORDS: i32 = 52;
const POPUP_PAD: i32 = 12;

/// What an unlock says, on the shelf header's plate: `head` over `line`, its `points` on the
/// right, and the server's badge, POPUP_BADGE_PX square, or the gold cup.
pub fn unlock_popup_face(
    badge: Option<&UndoFace>,
    [head, line]: [&str; 2],
    points: Option<&str>,
    max_w: u32,
    light: bool,
) -> UndoFace {
    let points = points.unwrap_or_default();
    let beside = match points {
        "" => POPUP_WORDS + POPUP_PAD,
        _ => POPUP_WORDS + width(TALL, points) + 2 * POPUP_PAD,
    };
    // The black line on both sides.
    let room = max_w as i32 / 2 - 2 - beside;
    let face = [TITLE, SMALL].into_iter().find(|f| width(*f, line) <= room).unwrap_or(SMALL);
    let cut = |face, line: &str| cut_to(line, room as f32, |line| width(face, line) as f32);
    let (head, line) = (cut(TALL, head), cut(face, line));
    let w = ((beside + width(TALL, &head).max(width(face, &line)) + 1) & !1).max(POPUP_W);
    let mut sheet = Sheet::new(w + 2, POPUP_H + 5);
    engraved::standing(&mut sheet, (1, 1, w, POPUP_H), light);
    let (wx, wy, ww, wh) = POPUP_WELL;
    engraved::well(&mut sheet, (1 + wx, 1 + wy, ww, wh), light);
    if badge.is_none() {
        let (cw, ch) = (engraved::CUP_W * 3, engraved::CUP_H * 3);
        engraved::cup(&mut sheet, (1 + wx + (ww - cw + 1) / 2, 1 + wy + (wh - ch + 1) / 2), 3, false);
    }
    engraved::letters(&mut sheet, TALL, &head, (1 + POPUP_WORDS, 10), light);
    engraved::letters(&mut sheet, face, &line, (1 + POPUP_WORDS, 26), light);
    engraved::letters(&mut sheet, TALL, points, (1 + w - POPUP_PAD - width(TALL, points), 16), light);
    let mut out = engraved::doubled(&sheet);
    if let Some(badge) = badge {
        let at = |from: i32, room: i32, side: u32| (2 * (1 + from) + (2 * room - side as i32) / 2) as u32;
        let (x, y) = (at(wx, ww, badge.w), at(wy, wh, badge.h));
        for (i, px) in badge.rgba.chunks_exact(4).enumerate().filter(|(_, px)| px[3] >= 128) {
            let (i, to) = (i as u32, out.w * 4);
            let to = ((y + i / badge.w) * to + (x + i % badge.w) * 4) as usize;
            out.rgba[to..to + 3].copy_from_slice(&px[..3]);
        }
    }
    out
}

/// From the slot bar up to the popup's plate on the shelf: the game's title is between them.
const POPUP_OVER_BAR: f32 = 54.0;

/// The popup in the middle, sliding in and out: `shown` is 0 (hidden) to 1. In a game it comes from
/// the top; on the shelf from the bottom, since the shelf's name and its counter are at the top.
pub fn draw_unlock_popup(canvas: Canvas, face: Option<Face>, shown: f32, shelf: bool, out: &mut Vec<Draw>) {
    let Some((tex, w, h)) = face else {
        return;
    };
    let shown = shown.clamp(0.0, 1.0);
    if shown <= 0.0 {
        return;
    }
    let (w, h) = (w as f32, h as f32);
    let (hidden, rest) = match shelf {
        true => (canvas.h, band_y(canvas) - POPUP_OVER_BAR - (2 * (1 + POPUP_H)) as f32),
        false => (-h, TROPHY_EDGE),
    };
    out.push(Draw::Tex {
        x: canvas.centred(w).round(),
        y: (hidden + (rest - hidden) * shown).round(),
        w,
        h,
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
                colour: crate::tone::veil(GAME_SCRIM),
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
