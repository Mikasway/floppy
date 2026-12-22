use std::sync::OnceLock;

use slot_gfx::OUT_W;
use slot_store::Platform;

use crate::art::decode_png_bytes;
use crate::icon::{CHECK_INK, CHECK_SHADE};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Mould {
    Gba,
    Notched,
    Rounded,
    Disc,
    Umd,
    /// The NES, Super Nintendo and Sega carts (`crate::home`).
    Home(crate::home::HomeMould),
    #[cfg(feature = "nds")]
    Ds,
}

pub const GBA_CART_W: u32 = 360;
pub const GBA_CART_H: u32 = 212;
pub const GB_CART_W: u32 = 312;
pub const GB_CART_H: u32 = 337;
pub const BOARD_W: u32 = GBA_CART_W;
pub const BOARD_H: u32 = GBA_CART_H;
pub const SOCKET_W: u32 = 64;
pub const SOCKET_H: u32 = 46;
pub const CHIP_W: u32 = 59;
pub const CHIP_H: u32 = 41;
pub const GB_CHIP_W: u32 = 59;
pub const GB_CHIP_H: u32 = 92;
pub const SLOT_W: u32 = OUT_W;
pub const SLOT_H: u32 = 52;
const SLOT_TRIM_H: u32 = 6;

/// Top of the visible ink, centred between the trim and the bottom of the footer.
pub(crate) fn pixel_footer_y(ink_h: u32) -> u32 {
    SLOT_TRIM_H + (SLOT_H - SLOT_TRIM_H - ink_h) / 2
}

pub(crate) fn alpha_rows(rgba: &[u8], width: u32) -> Option<std::ops::Range<u32>> {
    let mut rows = rgba.chunks_exact((width * 4) as usize);
    let painted = |row: &[u8]| row.chunks_exact(4).any(|pixel| pixel[3] != 0);
    let first = rows.clone().position(painted)?;
    let last = rows.rposition(painted).expect("first painted row exists");
    Some(first as u32..last as u32 + 1)
}
pub const PORT_W: u32 = OUT_W;
pub const PORT_H: u32 = SLOT_H;
pub const PLUG_W: u32 = 92;
pub const PLUG_H: u32 = 244;
pub const ADAPTER_W: u32 = 290;
pub const ADAPTER_H: u32 = 180;
pub const STICKER_W: u32 = 660;
pub const STICKER_H: u32 = 228;

