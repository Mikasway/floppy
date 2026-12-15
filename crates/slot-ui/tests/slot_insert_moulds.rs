//! A home console cart drawn on its console's tallest canvas (a Mega Drive cart on Virtua
//! Racing's, a Master System cart on the Mark III's) goes into the slot as far as a GBA cart
//! does and shows as much of itself above it, rather than vanishing into the slot with its
//! transparent top band. Drawn on the CPU so it runs on every host.

use slot_store::{Cart, Platform};
use slot_ui::{
    cart_box, cart_face, slot_back, slot_front, Canvas, Draw, SlotChrome, TexId, OUT_H, OUT_W,
    SLOT_H, SLOT_W,
};

struct Raster {
    px: Vec<[f32; 3]>,
    texes: Vec<(TexId, u32, u32, Vec<u8>)>,
}

impl Raster {
    fn new() -> Self {
        Raster {
            px: vec![[0.2, 0.3, 0.6]; (OUT_W * OUT_H) as usize],
            texes: Vec::new(),
        }
    }

    fn tex(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> TexId {
        let id = TexId::from_raw(100 + self.texes.len());
        self.texes.push((id, w, h, rgba));
        id
    }

    fn sample(&self, tex: TexId, u: f32, v: f32) -> [f32; 4] {
        let (_, w, h, rgba) = self.texes.iter().find(|t| t.0 == tex).expect("a known texture");
        let x = ((u * *w as f32) as i64).clamp(0, *w as i64 - 1) as usize;
        let y = ((v * *h as f32) as i64).clamp(0, *h as i64 - 1) as usize;
        let i = (y * *w as usize + x) * 4;
        [0, 1, 2, 3].map(|c| rgba[i + c] as f32 / 255.0)
    }

    fn fill(&mut self, [x, y, w, h]: [f32; 4], mut colour: impl FnMut(f32, f32) -> [f32; 4]) {
        let (x0, y0) = (x.round().max(0.0) as i64, y.round().max(0.0) as i64);
        let x1 = ((x + w).round() as i64).min(OUT_W as i64);
        let y1 = ((y + h).round() as i64).min(OUT_H as i64);
        for py in y0..y1 {
            for px in x0..x1 {
                let c = colour((px as f32 + 0.5 - x) / w, (py as f32 + 0.5 - y) / h);
                let d = &mut self.px[(py * OUT_W as i64 + px) as usize];
                for k in 0..3 {
                    d[k] = d[k] * (1.0 - c[3]) + c[k] * c[3];
                }
            }
        }
    }

    fn draw(&mut self, out: &[Draw]) {
        for d in out {
            match *d {
                Draw::Rect { x, y, w, h, colour } => self.fill([x, y, w, h], |_, _| colour),
                Draw::Tex { x, y, w, h, tex, alpha } => {
                    let mut buf = Vec::new();
                    self.fill([x, y, w, h], |u, v| {
                        buf.push((u, v));
                        [0.0; 4]
                    });
                    let cols: Vec<_> = buf
                        .iter()
                        .map(|&(u, v)| {
                            let s = self.sample(tex, u, v);
                            [s[0], s[1], s[2], s[3] * alpha]
                        })
                        .collect();
                    let mut it = cols.into_iter();
                    self.fill([x, y, w, h], |_, _| it.next().unwrap());
                }
                Draw::Part { x, y, w, h, tex, alpha, uv } => {
                    let mut buf = Vec::new();
                    self.fill([x, y, w, h], |u, v| {
                        buf.push((u, v));
                        [0.0; 4]
                    });
                    let cols: Vec<_> = buf
                        .iter()
                        .map(|&(u, v)| {
                            let s = self.sample(tex, uv[0] + u * uv[2], uv[1] + v * uv[3]);
                            [s[0], s[1], s[2], s[3] * alpha]
                        })
                        .collect();
                    let mut it = cols.into_iter();
                    self.fill([x, y, w, h], |_, _| it.next().unwrap());
                }
                _ => {}
            }
        }
    }

    fn rgba8(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]].map(|c| (c * 255.0).round() as u8).into_iter().chain([255]))
            .collect()
    }
}

