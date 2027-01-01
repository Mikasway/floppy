//! The faces of the disc games: a PlayStation disc, drawn per pixel, and the PSP's UMD. (The
//! carts of the other consoles are `crate::home`'s moulds.)

use std::sync::OnceLock;

use slot_store::Cart;

use crate::cart::{label_colour, label_text, CartFace};
use crate::text;

/// The disc is as tall as a GBA cart, so it rests on the shelf at the same height.
pub const DISC_W: u32 = 212;
pub const DISC_H: u32 = 212;


const MIN_PX: f32 = 10.0;

const DISC_RIM: f32 = 3.0;
const DISC_RIM_INK: [u8; 3] = [0x30, 0x32, 0x38];
const DISC_RING_NEAR: [u8; 3] = [0xea, 0xed, 0xf1];
const DISC_RING_FAR: [u8; 3] = [0xb2, 0xb7, 0xc0];

const NEUTRAL: [u8; 3] = [0x80, 0x80, 0x80];

struct Disc {
    cx: f32,
    cy: f32,
    outer: f32,
    hole: f32,
    print_from: f32,
}

fn disc() -> Disc {
    let outer = DISC_W.min(DISC_H) as f32 / 2.0 - 1.0;
    Disc {
        cx: DISC_W as f32 / 2.0,
        cy: DISC_H as f32 / 2.0,
        outer,
        hole: outer * 0.125,
        print_from: outer * 0.40,
    }
}

fn disc_cover(d: &Disc, x: u32, y: u32) -> (f32, f32, f32, f32) {
    let (dx, dy) = (x as f32 + 0.5 - d.cx, y as f32 + 0.5 - d.cy);
    let r = (dx * dx + dy * dy).sqrt();
    let cover = (d.outer - r + 0.5).clamp(0.0, 1.0) * (r - d.hole + 0.5).clamp(0.0, 1.0);
    (cover, r, dx, dy)
}

/// How much of each pixel the disc covers: a ring with a hole in the middle.
pub fn disc_mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let d = disc();
        let mut out = Vec::with_capacity((DISC_W * DISC_H) as usize);
        for y in 0..DISC_H {
            for x in 0..DISC_W {
                out.push((disc_cover(&d, x, y).0 * 255.0).round() as u8);
            }
        }
        out
    })
}

/// The disc with a neutral grey print, for the places that only need its shape and shading.
pub fn disc_paint() -> &'static [u8] {
    static PAINT: OnceLock<Vec<u8>> = OnceLock::new();
    PAINT.get_or_init(|| {
        let label = solid(DISC_W, DISC_H, NEUTRAL);
        disc_render(&label, NEUTRAL)
    })
}

fn lerp(a: [u8; 3], b: [u8; 3], num: u32, den: u32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = ((a[c] as u32 * (den - num) + b[c] as u32 * num) / den) as u8;
    }
    out
}

fn solid(w: u32, h: u32, c: [u8; 3]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..w * h {
        rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
    }
    rgba
}

fn ink(bg: [u8; 3]) -> [u8; 3] {
    let luma = 0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32;
    if luma > 140.0 {
        [0x1a, 0x18, 0x16]
    } else {
        [0xf4, 0xf1, 0xea]
    }
}

/// The cover art (or `label`) printed on a round face with a silver hub and a hole in the middle.
fn disc_render(label: &[u8], backing: [u8; 3]) -> Vec<u8> {
    let (w, h) = (DISC_W, DISC_H);
    let d = disc();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (cover, r, dx, dy) = disc_cover(&d, x, y);
            if cover <= 0.0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            let mut c = if r >= d.print_from {
                let a = label[i + 3] as u32;
                let mut c = [0u8; 3];
                for k in 0..3 {
                    c[k] = ((label[i + k] as u32 * a + backing[k] as u32 * (255 - a) + 127) / 255)
                        as u8;
                }
                c
            } else {
                let t = ((r - d.hole) / (d.print_from - d.hole)).clamp(0.0, 1.0);
                lerp(DISC_RING_NEAR, DISC_RING_FAR, (t * 255.0) as u32, 255)
            };
            let sheen = (-((dx - dy) / d.outer * 2.6).powi(2)).exp() * 0.14;
            c = c.map(|v| v + ((255 - v) as f32 * sheen) as u8);
            if (r - d.print_from).abs() < 0.9 {
                c = c.map(|v| (v as f32 * 0.72) as u8);
            }
            if r > d.outer - DISC_RIM {
                c = lerp(c, DISC_RIM_INK, 100, 255);
            }
            rgba[i..i + 3].copy_from_slice(&c);
            rgba[i + 3] = (cover * 255.0).round() as u8;
        }
    }
    rgba
}