const GBA_CART_PNG: &[u8] = include_bytes!("../../../assets/gba_cart.png");
const GB_CART_PNG: &[u8] = include_bytes!("../../../assets/gb_cart.png");
const GBC_CART_PNG: &[u8] = include_bytes!("../../../assets/gbc_cart.png");
const GBA_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/gba_interior.png");
const GB_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/gb_interior.png");
const GBC_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/gbc_interior.png");
const GB_BOARD_PNG: &[u8] = include_bytes!("../../../assets/gb_board.png");
const GB_BOARD_EMPTY_PNG: &[u8] = include_bytes!("../../../assets/gb_board_empty.png");
const GB_CHIP_PNG: &[u8] = include_bytes!("../../../assets/gb_chip.png");
const BOARD_PNG: &[u8] = include_bytes!("../../../assets/board.png");
const PS1_BOARD_PNG: &[u8] = include_bytes!("../../../assets/ps1_board.png");
const PSP_BOARD_PNG: &[u8] = include_bytes!("../../../assets/psp_board.png");
const NES_BOARD_PNG: &[u8] = include_bytes!("../../../assets/nes_board.png");
const SNES_BOARD_PNG: &[u8] = include_bytes!("../../../assets/snes_board.png");
const MD_BOARD_PNG: &[u8] = include_bytes!("../../../assets/md_board.png");
const SMS_BOARD_PNG: &[u8] = include_bytes!("../../../assets/sms_board.png");
const GG_BOARD_PNG: &[u8] = include_bytes!("../../../assets/gg_board.png");
const NEOGEO_BOARD_PNG: &[u8] = include_bytes!("../../../assets/neogeo_board.png");
#[cfg(feature = "nds")]
const NDS_BOARD_PNG: &[u8] = include_bytes!("../../../assets/nds_board.png");
#[cfg(feature = "nds")]
const NDS_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/nds_interior.png");
const NEOGEO_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/neogeo_interior.png");
const PS1_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/ps1_interior.png");
const PSP_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/psp_interior.png");
const NES_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/nes_interior.png");
const SNES_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/snes_interior.png");
const MD_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/md_interior.png");
const SMS_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/sms_interior.png");
const GG_INTERIOR_PNG: &[u8] = include_bytes!("../../../assets/gg_interior.png");
const UPDATE_CART_PNG: &[u8] = include_bytes!("../../../assets/update_cart.png");
const BASEOS_CART_PNG: &[u8] = include_bytes!("../../../assets/baseos_cart.png");
const SOCKET_PNG: &[u8] = include_bytes!("../../../assets/socket.png");
const CHIP_PNG: &[u8] = include_bytes!("../../../assets/chip.png");
const SLOT_BACK_DARK_PNG: &[u8] = include_bytes!("../../../assets/slot_back_dark.png");
const SLOT_BACK_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/slot_back_light.png");
const SLOT_FRONT_DARK_PNG: &[u8] = include_bytes!("../../../assets/slot_front_dark.png");
const SLOT_FRONT_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/slot_front_light.png");
const SLOT_PLUGGED_DARK_PNG: &[u8] = include_bytes!("../../../assets/slot_plugged_dark.png");
const SLOT_PLUGGED_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/slot_plugged_light.png");
const PORT_DARK_PNG: &[u8] = include_bytes!("../../../assets/link_port_dark.png");
const PORT_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/link_port_light.png");
const PLUG_HOST_PNG: &[u8] = include_bytes!("../../../assets/link_plug_host.png");
const PLUG_JOIN_PNG: &[u8] = include_bytes!("../../../assets/link_plug_join.png");
const ADAPTER_PNG: &[u8] = include_bytes!("../../../assets/link_adapter.png");
const STICKER_PNG: &[u8] = include_bytes!("../../../assets/sticker.png");

fn load(bytes: &'static [u8], w: u32, h: u32, slot: &'static OnceLock<Vec<u8>>) -> &'static [u8] {
    slot.get_or_init(|| {
        let (mut rgba, sw, sh) = decode_png_bytes(bytes).expect("a template png decodes");
        if sh == h && sw > w {
            rgba = crop_centre(&rgba, sw, sh, w);
        } else if (sw, sh) != (w, h) {
            rgba = scale(&rgba, sw, sh, w, h);
        }
        // Transparent pixels are often stored as white. The cart is sampled with a linear
        // filter, which would pull that white in along every edge.
        bleed(&mut rgba, w, h);
        rgba
    })
}

/// Copy an opaque neighbour's colour into each transparent pixel, leaving its alpha at 0.
fn bleed(rgba: &mut [u8], w: u32, h: u32) {
    let src = rgba.to_vec();
    let (w, h) = (w as i32, h as i32);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if src[i + 3] != 0 {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = ((ny * w + nx) * 4) as usize;
                if src[n + 3] == 0 {
                    continue;
                }
                rgba[i..i + 3].copy_from_slice(&src[n..n + 3]);
                break;
            }
        }
    }
}

fn crop_centre(src: &[u8], sw: u32, sh: u32, w: u32) -> Vec<u8> {
    let left = ((sw - w) / 2) as usize;
    let mut out = Vec::with_capacity((w * sh * 4) as usize);
    for row in src.chunks_exact(sw as usize * 4) {
        out.extend_from_slice(&row[left * 4..(left + w as usize) * 4]);
    }
    out
}

fn scale(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let sy = y * sh / h;
        for x in 0..w {
            let sx = x * sw / w;
            let from = ((sy * sw + sx) * 4) as usize;
            let to = ((y * w + x) * 4) as usize;
            out[to..to + 4].copy_from_slice(&src[from..from + 4]);
        }
    }
    out
}

pub fn gba_cart() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GBA_CART_PNG, GBA_CART_W, GBA_CART_H, &P)
}

pub fn gb_cart() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GB_CART_PNG, GB_CART_W, GB_CART_H, &P)
}

