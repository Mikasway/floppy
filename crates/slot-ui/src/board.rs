use slot_gfx::Canvas;
use slot_store::{Cart, Core, Platform};

use crate::bitmaps::{self, GB_CHIP_H, GB_CHIP_W};
use crate::cart::{
    clean_label, gb_backing, gb_shell_of, CartFace, CART_H, CART_W, GB_CART_H, GB_CART_W,
};
use crate::shelf::foot_y;
use crate::silhouette::GbShell;
use crate::slot_chrome::ease;
use crate::big_socket::{upscale, FACE_K};
use crate::socket_label;
use crate::text;

pub const BOARD_W: u32 = CART_W;
pub const BOARD_H: u32 = CART_H;

/// The black ROM chip on `assets/board.png`: x 61..132, y 48..138.
pub const ROM_X: u32 = 61;
pub const ROM_Y: u32 = 48;
pub const ROM_W: u32 = 71;
pub const ROM_H: u32 = 90;

const MARK_LINE_CHARS: usize = 10;
const MARK_LINES: usize = 3;
const MARK_PAD: u32 = 4;
const MARK_PX: f32 = 10.0;
const MARK_MIN_PX: f32 = 6.0;
const MARK_INK: [u8; 3] = [0xbd, 0xbd, 0xbd];

pub fn rom_marking(stem: &str) -> Vec<String> {
    let mut title: Vec<String> = Vec::new();
    for word in clean_label(stem).to_uppercase().split_whitespace() {
        match title.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= MARK_LINE_CHARS => {
                line.push(' ');
                line.push_str(word);
            }
            _ => title.push(word.to_string()),
        }
    }
    if title.len() > MARK_LINES {
        let tail = title.split_off(MARK_LINES - 1).join(" ");
        title.push(tail);
    }
    title
}

pub fn rom_marking_face(stem: &str) -> CartFace {
    marking_face(&rom_marking(stem))
}

pub fn bare_board_face() -> CartFace {
    bitmap_face(bitmaps::board(), BOARD_W, BOARD_H)
}

pub fn update_cart_face() -> CartFace {
    bitmap_face(bitmaps::update_cart(), CART_W, CART_H)
}

pub fn baseos_cart_face() -> CartFace {
    if text::pixel() {
        return crate::pixel_brand::pixel_baseos_face();
    }
    bitmap_face(bitmaps::baseos_cart(), CART_W, CART_H)
}

/// The update logo's opaque columns, as fractions of its width: the first and one past the last.
pub fn update_cart_ink() -> [f32; 2] {
    static INK: std::sync::OnceLock<[f32; 2]> = std::sync::OnceLock::new();
    *INK.get_or_init(|| ink_columns(&update_cart_face()))
}

/// The BaseOS cart's opaque columns, as fractions of its width: the first and one past the last.
pub fn baseos_cart_ink() -> [f32; 2] {
    static INK: [std::sync::OnceLock<[f32; 2]>; 2] = [const { std::sync::OnceLock::new() }; 2];
    *INK[usize::from(text::pixel())].get_or_init(|| ink_columns(&baseos_cart_face()))
}

fn ink_columns(face: &CartFace) -> [f32; 2] {
    let opaque = |x: u32| (0..face.h).any(|y| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0);
    match (0..face.w).find(|&x| opaque(x)) {
        Some(first) => {
            let last = (0..face.w).rev().find(|&x| opaque(x)).unwrap_or(first);
            [
                first as f32 / face.w as f32,
                (last + 1) as f32 / face.w as f32,
            ]
        }
        None => [0.0, 1.0],
    }
}

fn marking_face(title: &[String]) -> CartFace {
    marking_face_in(title, ROM_W, ROM_H)
}

fn marking_face_in(title: &[String], w: u32, h: u32) -> CartFace {
    let mut face = CartFace {
        rgba: vec![0; (w * h * 4) as usize],
        w,
        h,
    };
    let Some(font) = text::label_font() else {
        return face;
    };
    let max_w = (w - 2 * MARK_PAD) as f32;
    let line_h = (MARK_PX * 1.25).ceil() as u32;
    let mut top = h.saturating_sub(line_h * title.len() as u32) / 2;
    for line in title {
        let layout = text::fit(font, line, max_w, 1, MARK_PX, MARK_MIN_PX);
        ink_band(&mut face, top, line_h, &layout, MARK_INK, 1.0);
        top += line_h;
    }
    face
}