fn cart(platform: Platform, stem: &str) -> Cart {
    Cart {
        platform,
        stem: stem.into(),
        rom: format!("Games/{stem}.bin").into(),
        label: None,
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn carts() -> Vec<(&'static str, Cart)> {
    vec![
        ("gba", cart(Platform::Gba, "Emerald")),
        ("snes", cart(Platform::Snes, "Super Mario World (Europe)")),
        ("nes", cart(Platform::Nes, "Gradius (USA)")),
        ("famicom", cart(Platform::Nes, "Gradius (Japan)")),
        ("md", cart(Platform::Md, "Sonic the Hedgehog (USA, Europe)")),
        ("md-jp", cart(Platform::Md, "Sonic the Hedgehog (Japan)")),
        ("sms", cart(Platform::Sms, "Alex Kidd in Miracle World (USA, Europe)")),
        ("gg", cart(Platform::Gg, "Sonic the Hedgehog (World)")),
    ]
}

/// The rows the cart shows on, against the same frame with a see-through face.
fn frame(c: &Cart, seat: f32, see_through: bool, name: Option<&str>) -> Vec<u8> {
    let mut r = Raster::new();
    let face = cart_face(c);
    let (w, _) = cart_box(c.platform);
    let rgba = match see_through {
        true => vec![0; face.rgba.len()],
        false => face.rgba,
    };
    let tex = r.tex(face.w, face.h, rgba);
    let slot = Some((
        r.tex(SLOT_W, SLOT_H, slot_back().to_vec()),
        r.tex(SLOT_W, SLOT_H, slot_front().to_vec()),
    ));
    let mut out = Vec::new();
    SlotChrome {
        cart: c,
        face: Some(tex),
        rest: (OUT_W - w) as f32 / 2.0,
        scale: 1.0,
        seat,
        alert: None,
        dim: 0.0,
        screen: 0.0,
        game: false,
        over: true,
        behind: [None, None],
        slot,
        canvas: Canvas::FRAMED,
    }
    .draw(&mut out);
    r.draw(&out);
    let px = r.rgba8();
    if let (Some(name), Ok(dir)) = (name, std::env::var("SCRATCH_PNG_DIR")) {
        let file = std::fs::File::create(format!("{dir}/{name}.png")).expect("create png");
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    px
}

fn shown_rows(c: &Cart, seat: f32, name: &str) -> Option<(usize, usize)> {
    let px = frame(c, seat, false, Some(name));
    let empty = frame(c, seat, true, None);
    let w = OUT_W as usize;
    let mut rows = (0..OUT_H as usize).filter(|y| {
        (0..w).any(|x| {
            let i = (y * w + x) * 4;
            (0..3).any(|k| px[i + k].abs_diff(empty[i + k]) > 8)
        })
    });
    let first = rows.next()?;
    Some((first, rows.next_back().unwrap_or(first)))
}

#[test]
fn every_home_mould_seats_as_deep_and_shows_as_much_as_a_gba_cart() {
    let beats = [("0", 0.0), ("1", 0.25), ("2", 0.42), ("3", 0.55), ("4", 0.80), ("5", 1.0)];
    let mut seated = Vec::new();
    let mut wrong = Vec::new();
    for (name, c) in carts() {
        for (beat, seat) in beats {
            match shown_rows(&c, seat, &format!("insert-{name}-{beat}")) {
                None => wrong.push(format!("{name} at seat {seat}: not on the screen at all")),
                Some((top, bottom)) if seat == 1.0 => {
                    seated.push((name, top as f32, bottom as f32))
                }
                Some(_) => {}
            }
        }
    }
    let gba = seated[0];
    for (name, top, bottom) in &seated[1..] {
        if (top - gba.1).abs() >= 1.5 || ((bottom - top) - (gba.2 - gba.1)).abs() >= 1.5 {
            wrong.push(format!(
                "{name} seats on rows {top}..{bottom}, the GBA cart on {}..{}",
                gba.1, gba.2
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