pub fn gbc_cart() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GBC_CART_PNG, GB_CART_W, GB_CART_H, &P)
}

/// The inside of a GBA cart, from `assets/gba_interior.png`. Same size as the cart and
/// the board, so the carousel can stack the three 1:1. Its colour is set by the game, with the
/// same overlay blend the shells use.
pub fn gba_interior() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GBA_INTERIOR_PNG, BOARD_W, BOARD_H, &P)
}

/// The back of a Game Boy pak, from `assets/gb_interior.png`.
pub fn gb_interior() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GB_INTERIOR_PNG, GB_CART_W, GB_CART_H, &P)
}

/// The back of a Game Boy Color pak, from `assets/gbc_interior.png`.
pub fn gbc_interior() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GBC_INTERIOR_PNG, GB_CART_W, GB_CART_H, &P)
}

/// The Game Boy PCB, from `assets/gb_board.png`, drawn between the pak's back and front plastic.
pub fn gb_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GB_BOARD_PNG, GB_CART_W, GB_CART_H, &P)
}

pub fn gb_board_empty() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GB_BOARD_EMPTY_PNG, GB_CART_W, GB_CART_H, &P)
}

pub fn gb_chip() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(GB_CHIP_PNG, GB_CHIP_W, GB_CHIP_H, &P)
}

pub fn update_cart() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(UPDATE_CART_PNG, BOARD_W, BOARD_H, &P)
}

pub fn baseos_cart() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(BASEOS_CART_PNG, BOARD_W, BOARD_H, &P)
}

pub fn board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(BOARD_PNG, BOARD_W, BOARD_H, &P)
}

/// The PlayStation's mainboard, from `assets/ps1_board.png` (`tools/boards/make_boards.py`).
pub fn ps1_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PS1_BOARD_PNG, BOARD_W, BOARD_H, &P)
}

/// The PSP's mainboard, from `assets/psp_board.png` (`tools/boards/make_boards.py`).
pub fn psp_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PSP_BOARD_PNG, BOARD_W, BOARD_H, &P)
}

/// The NES cart's board, from `assets/nes_board.png` (`tools/boards/make_boards.py`).
pub fn nes_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(NES_BOARD_PNG, Platform::Nes, &P)
}

/// The size a console's board and what it lies in are drawn at: a home cart's are its shelf
/// cart's own (its console's default mould), so it opens without stretching; the rest the boards'
/// canvas.
pub fn board_size(platform: Platform) -> (u32, u32) {
    crate::home::HomeMould::default_for(platform)
        .map(|m| m.own_size())
        .unwrap_or((BOARD_W, BOARD_H))
}

fn load_board(
    bytes: &'static [u8],
    platform: Platform,
    slot: &'static OnceLock<Vec<u8>>,
) -> &'static [u8] {
    let (w, h) = board_size(platform);
    load(bytes, w, h, slot)
}

/// The Super Nintendo cart's board, from `assets/snes_board.png`.
pub fn snes_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(SNES_BOARD_PNG, Platform::Snes, &P)
}

/// The Mega Drive cart's board, from `assets/md_board.png`.
pub fn md_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(MD_BOARD_PNG, Platform::Md, &P)
}

/// The Master System cart's board, from `assets/sms_board.png`.
pub fn sms_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(SMS_BOARD_PNG, Platform::Sms, &P)
}

/// The Game Gear cart's board, from `assets/gg_board.png`.
pub fn gg_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(GG_BOARD_PNG, Platform::Gg, &P)
}

pub fn neogeo_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load_board(NEOGEO_BOARD_PNG, Platform::NeoGeo, &P)
}

/// The DS game card's board, from `assets/nds_board.png` (`tools/boards/make_boards.py`).
#[cfg(feature = "nds")]
pub fn nds_board() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(NDS_BOARD_PNG, BOARD_W, BOARD_H, &P)
}

