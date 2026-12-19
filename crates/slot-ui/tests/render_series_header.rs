//! PNG renders of the wall on an automatic collection's shelf, before and after its header,
//! drawn on the CPU from the same faces and draw calls the console uses: the default wallpaper,
//! the row of carts (plain labels: no label art on the host), the slot's bitmaps, the line below and the
//! clock. Off unless `SERIES_PNG_DIR` names a folder; the language is `SLOT_LANG`'s.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::i18n::{lang, set_lang, tr, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, decode_png_bytes, slot_back, slot_front, draw_footer, draw_ground, draw_series_header, draw_slot_title,
    footer_ink, hud_word, label_text, series_emblem, series_header_face, title_line_face, Canvas,
    Draw, Emblem, Gauge, Printed, Shelf, TexId, UndoFace, SLOT_H, SLOT_WALLPAPER_PNG, SLOT_W,
};

struct Faces(Vec<(u32, u32, Vec<u8>)>);

impl Faces {
    fn add(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> TexId {
        self.0.push((w, h, rgba));
        TexId::from_raw(self.0.len() - 1)
    }

    fn face(&mut self, f: UndoFace) -> (TexId, u32, u32) {
        let (w, h) = (f.w, f.h);
        (self.add(w, h, f.rgba), w, h)
    }

    fn get(&self, tex: TexId) -> &(u32, u32, Vec<u8>) {
        let i = (0..self.0.len()).find(|&i| TexId::from_raw(i) == tex).unwrap();
        &self.0[i]
    }
}

/// Rects, whole textures and texture parts, nearest-sampled and alpha-blended.
fn raster(list: &[Draw], faces: &Faces, canvas: Canvas) -> Vec<u8> {
    let (cw, ch) = (canvas.w as i64, canvas.h as i64);
    let mut px = vec![[0f32; 3]; (cw * ch) as usize];
    for d in list {
        let (x, y, w, h, tex, alpha, uv) = match *d {
            Draw::Rect { x, y, w, h, colour } => {
                let c = colour;
                fill(&mut px, cw, ch, [x, y, w, h], |_, _| c);
                continue;
            }
            Draw::Tex { x, y, w, h, tex, alpha } => (x, y, w, h, tex, alpha, [0.0, 0.0, 1.0, 1.0]),
            Draw::Part { x, y, w, h, tex, alpha, uv } => (x, y, w, h, tex, alpha, uv),
            _ => continue,
        };
        let (tw, th, rgba) = faces.get(tex);
        fill(&mut px, cw, ch, [x, y, w, h], |u, v| {
            let (u, v) = (uv[0] + u * uv[2], uv[1] + v * uv[3]);
            let sx = ((u * *tw as f32) as i64).clamp(0, *tw as i64 - 1) as usize;
            let sy = ((v * *th as f32) as i64).clamp(0, *th as i64 - 1) as usize;
            let i = (sy * *tw as usize + sx) * 4;
            let c = [0, 1, 2, 3].map(|k| rgba[i + k] as f32 / 255.0);
            [c[0], c[1], c[2], c[3] * alpha]
        });
    }
    px.iter()
        .flat_map(|c| [c[0], c[1], c[2]].map(|v| (v * 255.0).round() as u8).into_iter().chain([255]))
        .collect()
}

fn fill(
    px: &mut [[f32; 3]],
    cw: i64,
    ch: i64,
    [x, y, w, h]: [f32; 4],
    mut colour: impl FnMut(f32, f32) -> [f32; 4],
) {
    let (x0, y0) = (x.round().max(0.0) as i64, y.round().max(0.0) as i64);
    let (x1, y1) = (((x + w).round() as i64).min(cw), ((y + h).round() as i64).min(ch));
    for py in y0..y1 {
        for pxx in x0..x1 {
            let c = colour((pxx as f32 + 0.5 - x) / w, (py as f32 + 0.5 - y) / h);
            let d = &mut px[(py * cw + pxx) as usize];
            for k in 0..3 {
                d[k] = d[k] * (1.0 - c[3]) + c[k] * c[3];
            }
        }
    }
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn carts(stems: &[&str]) -> Vec<Cart> {
    stems
        .iter()
        .map(|stem| Cart {
            platform: Platform::Gba,
            stem: (*stem).to_string(),
            rom: format!("Games/GBA/{stem}.gba").into(),
            label: None,
            code: String::new(),
            shell: None,
            title: stem.to_uppercase(),
            tags: Vec::new(),
        })
        .collect()
}

/// A shelf, by its name and emblem, and its games (the second one selected).
fn shelves() -> Vec<(&'static str, String, Option<Emblem>, Vec<&'static str>)> {
    let finished = tr("Completed").into_owned();
    vec![
        (
            "final-fantasy",
            "Final Fantasy".into(),
            series_emblem("Final Fantasy"),
            vec!["Final Fantasy I & II - Dawn of Souls", "Final Fantasy IV Advance", "Final Fantasy Tactics Advance"],
        ),
        (
            "zelda",
            "The Legend of Zelda".into(),
            series_emblem("The Legend of Zelda"),
            vec!["The Legend of Zelda - A Link to the Past", "The Legend of Zelda - The Minish Cap", "Zelda Classic NES Series"],
        ),
        (
            "termines",
            finished,
            Some(Emblem::Finished),
            vec!["Metroid Fusion", "Advance Wars", "Golden Sun"],
        ),
        (
            "sans-embleme",
            "Golden Sun".into(),
            series_emblem("Golden Sun"),
            vec!["Golden Sun", "Golden Sun - The Lost Age", "Golden Sun - The Lost Age"],
        ),
    ]
}

fn wall(canvas: Canvas, games: &[&str], below: &str, header: Option<UndoFace>) -> (Vec<u8>, u32, u32) {
    let mut faces = Faces(Vec::new());
    let mut out = Vec::new();
    let (paper, pw, ph) = decode_png_bytes(SLOT_WALLPAPER_PNG).unwrap();
    let paper = faces.add(pw, ph, paper);
    draw_ground(canvas, Some((paper, pw)), &mut out);
    let mut shelf = Shelf::new(carts(games));
    let ids = shelf
        .carts
        .iter()
        .map(|c| {
            let f = cart_face(c);
            faces.add(f.w, f.h, f.rgba)
        })
        .collect();
    shelf.set_faces(ids);
    shelf.index = 1;
    shelf.update(10.0);
    let slot = (
        faces.add(SLOT_W, SLOT_H, slot_back().to_vec()),
        faces.add(SLOT_W, SLOT_H, slot_front().to_vec()),
    );
    shelf.draw(canvas, 0.0, Some(slot), &mut out);
    let (tex, w, _) = faces.face(title_line_face(below));
    draw_slot_title(canvas, Printed::new(tex, w), 1.0, &mut out);
    if let Some(face) = header {
        let face = faces.face(face);
        draw_series_header(canvas, Some(face), &mut out);
    }
    let ink = footer_ink(false);
    let (clock, cw, _) = faces.face(hud_word("11:56", ink));
    let gauge = Gauge {
        battery: None,
        percent: Printed::default(),
        display: Default::default(),
    };
    draw_footer(canvas, gauge, None, Printed::new(clock, cw), ink, &mut out);
    (raster(&out, &faces, canvas), canvas.w as u32, canvas.h as u32)
}

#[test]
fn render_the_wall_before_and_after_the_series_header() {
    let Ok(dir) = std::env::var("SERIES_PNG_DIR") else {
        return;
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    // SLOT_LANG has the last word over this.
    set_lang(Lang::En);
    let tongue = match lang() {
        Lang::Fr => "fr",
        Lang::En => "en",
    };
    for pixel in [false, true] {
        set_pixel(pixel);
        let look = if pixel { "pixel" } else { "classique" };
        for (slug, name, emblem, games) in shelves() {
            let title = label_text(&carts(&games)[1]);
            for cw in [720.0, 640.0] {
                let canvas = Canvas { w: cw, h: 480.0 };
                let tag = format!("{slug}-{tongue}-{look}-{}", cw as u32);
                let (before, w, h) = wall(canvas, &games, &name, None);
                write_png(&dir.join(format!("{tag}-avant.png")), &before, w, h);
                let header = series_header_face(&name, emblem, cw);
                let (after, w, h) = wall(canvas, &games, &title, Some(header));
                write_png(&dir.join(format!("{tag}-apres.png")), &after, w, h);
            }
        }
    }
    set_pixel(false);
}
