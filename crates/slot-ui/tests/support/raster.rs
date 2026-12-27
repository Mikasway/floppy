//! A CPU stand-in for the compositor, for tests that look at a frame on any host: rects, whole
//! textures, texture parts and the quads of a game turned on the shelf, nearest-sampled and
//! alpha-blended. Turned and the game layer are not drawn.

use slot_ui::{Draw, TexId, OUT_H, OUT_W};

pub struct Raster {
    px: Vec<[f32; 3]>,
    texes: Vec<Tex>,
}

type Tex = (TexId, u32, u32, Vec<u8>);

fn texel((_, w, h, rgba): &Tex, u: f32, v: f32) -> [f32; 4] {
    let x = ((u * *w as f32) as i64).clamp(0, *w as i64 - 1) as usize;
    let y = ((v * *h as f32) as i64).clamp(0, *h as i64 - 1) as usize;
    let i = (y * *w as usize + x) * 4;
    [0, 1, 2, 3].map(|c| rgba[i + c] as f32 / 255.0)
}

impl Raster {
    pub fn new() -> Self {
        Raster {
            px: vec![[0.2, 0.3, 0.6]; (OUT_W * OUT_H) as usize],
            texes: Vec::new(),
        }
    }

    pub fn tex(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> TexId {
        let id = TexId::from_raw(100 + self.texes.len());
        self.texes.push((id, w, h, rgba));
        id
    }

    #[allow(dead_code, reason = "The shelf-list render test samples an uploaded texture directly")]
    pub fn sample(&self, tex: TexId, u: f32, v: f32) -> [f32; 4] {
        let texture = self.texes.iter().find(|t| t.0 == tex).expect("a known texture");
        texel(texture, u, v)
    }

    pub fn fill(&mut self, [x, y, w, h]: [f32; 4], mut colour: impl FnMut(f32, f32) -> [f32; 4]) {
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

    pub fn draw(&mut self, out: &[Draw]) {
        for d in out {
            match *d {
                Draw::Rect { x, y, w, h, colour } => self.fill([x, y, w, h], |_, _| colour),
                Draw::Tex { x, y, w, h, tex, alpha } => {
                    self.part([x, y, w, h], tex, alpha, |u, v| Some((u, v)));
                }
                Draw::Part { x, y, w, h, tex, alpha, uv } => {
                    self.part([x, y, w, h], tex, alpha, |u, v| Some((uv[0] + u * uv[2], uv[1] + v * uv[3])));
                }
                Draw::Quad { corners, tex, uv, alpha } => {
                    let [o, right, _, down] = corners;
                    let [xs, ys] = [0, 1].map(|i| corners.map(|c| c[i]));
                    let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min).floor();
                    let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max).ceil();
                    let [x, y, w, h] = [min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys)];
                    let (a, b) = ([right[0] - o[0], right[1] - o[1]], [down[0] - o[0], down[1] - o[1]]);
                    let area = a[0] * b[1] - a[1] * b[0];
                    self.part([x, y, w, h], tex, alpha, |u, v| {
                        let p = [x + u * w - o[0], y + v * h - o[1]];
                        let (u, v) = ((p[0] * b[1] - p[1] * b[0]) / area, (a[0] * p[1] - a[1] * p[0]) / area);
                        let inside = (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v);
                        inside.then_some((uv[0] + u * uv[2], uv[1] + v * uv[3]))
                    });
                }
                _ => {}
            }
        }
    }

    /// `at` says where in the texture each place of the rect is, or that it has nothing there. The
    /// texture is looked for once: per pixel, it took seconds a frame.
    fn part(&mut self, rect: [f32; 4], tex: TexId, alpha: f32, at: impl Fn(f32, f32) -> Option<(f32, f32)>) {
        let from = self.texes.iter().position(|t| t.0 == tex).expect("a known texture");
        let texes = std::mem::take(&mut self.texes);
        self.fill(rect, |u, v| {
            at(u, v).map_or([0.0; 4], |(u, v)| {
                let s = texel(&texes[from], u, v);
                [s[0], s[1], s[2], s[3] * alpha]
            })
        });
        self.texes = texes;
    }

    pub fn rgba8(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| {
                [p[0], p[1], p[2]]
                    .map(|c| (c * 255.0).round() as u8)
                    .into_iter()
                    .chain([255])
            })
            .collect()
    }
}

/// Writes a frame to `$SCRATCH_PNG_DIR/<name>.png` when that is set.
pub fn write_png(px: &[u8], name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}
