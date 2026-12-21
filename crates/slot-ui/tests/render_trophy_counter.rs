//! PNG renders of the wall with the trophy counter at the top right, beside the series header
//! or alone, drawn on the CPU from the same faces and draw calls the console uses. Off unless
//! `RA_PNG_DIR` names a folder; `RA_PNG_TAG` starts every file's name (`apres` by default).

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use slot_store::{Cart, Platform};
use slot_ui::i18n::{set_lang, tr, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, decode_png_bytes, draw_footer, draw_ground, draw_series_header, draw_slot_title,
    draw_trophy_plate, footer_ink, hud_word, label_text, series_emblem, series_header_face,
    slot_back, slot_front, title_line_face, trophy_plate_rect, Canvas, Draw, Emblem, Gauge,
    Printed, Shelf, TexId, UndoFace, SLOT_H, SLOT_W, SLOT_WALLPAPER_PNG,
};

/// Pixel mode is one switch for the process: the renders take turns.
static TYPE: Mutex<()> = Mutex::new(());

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

/// The width the header is set for beside a counter reaching `counter` in from the right.
fn header_room(cw: f32, counter: Option<f32>) -> f32 {
    slot_ui::series_header_room(cw, counter)
}

const LONG: &str = "Final Fantasy Crystal Chronicles Ring of Fates, Echoes of Time and My Life as a King";

/// A scene: its name, the shelf's header (name and emblem) if any, the games, the count.
type Scene = (&'static str, Option<(String, Option<Emblem>)>, [&'static str; 3], (u32, u32));

fn scenes() -> Vec<Scene> {
    let ff = ["Final Fantasy I & II - Dawn of Souls", "Final Fantasy IV Advance", "Final Fantasy Tactics Advance"];
    vec![
        ("ff-12-38", Some(("Final Fantasy".into(), series_emblem("Final Fantasy"))), ff, (12, 38)),
        ("nom-long-7-112", Some((LONG.into(), Some(Emblem::FinalFantasy))), ff, (7, 112)),
        (
            "termines-38-38",
            Some((tr("Completed").into_owned(), Some(Emblem::Finished))),
            ["Metroid Fusion", "Advance Wars", "Golden Sun"],
            (38, 38),
        ),
        ("sans-entete-0-38", None, ["Metroid Fusion", "Advance Wars", "Golden Sun"], (0, 38)),
        ("sans-entete-12-38", None, ["Metroid Fusion", "Advance Wars", "Golden Sun"], (12, 38)),
        ("sans-entete-38-38", None, ["Metroid Fusion", "Advance Wars", "Golden Sun"], (38, 38)),
        ("sans-entete-7-112", None, ["Metroid Fusion", "Advance Wars", "Golden Sun"], (7, 112)),
    ]
}

fn wall(canvas: Canvas, scene: &Scene, light: bool) -> (Vec<u8>, u32, u32) {
    let (_, header, games, (unlocked, total)) = scene;
    let games = carts(games);
    let mut faces = Faces(Vec::new());
    let mut out = Vec::new();
    let (paper, pw, ph) = decode_png_bytes(SLOT_WALLPAPER_PNG).unwrap();
    let paper = faces.add(pw, ph, paper);
    draw_ground(canvas, Some((paper, pw)), &mut out);
    let below = label_text(&games[1]);
    let mut shelf = Shelf::new(games);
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
    let (tex, w, h) = faces.face(title_line_face(&below));
    draw_slot_title(canvas, Printed::new(tex, w), h, 1.0, &mut out);
    let plate = faces.face(slot_ui::trophy_plate_face(*unlocked, *total, None));
    if let Some((name, emblem)) = header {
        let counter = canvas.w - trophy_plate_rect(canvas, plate)[0];
        let face = faces.face(series_header_face(name, *emblem, header_room(canvas.w, Some(counter))));
        draw_series_header(canvas, Some(face), 1.0, &mut out);
    }
    let ink = footer_ink(light);
    let (clock, cw, _) = faces.face(hud_word("11:56", ink));
    let gauge = Gauge {
        battery: None,
        percent: Printed::default(),
        display: Default::default(),
    };
    draw_footer(canvas, gauge, None, Printed::new(clock, cw), ink, &mut out);
    draw_trophy_plate(canvas, Some(plate), &mut out);
    (raster(&out, &faces, canvas), canvas.w as u32, canvas.h as u32)
}

#[test]
fn render_the_wall_with_the_trophy_counter() {
    let Ok(dir) = std::env::var("RA_PNG_DIR") else {
        return;
    };
    let tag = std::env::var("RA_PNG_TAG").unwrap_or_else(|_| "apres".into());
    // A plain name only: it starts every file's name in the folder.
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    assert!(!tag.is_empty() && tag.chars().all(plain), "RA_PNG_TAG {tag:?}: letters, digits, - and _ only");
    let _turn = TYPE.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    set_lang(Lang::Fr);
    for pixel in [false, true] {
        set_pixel(pixel);
        let look = if pixel { "pixel" } else { "classique" };
        for light in [false, true] {
            let theme = if light { "clair" } else { "sombre" };
            for scene in scenes() {
                for cw in [720.0, 640.0] {
                    let canvas = Canvas { w: cw, h: 480.0 };
                    let (png, w, h) = wall(canvas, &scene, light);
                    let file = format!("{tag}-{}-{look}-{theme}-{}.png", scene.0, cw as u32);
                    write_png(&dir.join(file), &png, w, h);
                }
            }
        }
    }
    set_pixel(false);
}