pub fn board_face(cart: &Cart) -> CartFace {
    if let Some(shell) = gb_shell_of(cart) {
        return gb_backing(bitmaps::gb_board_empty(), shell);
    }
    let (w, h) = bitmaps::board_size(cart.platform);
    let mut face = CartFace {
        rgba: board_bitmap(cart.platform).to_vec(),
        w,
        h,
    };
    #[cfg(feature = "nds")]
    if cart.platform == Platform::Nds {
        let (x, y, w, h) = DS_ROM;
        over(&mut face, &marking_face_in(&rom_marking(&cart.stem), w, h), x, y);
        return face;
    }
    if let Some((x, y, w, h)) = console_rom(cart.platform) {
        over(&mut face, &marking_face_in(&rom_marking(&cart.stem), w, h), x, y);
        return face;
    }
    over(&mut face, &rom_marking_face(&cart.stem), ROM_X, ROM_Y);
    face
}

/// Where the title is inked on a home cart's board, drawn at its cart's own size
/// (`bitmaps::board_size`, `tools/boards/make_boards.py`'s `*_ROM`): x, y, w, h. The Master System
/// and Game Gear boards keep it where the GBA board has it.
pub fn console_rom(platform: Platform) -> Option<(u32, u32, u32, u32)> {
    match platform {
        Platform::Nes => Some((160, 196, 72, 36)),
        Platform::Snes => Some((40, 110, 50, 66)),
        Platform::Md => Some((56, 96, 120, 40)),
        Platform::NeoGeo => Some((176, 118, 36, 74)),
        Platform::Sms | Platform::Gg => Some((ROM_X, ROM_Y, ROM_W, ROM_H)),
        _ => None,
    }
}

/// The DS card's wide ROM on `assets/nds_board.png`, where its title is inked: x, y, w, h.
#[cfg(feature = "nds")]
const DS_ROM: (u32, u32, u32, u32) = (100, 36, 160, 48);

/// A disc or a UMD opens on its own console's mainboard, a home or Game Gear cart or a DS card on
/// its own board, a GBA cart (and anything else) on the GBA's. Each keeps the title chip at `ROM_*`
/// and the sockets bare where the GBA board has them.
fn board_bitmap(platform: Platform) -> &'static [u8] {
    match platform {
        Platform::Ps1 => bitmaps::ps1_board(),
        Platform::Dc => bitmaps::dc_board(),
        Platform::Psp => bitmaps::psp_board(),
        Platform::Nes => bitmaps::nes_board(),
        Platform::Snes => bitmaps::snes_board(),
        Platform::Md => bitmaps::md_board(),
        Platform::Sms => bitmaps::sms_board(),
        Platform::Gg => bitmaps::gg_board(),
        Platform::NeoGeo => bitmaps::neogeo_board(),
        #[cfg(feature = "nds")]
        Platform::Nds => bitmaps::nds_board(),
        _ => bitmaps::board(),
    }
}

fn ink_band(
    face: &mut CartFace,
    top: u32,
    band: u32,
    layout: &text::Layout,
    ink: [u8; 3],
    strength: f32,
) {
    let band = band.min(face.h.saturating_sub(top));
    let cov = text::coverage(face.w, band, layout);
    ink_rows(face, top, cov, ink, strength);
}

/// `cov`, a coverage as wide as `face` from row `top` down, inked over it.
fn ink_rows(face: &mut CartFace, top: u32, cov: Vec<u8>, ink: [u8; 3], strength: f32) {
    for (i, a) in cov.into_iter().enumerate() {
        let a = (a as f32 * strength).round() as u8;
        if a == 0 {
            continue;
        }
        let at = ((top * face.w) as usize + i) * 4;
        let (a, d_a) = (a as f32 / 255.0, face.rgba[at + 3] as f32 / 255.0);
        let out_a = a + d_a * (1.0 - a);
        for (k, &c) in ink.iter().enumerate() {
            let d_rgb = face.rgba[at + k] as f32 / 255.0;
            let out_rgb = (c as f32 / 255.0 * a + d_rgb * d_a * (1.0 - a)) / out_a;
            face.rgba[at + k] = (out_rgb * 255.0).round() as u8;
        }
        face.rgba[at + 3] = (out_a * 255.0).round() as u8;
    }
}