const PHOTO_SHEEN: f32 = 0.08;
const PHOTO_EDGE: f32 = 1.6;
const PHOTO_EDGE_INK: [u8; 3] = [200, 205, 212];

/// A photo of the disc itself (its label): printed from the hole to the edge, no silver hub.
fn disc_render_photo(label: &[u8], backing: [u8; 3]) -> Vec<u8> {
    let (w, h) = (DISC_W, DISC_H);
    // The hole is a pixel wider here than in `disc_mask` (left as is): the photo starts just past it.
    let d = Disc {
        hole: disc().hole + 1.0,
        ..disc()
    };
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (cover, r, dx, dy) = disc_cover(&d, x, y);
            if cover <= 0.0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            let a = label[i + 3] as u32;
            let mut c = [0u8; 3];
            for k in 0..3 {
                c[k] =
                    ((label[i + k] as u32 * a + backing[k] as u32 * (255 - a) + 127) / 255) as u8;
            }
            let sheen = (-((dx - dy) / d.outer * 2.6).powi(2)).exp() * PHOTO_SHEEN;
            c = c.map(|v| v + ((255 - v) as f32 * sheen) as u8);
            if r > d.outer - PHOTO_EDGE {
                c = lerp(c, PHOTO_EDGE_INK, 140, 255);
            }
            rgba[i..i + 3].copy_from_slice(&c);
            rgba[i + 3] = (cover * 255.0).round() as u8;
        }
    }
    rgba
}

/// A PlayStation disc with the photo of its label, or its title when it has none.
pub fn disc_face(cart: &Cart, art: Option<Vec<u8>>) -> CartFace {
    let (w, h) = (DISC_W, DISC_H);
    let title = label_text(cart);
    let rgba = match art {
        Some(rgba) if rgba.len() == (w * h * 4) as usize => {
            disc_render_photo(&rgba, label_colour(&title))
        }
        _ => disc_render(&generated_disc_label(&title, w, h), label_colour(&title)),
    };
    CartFace { rgba, w, h }
}

/// The title printed in a band under the hub, all of it between the hub and the rim.
fn generated_disc_label(title: &str, w: u32, h: u32) -> Vec<u8> {
    let bg = label_colour(title);
    let mut rgba = solid(w, h, bg);
    if let Some(font) = text::label_font() {
        let d = disc();
        let y0 = (d.cy + d.print_from).ceil() as u32 + 2;
        let (bw, bh) = (w * 51 / 100, h * 20 / 100);
        let layout = text::fit_box(font, title, bw as f32, bh as f32, 2, 22.0, MIN_PX);
        let mut band = solid(bw, bh, bg);
        text::draw_centred(&mut band, bw, bh, &layout, ink(bg));
        let x0 = (w - bw) / 2;
        for y in 0..bh {
            let (src, dst) = ((y * bw * 4) as usize, (((y0 + y) * w + x0) * 4) as usize);
            rgba[dst..dst + (bw * 4) as usize].copy_from_slice(&band[src..src + (bw * 4) as usize]);
        }
    }
    rgba
}

/// A rounded rectangle with its own radius on the top and the bottom corners.
fn rounded(x: f32, y: f32, rect: (f32, f32, f32, f32), radii: (f32, f32)) -> bool {
    let (x0, y0, x1, y1) = rect;
    if x < x0 || x >= x1 || y < y0 || y >= y1 {
        return false;
    }
    let (r, cy) = if y < y0 + radii.0 {
        (radii.0, y0 + radii.0)
    } else if y > y1 - radii.1 {
        (radii.1, y1 - radii.1)
    } else {
        return true;
    };
    let dx = if x < x0 + r {
        x0 + r - x
    } else if x > x1 - r {
        x - (x1 - r)
    } else {
        return true;
    };
    dx * dx + (y - cy) * (y - cy) <= r * r
}

/// The PSP's UMD, drawn from `assets/umd.png` (224x224, its body filled in).
const UMD_PNG: &[u8] = include_bytes!("../assets/umd.png");
pub const UMD_W: u32 = 224;
pub const UMD_H: u32 = 224;
/// Where a game's cover art is stuck on: on the disc, above its centre.
pub const UMD_LABEL_X: u32 = 34;
pub const UMD_LABEL_Y: u32 = 46;
pub const UMD_LABEL_W: u32 = 156;
pub const UMD_LABEL_H: u32 = 104;
const UMD_LABEL_CORNER: f32 = 8.0;
/// The disc in `assets/umd.png`: drawn there as a circle on the shell's top arc, filling the
/// shell but for a thin rim (a real UMD's 60 mm disc in its ~64 mm shell). A game's disc
/// picture fills it (see `umd_disc`).
pub const UMD_WINDOW_CX: f32 = 112.0;
pub const UMD_WINDOW_CY: f32 = 112.0;
pub const UMD_WINDOW_R: f32 = 104.0;