/// What a console's board lies in, shown round it as the GBA's back shell is: the PlayStation's
/// and the PSP's open housing, a home or Game Gear cart's back shell in neutral grey (the cart's
/// colour is blended in). From `assets/*_interior.png` (`tools/boards/make_boards.py`).
pub fn console_interior(platform: Platform) -> Option<&'static [u8]> {
    static P: [OnceLock<Vec<u8>>; 9] = [const { OnceLock::new() }; 9];
    let (i, png) = match platform {
        Platform::Ps1 => (0, PS1_INTERIOR_PNG),
        Platform::Psp => (1, PSP_INTERIOR_PNG),
        Platform::Nes => (2, NES_INTERIOR_PNG),
        Platform::Snes => (3, SNES_INTERIOR_PNG),
        Platform::Md => (4, MD_INTERIOR_PNG),
        Platform::Sms => (5, SMS_INTERIOR_PNG),
        Platform::Gg => (6, GG_INTERIOR_PNG),
        Platform::NeoGeo => (7, NEOGEO_INTERIOR_PNG),
        #[cfg(feature = "nds")]
        Platform::Nds => (8, NDS_INTERIOR_PNG),
        _ => return None,
    };
    let (w, h) = board_size(platform);
    Some(load(png, w, h, &P[i]))
}

pub fn socket() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SOCKET_PNG, SOCKET_W, SOCKET_H, &P)
}

pub fn chip() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(CHIP_PNG, CHIP_W, CHIP_H, &P)
}

#[cfg(feature = "nds")]
const MOUTH_SPAN: (usize, usize) = (232, 488);
#[cfg(feature = "nds")]
pub const DS_MOUTH_W: u32 = 149;

/// Columns of the mouth the RG DS+ slot leaves out, spread evenly. Each is a copy of the column
/// on its left in all four slot faces, so every step of the scoop and every pin keeps its edges:
/// cutting two fixed bands broke the scoop and halved pins.
#[cfg(feature = "nds")]
fn ds_dropped() -> &'static [usize] {
    static P: OnceLock<Vec<usize>> = OnceLock::new();
    P.get_or_init(|| {
        let faces = [slot_back(), slot_front(), slot_back_light(), slot_front_light()];
        let w = SLOT_W as usize;
        // Transparent pixels only carry bleed colour: they all read the same.
        let seen = |f: &[u8], x: usize, y: usize| {
            let p = &f[(y * w + x) * 4..(y * w + x) * 4 + 4];
            if p[3] == 0 { [0; 4] } else { [p[0], p[1], p[2], p[3]] }
        };
        let repeat = |x: usize| {
            faces.iter().all(|f| (0..SLOT_H as usize).all(|y| seen(f, x, y) == seen(f, x - 1, y)))
        };
        let (left, right) = MOUTH_SPAN;
        let spare: Vec<usize> = (left + 1..right).filter(|&x| repeat(x)).collect();
        let cut = (right - left) - DS_MOUTH_W as usize;
        assert!(spare.len() >= cut, "the slot mouth has {} spare columns", spare.len());
        (0..cut).map(|i| spare[(2 * i + 1) * spare.len() / (2 * cut)]).collect()
    })
}

#[cfg(feature = "nds")]
fn narrowed(src: &[u8]) -> Vec<u8> {
    let w = SLOT_W as usize;
    let (left, right) = MOUTH_SPAN;
    let dropped = ds_dropped();
    let kept: Vec<usize> = (left..right).filter(|x| !dropped.contains(x)).collect();
    let start = (left + right - kept.len()) / 2;
    let gap = start - left;
    let mut out = src.to_vec();
    for y in 0..SLOT_H as usize {
        let px = |x: usize| (y * w + x) * 4;
        for x in left..start {
            let from = px(x - gap);
            out[px(x)..px(x) + 4].copy_from_slice(&src[from..from + 4]);
        }
        for (i, &sx) in kept.iter().enumerate() {
            let from = px(sx);
            out[px(start + i)..px(start + i) + 4].copy_from_slice(&src[from..from + 4]);
        }
        for x in start + kept.len()..right {
            let from = px(x + gap);
            out[px(x)..px(x) + 4].copy_from_slice(&src[from..from + 4]);
        }
    }
    out
}

#[cfg(feature = "nds")]
pub fn ds_slot_back() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| narrowed(slot_back()))
}

#[cfg(feature = "nds")]
pub fn ds_slot_front() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| narrowed(slot_front()))
}

#[cfg(feature = "nds")]
pub fn ds_slot_back_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| narrowed(slot_back_light()))
}