/// `cov`, a coverage `face.h` long and `face.w` across, inked up the face as a turned name.
fn ink_turned(face: &mut CartFace, cov: Vec<u8>, ink: [u8; 3], strength: f32) {
    for (i, a) in cov.into_iter().enumerate() {
        let a = (a as f32 * strength).round() as u8;
        if a == 0 {
            continue;
        }
        let (along, across) = (i as u32 % face.h, i as u32 / face.h);
        let at = (((face.h - 1 - along) * face.w + across) * 4) as usize;
        let (a, d_a) = (a as f32 / 255.0, face.rgba[at + 3] as f32 / 255.0);
        let out_a = a + d_a * (1.0 - a);
        for (k, &c) in ink.iter().enumerate() {
            let d_rgb = face.rgba[at + k] as f32 / 255.0;
            let out_rgb = (c as f32 / 255.0 * a + d_rgb * d_a * (1.0 - a)) / out_a;
            face.rgba[at + k] = (out_rgb * 255.0).round() as u8;
        }
        face.rgba[at + 3] = (out_a * 255.0).round() as u8;
    }
}

fn over(dst: &mut CartFace, src: &CartFace, x: u32, y: u32) {
    for row in 0..src.h {
        for col in 0..src.w {
            let s = ((row * src.w + col) * 4) as usize;
            let a = src.rgba[s + 3] as u32;
            let (dx, dy) = (x + col, y + row);
            if a == 0 || dx >= dst.w || dy >= dst.h {
                continue;
            }
            let d = ((dy * dst.w + dx) * 4) as usize;
            for k in 0..3 {
                dst.rgba[d + k] =
                    ((src.rgba[s + k] as u32 * a + dst.rgba[d + k] as u32 * (255 - a)) / 255) as u8;
            }
            dst.rgba[d + 3] = dst.rgba[d + 3].max(a as u8);
        }
    }
}

fn bitmap_face(rgba: &[u8], w: u32, h: u32) -> CartFace {
    CartFace {
        rgba: rgba.to_vec(),
        w,
        h,
    }
}

pub fn board_x(canvas: Canvas) -> f32 {
    canvas.centred(BOARD_W as f32)
}

pub const BOARD_Y: f32 = 150.0;

pub const TURN_PAD: u32 = 2;

pub const LID_TURN: f32 = -5.0 * std::f32::consts::PI / 180.0;
pub const CHIP_TIP: f32 = 4.0 * std::f32::consts::PI / 180.0;
pub const HOP_LIFT: f32 = 10.0;

pub const SLIDE_SHARE: f32 = 160.0 / 420.0;
pub const SLIDE_UP: f32 = CART_H as f32 / 3.0;

pub fn slide_of(progress: f32) -> f32 {
    ease((progress / SLIDE_SHARE).clamp(0.0, 1.0))
}

pub fn lift_of(progress: f32) -> f32 {
    ease(((progress - SLIDE_SHARE) / (1.0 - SLIDE_SHARE)).clamp(0.0, 1.0))
}

pub const FINGERS: [(f32, f32); 32] = [
    (35.0, 43.0),
    (46.0, 52.0),
    (55.0, 61.0),
    (64.0, 70.0),
    (73.0, 79.0),
    (82.0, 88.0),
    (91.0, 97.0),
    (100.0, 106.0),
    (109.0, 115.0),
    (118.0, 124.0),
    (127.0, 133.0),
    (136.0, 142.0),
    (145.0, 151.0),
    (154.0, 160.0),
    (163.0, 169.0),
    (172.0, 178.0),
    (181.0, 187.0),
    (190.0, 196.0),
    (199.0, 205.0),
    (208.0, 214.0),
    (217.0, 223.0),
    (226.0, 232.0),
    (235.0, 241.0),
    (244.0, 250.0),
    (253.0, 259.0),
    (262.0, 268.0),
    (271.0, 277.0),
    (280.0, 286.0),
    (289.0, 295.0),
    (298.0, 304.0),
    (307.0, 313.0),
    (316.0, 324.0),
];
pub const FINGER_Y: f32 = 167.0;
pub const FINGER_H: f32 = 28.0;