pub fn umd_paint() -> &'static [u8] {
    static PAINT: OnceLock<Vec<u8>> = OnceLock::new();
    PAINT.get_or_init(|| {
        crate::art::decode_png_bytes(UMD_PNG)
            .filter(|(rgba, w, h)| (*w, *h) == (UMD_W, UMD_H) && rgba.len() == (w * h * 4) as usize)
            .map(|(rgba, _, _)| rgba)
            .unwrap_or_else(|| {
                // Without the asset, a plain rounded square keeps the shelf drawing.
                let mut rgba = Vec::with_capacity((UMD_W * UMD_H * 4) as usize);
                for y in 0..UMD_H {
                    for x in 0..UMD_W {
                        let inside = rounded(
                            x as f32 + 0.5,
                            y as f32 + 0.5,
                            (8.0, 8.0, UMD_W as f32 - 8.0, UMD_H as f32 - 8.0),
                            (40.0, 24.0),
                        );
                        rgba.extend_from_slice(&[0xf4, 0xf4, 0xf6, if inside { 255 } else { 0 }]);
                    }
                }
                rgba
            })
    })
}

pub fn umd_mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| umd_paint().iter().skip(3).step_by(4).copied().collect())
}

/// A UMD: with the game's disc in its window when it has one, else the bare UMD with the game's
/// title screen stuck on its front, or its title printed on its disc, above the UMD mark.
pub fn umd_face(cart: &Cart, art: Option<Vec<u8>>) -> CartFace {
    let (w, h) = (UMD_W, UMD_H);
    let mut rgba = umd_paint().to_vec();
    let (lx, ly, lw, lh) = (UMD_LABEL_X, UMD_LABEL_Y, UMD_LABEL_W, UMD_LABEL_H);
    let title = label_text(cart);
    match art {
        // The game's disc already set in the UMD's window (see `umd_disc`): it is the face.
        Some(photo) if photo.len() == (w * h * 4) as usize => {
            return CartFace { rgba: photo, w, h };
        }
        Some(label) if label.len() == (lw * lh * 4) as usize => {
            let rect = (0.0, 0.0, lw as f32, lh as f32);
            let radii = (UMD_LABEL_CORNER, UMD_LABEL_CORNER);
            for y in 0..lh {
                for x in 0..lw {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    if !rounded(fx, fy, rect, radii) {
                        continue;
                    }
                    let edge = !rounded(fx - 1.2, fy, rect, radii)
                        || !rounded(fx + 1.2, fy, rect, radii)
                        || !rounded(fx, fy - 1.2, rect, radii)
                        || !rounded(fx, fy + 1.2, rect, radii);
                    let s = ((y * lw + x) * 4) as usize;
                    let d = (((ly + y) * w + lx + x) * 4) as usize;
                    let a = label[s + 3] as u32;
                    for c in 0..3 {
                        let v = (label[s + c] as u32 * a + rgba[d + c] as u32 * (255 - a)) / 255;
                        rgba[d + c] = if edge { (v * 3 / 4) as u8 } else { v as u8 };
                    }
                }
            }
        }
        _ => {
            if let Some(font) = text::label_font() {
                let (bw, bh) = (w * 64 / 100, h * 13 / 100);
                let layout = text::fit_box(font, &title, bw as f32, bh as f32, 2, 18.0, MIN_PX);
                let cov = text::coverage(bw, bh, &layout);
                // Low enough that the box's width stays inside the disc, above its mark.
                let (x0, y0) = ((w - bw) / 2, h * 18 / 100);
                let inkc = [0x4a, 0x48, 0x5c];
                for y in 0..bh {
                    for x in 0..bw {
                        let a = cov[(y * bw + x) as usize] as u32;
                        if a == 0 {
                            continue;
                        }
                        let d = (((y0 + y) * w + x0 + x) * 4) as usize;
                        for c in 0..3 {
                            rgba[d + c] =
                                ((inkc[c] as u32 * a + rgba[d + c] as u32 * (255 - a)) / 255) as u8;
                        }
                    }
                }
            }
        }
    }
    CartFace { rgba, w, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disc_has_a_hole_and_a_round_edge() {
        let m = disc_mask();
        assert_eq!(m.len(), (DISC_W * DISC_H) as usize);
        let at = |x: u32, y: u32| m[(y * DISC_W + x) as usize];
        assert_eq!(at(DISC_W / 2, DISC_H / 2), 0, "the middle is a hole");
        assert_eq!(at(0, 0), 0, "the corners are empty");
        assert_eq!(at(DISC_W / 2, DISC_H / 4), 255, "the print is solid");
    }

    /// Every letter on the print, two lines included.
    #[test]
    fn a_disc_title_stands_clear_of_the_hub_and_of_the_rim() {
        let d = disc();
        for title in ["Echo", "Night Harbour", "Castlevania Symphony of the Night", "WWWWWWWW MMMMMMMM"] {
            let label = generated_disc_label(title, DISC_W, DISC_H);
            let ground = label[..4].to_vec();
            let mut letters = 0;
            for (i, _) in label.chunks_exact(4).enumerate().filter(|(_, px)| *px != ground) {
                let (_, r, ..) = disc_cover(&d, i as u32 % DISC_W, i as u32 / DISC_W);
                assert!(r > d.print_from + 1.0 && r < d.outer - DISC_RIM, "{title}: {r}");
                letters += 1;
            }
            assert!(letters > 50, "{title}: {letters}");
        }
    }

    #[test]
    fn the_disc_paint_is_its_size() {
        assert_eq!(disc_paint().len(), (DISC_W * DISC_H * 4) as usize);
    }

    fn fnv(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf29ce484222325, |h, &v| {
            (h ^ v as u64).wrapping_mul(0x100000001b3)
        })
    }

    fn pattern() -> Vec<u8> {
        (0..DISC_W * DISC_H)
            .flat_map(|i| {
                [
                    (i % 251) as u8,
                    (i % 241) as u8,
                    (i % 239) as u8,
                    (i % 7 * 40) as u8,
                ]
            })
            .collect()
    }

    #[test]
    fn the_disc_without_a_label_photo_is_drawn_as_before() {
        // Hashes of the rendering before the label photo existed (35f7def).
        assert_eq!(fnv(disc_paint()), 0xf16ac7ba8e6710e9);
        assert_eq!(
            fnv(&disc_render(&pattern(), [0x20, 0x60, 0xa0])),
            0x52ababc3dbfce323
        );
    }

    #[test]
    fn a_label_photo_is_printed_from_the_hole_to_a_tinted_edge() {
        let d = disc();
        assert_eq!(
            2.0 * d.outer + 2.0,
            DISC_W as f32,
            "the photo spans the disc"
        );
        let label = solid(DISC_W, DISC_H, [10, 20, 30]);
        let rgba = disc_render_photo(&label, NEUTRAL);
        let px = |x: u32, y: u32| {
            let i = ((y * DISC_W + x) * 4) as usize;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        let (cx, cy) = (DISC_W / 2, DISC_H / 2);
        assert_eq!(px(cx, cy)[3], 0, "the hole is see-through");
        assert_eq!(px(cx + d.hole as u32 - 1, cy)[3], 0, "up to its edge");
        // Just past hole + 1, on the horizontal (no sheen there to speak of): the print itself.
        let near = px(cx + (d.hole + 2.0) as u32, cy);
        assert_eq!(near[3], 255);
        assert!(
            near[0] < 40 && near[2] < 60,
            "the print, not silver: {near:?}"
        );
        // No silver hub nor dark ring between the hole and the old print start.
        let mid = px(cx + (d.outer * 0.30) as u32, cy);
        assert!(mid[0] < 30, "printed under the old hub: {mid:?}");
        let ring = px(cx + (d.outer * 0.40) as u32, cy);
        assert!(ring[0] >= 10 && ring[2] >= 30, "no dark ring: {ring:?}");
        // The outermost whole pixel is tinted towards the light edge.
        let edge = px(cx + d.outer as u32 - 1, cy);
        assert_eq!(edge[3], 255);
        assert!(edge[0] > 100 && edge[2] > 120, "tinted edge: {edge:?}");
        assert_eq!(px(0, 0)[3], 0, "the corners are empty");
    }

    #[test]
    fn a_disc_face_uses_the_photo_only_with_a_label() {
        let cart = Cart {
            platform: slot_store::Platform::Ps1,
            stem: "Game".into(),
            rom: "Games/PS1/Game.cue".into(),
            label: None,
            title: "Game".into(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let title = label_text(&cart);
        let bare = disc_face(&cart, None);
        let old = disc_render(
            &generated_disc_label(&title, DISC_W, DISC_H),
            label_colour(&title),
        );
        assert_eq!(bare.rgba, old);
        let art = pattern();
        let photo = disc_face(&cart, Some(art.clone()));
        assert_eq!(photo.rgba, disc_render_photo(&art, label_colour(&title)));
    }

    #[test]
    fn the_umd_asset_decodes_to_its_size_with_a_see_through_corner() {
        assert_eq!(umd_paint().len(), (UMD_W * UMD_H * 4) as usize);
        assert_eq!(umd_mask()[0], 0);
        assert_eq!(umd_mask()[((UMD_H / 2) * UMD_W + UMD_W / 2) as usize], 255);
    }
}