#[cfg(feature = "nds")]
pub fn ds_slot_front_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| narrowed(slot_front_light()))
}

pub fn slot_back() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_BACK_DARK_PNG, SLOT_W, SLOT_H, &P)
}

#[derive(Clone, Copy)]
enum PixelSlotLayer {
    Back,
    Front,
    Plugged,
}

/// Mouth of the V3 slot on its two-pixel grid: first and last inside columns.
const PIXEL_MOUTH: (i32, i32) = (118, 241);
/// The RG DS+ mouth: the same slot, narrowed round the DS card to [`DS_MOUTH_W`] wide.
#[cfg(feature = "nds")]
const PIXEL_DS_MOUTH: (i32, i32) = (143, 216);

/// The V3 slot uses the same two-pixel grid as the pixel footer legends.
fn pixel_slot(light: bool, layer: PixelSlotLayer, (left, right): (i32, i32)) -> Vec<u8> {
    const SCOOP_INSETS: [i32; 7] = [0, 1, 2, 4, 7, 11, 16];
    const EDGE: [u8; 3] = [0x12, 0x11, 0x16];
    const WALL: [u8; 3] = [0x4e, 0x59, 0x55];
    let (bar, highlight, trim) = if light {
        ([0xa8, 0xaa, 0xaa], [0xc9, 0xcc, 0xcc], [0xbc, 0xbe, 0xbe])
    } else {
        ([0x24, 0x24, 0x29], [0x71, 0x76, 0x79], [0x4d, 0x4d, 0x57])
    };
    let inside = |x: i32, y: i32| match y {
        1..=12 => (left..=right).contains(&x),
        13..=19 => {
            let inset = SCOOP_INSETS[(y - 13) as usize];
            (left + 17 + inset..=right - 17 - inset).contains(&x)
        }
        _ => false,
    };
    let outline = |x, y| {
        y > 0 && !inside(x, y)
            && (inside(x - 1, y) || inside(x + 1, y) || inside(x, y - 1) || inside(x, y + 1))
    };
    let mut rgba = vec![0; (SLOT_W * SLOT_H * 4) as usize];
    for y in 0..SLOT_H as i32 / 2 {
        for x in 0..SLOT_W as i32 / 2 {
            let in_mouth = inside(x, y);
            let edge = outline(x, y);
            let colour = match layer {
                PixelSlotLayer::Back if in_mouth => {
                    let pin = (left + 15..=right - 15).contains(&x)
                        && (2 * x - left - right).rem_euclid(3) == 0;
                    match (y, pin) {
                        (7 | 8, true) => CHECK_INK,
                        (9, true) => CHECK_SHADE,
                        (13.., _) => [0x0e, 0x0e, 0x0d],
                        (_, _) if x == left || x == right => WALL,
                        (1, _) => [0x3c, 0x33, 0x31],
                        (2 | 3, _) => WALL,
                        _ => [0x1e, 0x1d, 0x1b],
                    }
                }
                PixelSlotLayer::Back => continue,
                PixelSlotLayer::Front if in_mouth => continue,
                PixelSlotLayer::Front if edge => EDGE,
                PixelSlotLayer::Front
                    if y > 2 && (left..=right).contains(&x) && outline(x, y - 1) =>
                {
                    highlight
                }
                _ => match y {
                    0 => EDGE,
                    1 => highlight,
                    2 => trim,
                    _ => bar,
                },
            };
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = (((y * 2 + dy) * SLOT_W as i32 + x * 2 + dx) * 4) as usize;
                    rgba[i..i + 4].copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
                }
            }
        }
    }
    bleed(&mut rgba, SLOT_W, SLOT_H);
    rgba
}

pub fn slot_back_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(false, PixelSlotLayer::Back, PIXEL_MOUTH))
}

pub fn slot_back_light_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(true, PixelSlotLayer::Back, PIXEL_MOUTH))
}

pub fn slot_front_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(false, PixelSlotLayer::Front, PIXEL_MOUTH))
}

pub fn slot_front_light_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(true, PixelSlotLayer::Front, PIXEL_MOUTH))
}

pub fn slot_plugged_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(false, PixelSlotLayer::Plugged, PIXEL_MOUTH))
}