pub const SOCKET_U: [f32; 2] = [99.5, 171.5];
pub const SOCKET_V: f32 = 59.1;
pub const SOCKET_W: u32 = 64;
pub const SOCKET_H: u32 = 46;

pub const CHIP_U: [f32; 2] = [101.0, 173.0];
pub const CHIP_V: f32 = 60.6;
pub const CHIP_W: u32 = 59;
pub const CHIP_H: u32 = 41;

pub const SHADOW_W: u32 = 66;
pub const SHADOW_H: u32 = 12;

const NAME_PX: f32 = 20.0;
/// The biggest name on a core socket or chip, in its bitmap's pixels: a ceiling, a long name
/// still shrinks to fit. On the seats' scales its capitals stay within 16 px on screen.
const BIG_NAME_PX: f32 = 16.0;
/// Across a Game Boy chip, the room its turned name has.
const GB_BODY: f32 = 40.0;
const NAME_MIN_PX: f32 = 8.0;
const SOCKET_INK: [u8; 3] = [0xee, 0xf5, 0xe6];
const CHIP_INK: [u8; 3] = [0xf2, 0xf2, 0xf2];

fn lid_rest(canvas: Canvas) -> Placed {
    Placed {
        x: canvas.centred(144.0),
        y: 70.5 + canvas.inset_y() - LID_REST_H / 2.0,
        w: 144.0,
        h: LID_REST_H,
    }
}

const LID_REST_H: f32 = 144.0 * CART_H as f32 / CART_W as f32;

#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn shelf_cart(canvas: Canvas) -> Placed {
    shelf_cart_at(canvas, canvas.centred(CART_W as f32), 1.0)
}

pub fn shelf_cart_at(canvas: Canvas, x: f32, scale: f32) -> Placed {
    let (w, h) = (CART_W as f32 * scale, CART_H as f32 * scale);
    Placed {
        x,
        y: foot_y(canvas, CART_H as f32) - h,
        w,
        h,
    }
}

pub fn shelf_cart_shaped(canvas: Canvas, shell: Option<GbShell>, x: f32, scale: f32) -> Placed {
    if shell.is_none() {
        return shelf_cart_at(canvas, x, scale);
    }
    let (w, h) = (GB_CART_W as f32 * scale, GB_CART_H as f32 * scale);
    Placed {
        x,
        y: foot_y(canvas, GB_CART_H as f32) - h,
        w,
        h,
    }
}

/// A home console's cart, disc or UMD on the shelf: its own box, at the shelf's scale.
pub fn shelf_cart_boxed(canvas: Canvas, (cw, ch): (u32, u32), x: f32, scale: f32) -> Placed {
    let (w, h) = (cw as f32 * scale, ch as f32 * scale);
    Placed {
        x,
        y: foot_y(canvas, ch as f32) - h,
        w,
        h,
    }
}

/// The tallest a console lid rests above the board: a Mega Drive cart is taller than wide.
const BOXED_LID_MAX_H: f32 = 100.0;

/// A console cart opens like a GBA one, but its lid keeps its own outline at rest.
pub fn lid_from_boxed(
    canvas: Canvas,
    (cw, ch): (u32, u32),
    shelf: Placed,
    progress: f32,
) -> (Placed, f32) {
    let slid = Placed {
        y: shelf.y - SLIDE_UP * slide_of(progress),
        ..shelf
    };
    let gba = lid_rest(canvas);
    let aspect = ch as f32 / cw as f32;
    let (w, h) = match gba.w * aspect <= BOXED_LID_MAX_H {
        true => (gba.w, gba.w * aspect),
        false => (BOXED_LID_MAX_H / aspect, BOXED_LID_MAX_H),
    };
    let rest = Placed {
        x: canvas.centred(w),
        y: gba.y + gba.h / 2.0 - h / 2.0,
        w,
        h,
    };
    let lift = lift_of(progress);
    (lerp(slid, rest, lift), LID_TURN * lift)
}