pub fn slot_plugged_light_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(true, PixelSlotLayer::Plugged, PIXEL_MOUTH))
}

#[cfg(feature = "nds")]
pub fn ds_slot_back_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(false, PixelSlotLayer::Back, PIXEL_DS_MOUTH))
}

#[cfg(feature = "nds")]
pub fn ds_slot_front_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(false, PixelSlotLayer::Front, PIXEL_DS_MOUTH))
}

#[cfg(feature = "nds")]
pub fn ds_slot_back_light_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(true, PixelSlotLayer::Back, PIXEL_DS_MOUTH))
}

#[cfg(feature = "nds")]
pub fn ds_slot_front_light_pixel() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    P.get_or_init(|| pixel_slot(true, PixelSlotLayer::Front, PIXEL_DS_MOUTH))
}

pub fn slot_back_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_BACK_LIGHT_PNG, SLOT_W, SLOT_H, &P)
}

pub fn slot_front() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_FRONT_DARK_PNG, SLOT_W, SLOT_H, &P)
}

pub fn slot_front_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_FRONT_LIGHT_PNG, SLOT_W, SLOT_H, &P)
}

pub fn slot_plugged() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_PLUGGED_DARK_PNG, SLOT_W, SLOT_H, &P)
}

pub fn slot_plugged_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(SLOT_PLUGGED_LIGHT_PNG, SLOT_W, SLOT_H, &P)
}

pub fn link_port() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PORT_DARK_PNG, PORT_W, PORT_H, &P)
}

pub fn link_port_light() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PORT_LIGHT_PNG, PORT_W, PORT_H, &P)
}

pub fn link_plug_host() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PLUG_HOST_PNG, PLUG_W, PLUG_H, &P)
}

pub fn link_plug_join() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(PLUG_JOIN_PNG, PLUG_W, PLUG_H, &P)
}

pub fn link_adapter() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(ADAPTER_PNG, ADAPTER_W, ADAPTER_H, &P)
}

pub fn sticker() -> &'static [u8] {
    static P: OnceLock<Vec<u8>> = OnceLock::new();
    load(STICKER_PNG, STICKER_W, STICKER_H, &P)
}

// Shells are hand drawn. There is no Game Boy clear file yet, so a clear Game Boy pak uses
// the neutral shell at 80%.
const GBA_SHELL_PNG: &[u8] = include_bytes!("../../../assets/gba_neutral.png");
const GB_SHELL_PNG: &[u8] = include_bytes!("../../../assets/gb_neutral.png");
const GBC_SHELL_PNG: &[u8] = include_bytes!("../../../assets/gbc_neutral.png");
const GBA_CLEAR_PNG: &[u8] = include_bytes!("../../../assets/gba_clear.png");
const GB_CLEAR_PNG: &[u8] = include_bytes!("../../../assets/gb_neutral.png");
const GBC_CLEAR_PNG: &[u8] = include_bytes!("../../../assets/gbc_clear.png");

/// The neutral shell asset for a mould, opaque or the separate clear one. The game's colour is
/// blended onto it by the caller.
#[cfg(feature = "nds")]
pub const DS_CART_W: u32 = 200;
#[cfg(feature = "nds")]
pub const DS_CART_H: u32 = 212;
/// The DS card's neutral shell, from photos of real cards (`tools/boards/make_ds_shell.py`):
/// their median, the label sticker masked, in the overlay's neutral grey. As the photos show it,
/// unmirrored: the side notch, the lower piece's step and its round corner are on the left.
/// `tools/boards/make_boards.py` cuts the card's board and back shell from its outline.
#[cfg(feature = "nds")]
const DS_SHELL_PNG: &[u8] = include_bytes!("../../../assets/nds_neutral.png");
/// The label well the card's frame stands round: x, y, w, h (cart::DS_LABEL_*), the photos'
/// sticker.
#[cfg(feature = "nds")]
pub const DS_WELL: (u32, u32, u32, u32) = (18, 10, 164, 176);

/// The DS card's outline: the neutral shell's own alpha.
#[cfg(feature = "nds")]
pub fn ds_cart_mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| ds_cart().iter().skip(3).step_by(4).copied().collect())
}