const GB_BOARD_Y: f32 = 128.0;
const GB_BOARD_REST_H: f32 = 284.0;
const GB_LID_REST_H: f32 = 92.0;
const GB_LID_REST_Y: f32 = 56.0;
const GB_SLIDE_UP: f32 = 36.0;

pub fn board_from_shaped(
    canvas: Canvas,
    shell: Option<GbShell>,
    shelf: Placed,
    progress: f32,
) -> Placed {
    if shell.is_none() {
        return board_from(canvas, shelf, progress);
    }
    let w = GB_BOARD_REST_H * GB_CART_W as f32 / GB_CART_H as f32;
    let rest = Placed {
        x: canvas.centred(w),
        y: GB_BOARD_Y + canvas.inset_y(),
        w,
        h: GB_BOARD_REST_H,
    };
    lerp(board_in(shelf), rest, lift_of(progress))
}

pub fn lid_from_shaped(
    canvas: Canvas,
    shell: Option<GbShell>,
    shelf: Placed,
    progress: f32,
) -> (Placed, f32) {
    if shell.is_none() {
        return lid_from(canvas, shelf, progress);
    }
    let slid = Placed {
        y: shelf.y - GB_SLIDE_UP * slide_of(progress),
        ..shelf
    };
    let w = GB_LID_REST_H * GB_CART_W as f32 / GB_CART_H as f32;
    let rest = Placed {
        x: canvas.centred(w),
        y: GB_LID_REST_Y + canvas.inset_y() - GB_LID_REST_H / 2.0,
        w,
        h: GB_LID_REST_H,
    };
    let lift = lift_of(progress);
    (lerp(slid, rest, lift), LID_TURN * lift)
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Seats {
    pub socket_u: [f32; 2],
    pub socket_v: f32,
    pub chip_u: [f32; 2],
    pub chip_v: f32,
    pub socket_size: (f32, f32),
    pub chip_size: (f32, f32),
    pub shadow_uv: (f32, f32),
    /// How many times the GBA board's size its parts are drawn: the chip's shadow and its clear
    /// margin for turning (`TURN_PAD`) grow with it.
    pub scale: f32,
    units_w: f32,
    units_h: f32,
    bitmap_w: f32,
}

pub const GBA_SEATS: Seats = Seats {
    socket_u: SOCKET_U,
    socket_v: SOCKET_V,
    chip_u: CHIP_U,
    chip_v: CHIP_V,
    socket_size: (SOCKET_W as f32, SOCKET_H as f32),
    chip_size: (CHIP_W as f32, CHIP_H as f32),
    shadow_uv: (19.0, 29.4),
    scale: 1.0,
    units_w: UNITS_W,
    units_h: UNITS_H,
    bitmap_w: BOARD_W as f32,
};

const GB_UNIT: f32 = BOARD_W as f32 / UNITS_W;

const GB_FOOT_U: [f32; 2] = [70.0 / GB_UNIT, 189.0 / GB_UNIT];
const GB_FOOT_V: f32 = 169.0 / GB_UNIT;

pub const GB_SEATS: Seats = Seats {
    socket_u: GB_FOOT_U,
    socket_v: GB_FOOT_V,
    chip_u: GB_FOOT_U,
    chip_v: GB_FOOT_V,
    socket_size: (GB_CHIP_W as f32, GB_CHIP_H as f32),
    chip_size: (GB_CHIP_W as f32, GB_CHIP_H as f32),
    shadow_uv: (
        GB_CHIP_W as f32 / 2.0 / GB_UNIT,
        GB_CHIP_H as f32 / GB_UNIT + 2.0,
    ),
    scale: 1.0,
    units_w: GB_CART_W as f32 / GB_UNIT,
    units_h: GB_CART_H as f32 / GB_UNIT,
    bitmap_w: GB_CART_W as f32,
};

/// A DS card's two core sockets, side by side under its ROM on `assets/nds_board.png`
/// (x 100..164 and 196..260, y 96..142 of the boards' canvas), each chip seated on its socket as
/// on the GBA board, both 1.3 times the GBA board's size so their names print big.
pub const CARD_SEATS: Seats = Seats {
    socket_u: [94.0 / GBA_UNIT, 182.0 / GBA_UNIT],
    socket_v: 90.0 / GBA_UNIT_V,
    chip_u: [
        94.0 / GBA_UNIT + (CHIP_U[0] - SOCKET_U[0]) * CARD_K,
        182.0 / GBA_UNIT + (CHIP_U[0] - SOCKET_U[0]) * CARD_K,
    ],
    chip_v: 90.0 / GBA_UNIT_V + (CHIP_V - SOCKET_V) * CARD_K,
    socket_size: (SOCKET_W as f32 * CARD_K, SOCKET_H as f32 * CARD_K),
    chip_size: (CHIP_W as f32 * CARD_K, CHIP_H as f32 * CARD_K),
    shadow_uv: (19.0 * CARD_K, 29.4 * CARD_K),
    scale: CARD_K,
    ..GBA_SEATS
};
const CARD_K: f32 = 1.3;

const GBA_UNIT: f32 = BOARD_W as f32 / UNITS_W;
const GBA_UNIT_V: f32 = BOARD_H as f32 / UNITS_H;

/// Core sockets whose top-left corners lie at x0 and x1, y on a board bitmap `size` pixels big, in
/// square units of the GBA board's width, each chip seated on its socket as on the GBA board.
fn seats_on(x0: f32, x1: f32, y: f32, (w, h): (u32, u32)) -> Seats {
    Seats {
        socket_u: [x0 / GBA_UNIT, x1 / GBA_UNIT],
        socket_v: y / GBA_UNIT,
        chip_u: [
            x0 / GBA_UNIT + (CHIP_U[0] - SOCKET_U[0]),
            x1 / GBA_UNIT + (CHIP_U[0] - SOCKET_U[0]),
        ],
        chip_v: y / GBA_UNIT + (CHIP_V - SOCKET_V),
        units_w: w as f32 / GBA_UNIT,
        units_h: h as f32 / GBA_UNIT,
        bitmap_w: w as f32,
        ..GBA_SEATS
    }
}

/// The core sockets of a home cart's board, drawn at its cart's own size, beside its title chip
/// (`console_rom`, `tools/boards/make_boards.py`'s `*_SOCKET(S)`): the NES's and the Super
/// Nintendo's two, the Sega boards' and the Neo Geo's one, between the two places given.
pub fn console_seats(platform: Platform) -> Option<Seats> {
    let size = bitmaps::board_size(platform);
    let (x0, x1, y, k) = match platform {
        // Each socket as big as the board has room for, about 1.4 times the GBA board's on
        // screen so its name prints big, `k` the times its bitmap's size.
        Platform::Nes => (56.0, 164.0, 234.0, 1.5),
        Platform::Snes => (96.0, 186.0, 112.0, 1.32),
        Platform::Md => (186.0, 186.0, 92.0, 1.29),
        Platform::Sms | Platform::Gg => (203.0, 203.0, 93.0, 1.0),
        // The Neo Geo's in the place of the medium chip and the small square one: its big custom.
        Platform::NeoGeo => (82.0, 82.0, 118.0, 1.39),
        // A disc's console keeps the one socket where the GBA board's two meet, as before.
        Platform::Ps1 | Platform::Dc | Platform::Psp => (203.25, 203.25, 92.8, 1.0),
        _ => return None,
    };
    Some(shrunk(seats_on(x0, x1, y, size), k))
}

/// `seats` with their sockets and chips `k` times their size, each still at its top-left corner.
fn shrunk(s: Seats, k: f32) -> Seats {
    let du = |c: f32, o: f32| o + (c - o) * k;
    Seats {
        chip_u: [du(s.chip_u[0], s.socket_u[0]), du(s.chip_u[1], s.socket_u[1])],
        chip_v: du(s.chip_v, s.socket_v),
        socket_size: (s.socket_size.0 * k, s.socket_size.1 * k),
        chip_size: (s.chip_size.0 * k, s.chip_size.1 * k),
        shadow_uv: (s.shadow_uv.0 * k, s.shadow_uv.1 * k),
        scale: s.scale * k,
        ..s
    }
}

/// How many times its bitmaps' size the GBA board's core sockets and chips are drawn: as big as
/// the room between R5 and the silk logo on `assets/board.png` lets them be.
const GBA_K: f32 = 1.13;

pub fn seats(shell: Option<GbShell>) -> Seats {
    match shell {
        // Its two sockets GBA_K times as big, side by side right of its ROM, under R5 and above
        // the silk logo a pixel clear of R5, the gpSP one just over the foot of the QFP.
        None => shrunk(seats_on(139.0, 215.0, 91.0, (BOARD_W, BOARD_H)), GBA_K),
        Some(_) => GB_SEATS,
    }
}

impl Seats {
    pub fn at(&self, board: Placed, u: f32, v: f32) -> (f32, f32) {
        (
            board.x + u * board.w / self.units_w,
            board.y + v * board.h / self.units_h,
        )
    }

    pub fn zoom(&self, board: Placed) -> f32 {
        board.w / self.bitmap_w
    }
}

pub fn board_at(canvas: Canvas, progress: f32) -> Placed {
    board_from(canvas, shelf_cart(canvas), progress)
}

pub fn board_from(canvas: Canvas, shelf: Placed, progress: f32) -> Placed {
    let rest = Placed {
        x: board_x(canvas),
        y: BOARD_Y + canvas.inset_y(),
        w: BOARD_W as f32,
        h: BOARD_H as f32,
    };
    lerp(board_in(shelf), rest, lift_of(progress))
}

/// A DS card's board and shell: the card is drawn at its own shape, centred on the boards'
/// canvas, so the canvas leaves the shelf as wide as its own shape at the card's height (the card
/// on it exactly the shelf card) and grows to the boards' size at rest.
pub fn board_from_card(canvas: Canvas, shelf: Placed, progress: f32) -> Placed {
    let w = shelf.h * BOARD_W as f32 / BOARD_H as f32;
    let start = Placed {
        x: shelf.x + shelf.w / 2.0 - w / 2.0,
        w,
        ..shelf
    };
    let rest = board_from(canvas, start, 1.0);
    lerp(start, rest, lift_of(progress))
}

/// The board and the back shell fill the cart they sit in, same size as the lid. Letterboxing them
/// to the board bitmap's own aspect made both look shorter the moment the cart opened.
pub fn board_in(cart: Placed) -> Placed {
    cart
}

pub fn lid_at(canvas: Canvas, progress: f32) -> (Placed, f32) {
    lid_from(canvas, shelf_cart(canvas), progress)
}

pub fn lid_from(canvas: Canvas, shelf: Placed, progress: f32) -> (Placed, f32) {
    let slid = Placed {
        y: shelf.y - SLIDE_UP * slide_of(progress),
        ..shelf
    };
    let lift = lift_of(progress);
    (lerp(slid, lid_rest(canvas), lift), LID_TURN * lift)
}

const UNITS_W: f32 = 240.0;
const UNITS_H: f32 = 135.0;

pub fn on_board(board: Placed, u: f32, v: f32) -> (f32, f32) {
    (
        board.x + u * board.w / UNITS_W,
        board.y + v * board.h / UNITS_H,
    )
}

pub fn board_zoom(board: Placed) -> f32 {
    board.w / BOARD_W as f32
}

pub fn grown(p: Placed, by: f32) -> Placed {
    Placed {
        x: p.x - by,
        y: p.y - by,
        w: p.w + 2.0 * by,
        h: p.h + 2.0 * by,
    }
}

pub(crate) fn lerp(a: Placed, b: Placed, t: f32) -> Placed {
    Placed {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        w: a.w + (b.w - a.w) * t,
        h: a.h + (b.h - a.h) * t,
    }
}

pub fn padded(face: &CartFace, pad: u32) -> CartFace {
    let (w, h) = (face.w + 2 * pad, face.h + 2 * pad);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let stride = (face.w * 4) as usize;
    for row in 0..face.h {
        let from = (row * face.w * 4) as usize;
        let to = (((row + pad) * w + pad) * 4) as usize;
        rgba[to..to + stride].copy_from_slice(&face.rgba[from..from + stride]);
    }
    CartFace { rgba, w, h }
}

pub fn socket_face(core: Core) -> CartFace {
    socket_face_text(core.text())
}

pub fn socket_face_text(name: &str) -> CartFace {
    let mut face = upscale(&bitmap_face(bitmaps::socket(), SOCKET_W, SOCKET_H), FACE_K);
    // The pixel style's name is a face of its own (`core_name`).
    if text::pixel() {
        return face;
    }
    let (band, top) = (big(37), big(4));
    let m = socket_label::fit(name, (face.w - big(8)) as f32, band as f32, big_px(), NAME_MIN_PX);
    let cov = socket_label::coverage(face.w, band, &m);
    ink_rows(&mut face, top, cov, SOCKET_INK, 0.5);
    face
}

pub fn chip_face(core: Option<Core>) -> CartFace {
    match core {
        Some(core) => chip_face_text(core.text()),
        None => padded(
            &upscale(&bitmap_face(bitmaps::chip(), CHIP_W, CHIP_H), FACE_K),
            big(TURN_PAD),
        ),
    }
}

pub fn chip_face_text(name: &str) -> CartFace {
    if text::pixel() {
        return chip_face(None);
    }
    let mut face = upscale(&bitmap_face(bitmaps::chip(), CHIP_W, CHIP_H), FACE_K);
    let (band, top) = (big(34), big(4));
    let m = socket_label::fit(name, (face.w - big(6)) as f32, band as f32, big_px(), NAME_MIN_PX);
    let cov = socket_label::coverage(face.w, band, &m);
    ink_rows(&mut face, top, cov, CHIP_INK, 1.0);
    padded(&face, big(TURN_PAD))
}

pub fn gb_socket_face(core: Core) -> CartFace {
    let mut face = CartFace {
        rgba: vec![0; (GB_CHIP_W * GB_CHIP_H * 4) as usize],
        w: GB_CHIP_W,
        h: GB_CHIP_H,
    };
    if !text::pixel() {
        ink_turned(&mut face, gb_marking(core.text()), SOCKET_INK, 0.5);
    }
    face
}

pub fn gb_chip_face(core: Option<Core>) -> CartFace {
    let mut face = bitmap_face(bitmaps::gb_chip(), GB_CHIP_W, GB_CHIP_H);
    if let Some(core) = core.filter(|_| !text::pixel()) {
        ink_turned(&mut face, gb_marking(core.text()), CHIP_INK, 1.0);
    }
    padded(&face, TURN_PAD)
}

pub fn chip_shadow_face() -> CartFace {
    let (w, h) = (SHADOW_W, SHADOW_H);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5 - w as f32 / 2.0) / (w as f32 / 2.0);
            let dy = (y as f32 + 0.5 - h as f32 / 2.0) / (h as f32 / 2.0);
            let fall = (1.0 - (dx * dx + dy * dy)).max(0.0);
            rgba.extend_from_slice(&[0, 0, 0, (fall * fall * 255.0) as u8]);
        }
    }
    CartFace { rgba, w, h }
}

/// `n` bitmap pixels on a face drawn `FACE_K` times its bitmap's size.
fn big(n: u32) -> u32 {
    (n as f32 * FACE_K).round() as u32
}

/// The biggest name on a face drawn `FACE_K` times its bitmap's size.
fn big_px() -> f32 {
    (BIG_NAME_PX * FACE_K).round()
}

/// A Game Boy chip's name, along its length, across its body.
fn gb_marking(name: &str) -> Vec<u8> {
    let m = socket_label::fit(name, (GB_CHIP_H - 10) as f32, GB_BODY, NAME_PX, NAME_MIN_PX);
    socket_label::coverage(GB_CHIP_H, GB_CHIP_W, &m)
}