#[cfg(feature = "nds")]
pub fn ds_cart() -> &'static [u8] {
    static PAINT: OnceLock<Vec<u8>> = OnceLock::new();
    load(DS_SHELL_PNG, DS_CART_W, DS_CART_H, &PAINT)
}

pub fn shell_asset(mould: Mould, clear: bool) -> &'static [u8] {
    static GBA: OnceLock<Vec<u8>> = OnceLock::new();
    static GB: OnceLock<Vec<u8>> = OnceLock::new();
    static GBC: OnceLock<Vec<u8>> = OnceLock::new();
    static GBA_CLEAR: OnceLock<Vec<u8>> = OnceLock::new();
    static GB_CLEAR: OnceLock<Vec<u8>> = OnceLock::new();
    static GBC_CLEAR: OnceLock<Vec<u8>> = OnceLock::new();
    let (bytes, w, h, slot) = match (mould, clear) {
        (Mould::Gba, false) => (GBA_SHELL_PNG, GBA_CART_W, GBA_CART_H, &GBA),
        (Mould::Notched, false) => (GB_SHELL_PNG, GB_CART_W, GB_CART_H, &GB),
        (Mould::Rounded, false) => (GBC_SHELL_PNG, GB_CART_W, GB_CART_H, &GBC),
        (Mould::Gba, true) => (GBA_CLEAR_PNG, GBA_CART_W, GBA_CART_H, &GBA_CLEAR),
        (Mould::Notched, true) => (GB_CLEAR_PNG, GB_CART_W, GB_CART_H, &GB_CLEAR),
        (Mould::Rounded, true) => (GBC_CLEAR_PNG, GB_CART_W, GB_CART_H, &GBC_CLEAR),
        (Mould::Disc, _) => return crate::console::disc_paint(),
        (Mould::Umd, _) => return crate::console::umd_paint(),
        (Mould::Home(m), _) => return m.neutral(),
        #[cfg(feature = "nds")]
        (Mould::Ds, _) => return ds_cart(),
    };
    load(bytes, w, h, slot)
}

/// Footer buttons. Each file is already the footer height.
#[derive(Copy, Clone)]
pub(crate) enum ButtonLegend {
    A,
    B,
    Left,
    Right,
    Select,
    X,
    Y,
    L1,
    R1,
    Start,
    Menu,
    Up,
    Down,
}

const BUTTON_LEGEND_PNG: [&[u8]; 13] = [
    include_bytes!("../../../assets/buttonlegend_round_a.png"),
    include_bytes!("../../../assets/buttonlegend_round_b.png"),
    include_bytes!("../../../assets/buttonlegend_dpad_left.png"),
    include_bytes!("../../../assets/buttonlegend_dpad_right.png"),
    include_bytes!("../../../assets/buttonlegend_long_select.png"),
    include_bytes!("../../../assets/buttonlegend_round_x.png"),
    include_bytes!("../../../assets/buttonlegend_round_y.png"),
    include_bytes!("../../../assets/buttonlegend_square_l1.png"),
    include_bytes!("../../../assets/buttonlegend_square_r1.png"),
    include_bytes!("../../../assets/buttonlegend_long_start.png"),
    include_bytes!("../../../assets/buttonlegend_round_menu.png"),
    include_bytes!("../../../assets/buttonlegend_dpad_up.png"),
    include_bytes!("../../../assets/buttonlegend_dpad_down.png"),
];

/// V3 direction C glyphs in ButtonLegend order, on a one-pixel source grid.
fn pixel_button_legend(which: ButtonLegend) -> (&'static [u8], u32, u32) {
    const WIDTHS: [u32; 13] = [15, 15, 15, 15, 48, 15, 15, 21, 21, 43, 15, 15, 15];
    const ROW_H: u32 = 15;
    static FACES: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    let index = which as usize;
    let width = WIDTHS[index];
    let faces = FACES.get_or_init(|| {
        let (atlas, stride, height) =
            decode_png_bytes(include_bytes!("../../../assets/buttonlegend_pixel_v3.png"))
                .expect("the V3 button atlas decodes");
        assert_eq!(height, ROW_H * WIDTHS.len() as u32);
        assert!(stride >= WIDTHS.into_iter().max().unwrap_or(0), "the atlas holds its widest glyph");
        WIDTHS
            .iter()
            .enumerate()
            .map(|(index, &width)| {
                let w = width * 2;
                let mut rgba = vec![0; (w * SLOT_H * 4) as usize];
                let stride_bytes = (stride * 4) as usize;
                let start = index * ROW_H as usize * stride_bytes;
                let glyph = &atlas[start..start + ROW_H as usize * stride_bytes];
                let rows = alpha_rows(glyph, stride).expect("button atlas row contains a glyph");
                let ink_h = (rows.end - rows.start) * 2;
                let top = pixel_footer_y(ink_h);
                for y in 0..ink_h {
                    for x in 0..w {
                        let from = (((rows.start + y / 2) * stride + x / 2) * 4) as usize;
                        let to = (((top + y) * w + x) * 4) as usize;
                        rgba[to..to + 4].copy_from_slice(&glyph[from..from + 4]);
                    }
                }
                bleed(&mut rgba, w, SLOT_H);
                rgba
            })
            .collect()
    });
    (&faces[index], width * 2, SLOT_H)
}

pub(crate) fn button_legend(which: ButtonLegend) -> (&'static [u8], u32, u32) {
    if crate::text::pixel() {
        return pixel_button_legend(which);
    }
    static ALL: OnceLock<Vec<(Vec<u8>, u32, u32)>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        BUTTON_LEGEND_PNG
            .iter()
            .enumerate()
            .map(|(index, bytes)| {
                let (mut src, w, h) = decode_png_bytes(bytes).expect("a button legend decodes");
                let top_colors = [([123, 38, 46], [226, 98, 99]), ([153, 113, 36], [255, 215, 107])];
                if let Some((edge, highlight)) = top_colors.get(index) {
                    // A and B have their own bevel, separate from the gray slot trim.
                    for pixel in src.chunks_exact_mut(4).take((w * 8) as usize) {
                        match pixel {
                            [35, 34, 34, 255] => pixel[..3].copy_from_slice(edge),
                            [201, 204, 204, 255] => pixel[..3].copy_from_slice(highlight),
                            _ => {}
                        }
                    }
                }
                let mut rgba = fit_footer_button(&src, w, h);
                bleed(&mut rgba, w, SLOT_H);
                (rgba, w, SLOT_H)
            })
            .collect()
    });
    let (rgba, w, h) = &all[which as usize];
    (rgba, *w, *h)
}

fn fit_footer_button(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let room = SLOT_H - SLOT_TRIM_H;
    let height = (room - 2).min(h);
    let top = SLOT_TRIM_H + (room - height) / 2;
    let width = (w * height + h / 2) / h;
    let left = (w - width) / 2;
    let mut rgba = vec![0; (w * SLOT_H * 4) as usize];
    for y in 0..height {
        let sy = (2 * y + 1) * h / (2 * height);
        for x in 0..width {
            let sx = (2 * x + 1) * w / (2 * width);
            let from = ((sy * w + sx) * 4) as usize;
            let to = (((top + y) * w + left + x) * 4) as usize;
            rgba[to..to + 4].copy_from_slice(&src[from..from + 4]);
        }
    }
    rgba
}

#[cfg(test)]
mod pixel_legend_tests {
    use super::*;

    #[test]
    fn every_button_has_a_v3_glyph_including_menu() {
        for which in [ButtonLegend::A, ButtonLegend::Menu, ButtonLegend::Start, ButtonLegend::Down] {
            let (rgba, w, h) = pixel_button_legend(which);
            assert_eq!(h, SLOT_H);
            let rows = alpha_rows(rgba, w).expect("the glyph is drawn");
            assert_eq!(rows.start + rows.end, SLOT_H + SLOT_TRIM_H, "centred below the trim");
        }
        let (menu, w, _) = pixel_button_legend(ButtonLegend::Menu);
        assert_eq!(w, 30);
        let white = menu.chunks_exact(4).filter(|p| p == &[255, 255, 255, 255]).count();
        assert_eq!(white, 13 * 4, "the M is thirteen source pixels, each drawn 2x2");
    }
}
