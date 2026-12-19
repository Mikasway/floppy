//! PNG renders of the screens pixel mode letters, drawn on the CPU from the same faces and draw
//! calls the console uses: the shelf (a short, a long and a very long title), the main menu, a
//! settings page with values (720 and 640 wide), the in-game menu, the power-down screen, a
//! message, the keyboard an automatic collection's header and the Custom shell's colour digits.
//!
//! `cargo run -p slot-ui --example render_lettering -- <folder> [prefix]` writes
//! `<prefix>-<screen>-<lang>.png` (prefix `shot` by default), the language `SLOT_LANG`'s.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::i18n::{lang, set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    cart_face, decode_png_bytes, default_background, draw_empty_slot, draw_footer, draw_ground,
    draw_keyboard, draw_keyboard_legends, draw_series_header, draw_slot_title, footer_ink,
    hud_word, keyboard_faces, menu_detail_face, menu_face, quick_description_face,
    quick_label_face, quick_legend_faces, quick_pointer_face, quick_value_face, series_emblem,
    series_header_face, slot_back, slot_front, title_line_face, toast_face, toast_rect, Canvas,
    Draw, Gauge, Keyboard, Layout, MenuGround, Printed, QuickMenu, QuickMenuFaces, QuickRow,
    QuickValue, Shelf, TexId, Toast, UndoFace, SLOT_H, SLOT_W, SLOT_WALLPAPER_PNG,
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
        let i = (0..self.0.len())
            .find(|&i| TexId::from_raw(i) == tex)
            .unwrap();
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
                fill(&mut px, cw, ch, [x, y, w, h], |_, _| colour);
                continue;
            }
            Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha,
            } => (x, y, w, h, tex, alpha, [0.0, 0.0, 1.0, 1.0]),
            Draw::Part {
                x,
                y,
                w,
                h,
                tex,
                alpha,
                uv,
            } => (x, y, w, h, tex, alpha, uv),
            _ => continue,
        };
        let (tw, th, rgba) = faces.get(tex);
        if *tw == 0 || *th == 0 {
            continue;
        }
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
        .flat_map(|c| {
            [c[0], c[1], c[2]]
                .map(|v| (v * 255.0).round() as u8)
                .into_iter()
                .chain([255])
        })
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
    let (x1, y1) = (
        ((x + w).round() as i64).min(cw),
        ((y + h).round() as i64).min(ch),
    );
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

const CANVAS: Canvas = Canvas { w: 720.0, h: 480.0 };
/// The 640 by 480 screens' canvas.
const NARROW: Canvas = Canvas { w: 640.0, h: 480.0 };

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

fn wall(faces: &mut Faces, out: &mut Vec<Draw>, title: &str, header: Option<UndoFace>) {
    let (paper, pw, ph) = decode_png_bytes(SLOT_WALLPAPER_PNG).unwrap();
    let paper = faces.add(pw, ph, paper);
    draw_ground(CANVAS, Some((paper, pw)), out);
    let mut shelf = Shelf::new(carts(&["Metroid Fusion", "Golden Sun", "Advance Wars"]));
    let ids = shelf.carts.iter().map(|c| {
        let f = cart_face(c);
        faces.add(f.w, f.h, f.rgba)
    });
    let ids = ids.collect();
    shelf.set_faces(ids);
    shelf.index = 1;
    shelf.update(10.0);
    let slot = (
        faces.add(SLOT_W, SLOT_H, slot_back().to_vec()),
        faces.add(SLOT_W, SLOT_H, slot_front().to_vec()),
    );
    shelf.draw(CANVAS, 0.0, Some(slot), out);
    let (tex, w, h) = faces.face(title_line_face(title));
    draw_slot_title(CANVAS, Printed::new(tex, w), h, 1.0, out);
    if let Some(face) = header {
        let face = faces.face(face);
        draw_series_header(CANVAS, Some(face), 1.0, out);
    }
    footer(faces, out);
}

fn footer(faces: &mut Faces, out: &mut Vec<Draw>) {
    let ink = footer_ink(false);
    let (clock, cw, _) = faces.face(hud_word("20:12", ink));
    let gauge = Gauge {
        battery: None,
        percent: Printed::default(),
        display: Default::default(),
    };
    draw_footer(CANVAS, gauge, None, Printed::new(clock, cw), ink, out);
}

fn ground(faces: &mut Faces) -> Option<MenuGround> {
    default_background().map(|g| MenuGround {
        tex: faces.add(720, 480, g.to_vec()),
        w: 720,
        tint: 0.0,
    })
}

fn menu_faces(faces: &mut Faces) -> QuickMenuFaces {
    let labels = QuickRow::ALL
        .iter()
        .map(|r| [false, true].map(|lit| faces.face(quick_label_face(*r, lit))))
        .collect();
    let values = QuickValue::ALL
        .iter()
        .map(|v| [false, true].map(|lit| faces.face(quick_value_face(v.text(), lit))))
        .collect();
    let pointer = faces.face(quick_pointer_face());
    let mut legend = |ink| {
        quick_legend_faces(ink).map(|f| {
            let (t, w, _) = faces.face(f);
            (t, w)
        })
    };
    let (legend, legend_light) = (legend(footer_ink(false)), legend(footer_ink(true)));
    let descriptions = [
        faces.face(quick_description_face(&[
            "Supports single button and MENU+button.",
        ])),
        faces.face(quick_description_face(&[
            "Supports single button and two button chords.",
        ])),
    ];
    QuickMenuFaces {
        labels,
        pointer,
        values,
        legend,
        legend_light,
        descriptions,
    }
}

fn menu(
    faces: &mut Faces,
    out: &mut Vec<Draw>,
    row: QuickRow,
    over_game: bool,
    values: &[(QuickRow, QuickValue)],
    canvas: Canvas,
) {
    let mf = menu_faces(faces);
    let ground = ground(faces);
    if over_game {
        // A game's picture under the menu: a warm flat colour with a lighter band.
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: 720.0,
            h: 480.0,
            colour: [0.35, 0.23, 0.16, 1.0],
        });
        out.push(Draw::Rect {
            x: 0.0,
            y: 300.0,
            w: 720.0,
            h: 180.0,
            colour: [0.25, 0.45, 0.3, 1.0],
        });
    }
    let mut vals = [None; QuickRow::ALL.len()];
    for (r, v) in values {
        vals[r.index()] = Some(*v);
    }
    let qm = QuickMenu {
        row,
        hidden: &[],
        values: vals,
        clock: None,
        wallpaper: None,
        networks: None,
        romm: [None; 4],
        sync: [None; 3],
        kid_shelf: None,
        nickname: None,
        ra: None,
        boot_screen: None,
        faces: Some(&mf),
        ground,
        palette: None,
        gba_bezel: None,
        gb_bezel: None,
        gbc_bezel: None,
        bezel: None,
        gba_overlay: None,
        gb_overlay: None,
        gbc_overlay: None,
        overlay: None,
        bound: None,
        description: None,
        over_game,
        footer_top: 480.0,
        canvas,
    };
    qm.draw(out);
}

/// The Custom shell's colour code as studio_view.rs lays it out (boxes 58 tall, faces 9 under
/// their top, the third digit chosen) and as frontend.rs letters it.
fn digits(faces: &mut Faces, out: &mut Vec<Draw>) {
    out.push(Draw::Rect {
        x: 0.0,
        y: 0.0,
        w: 720.0,
        h: 480.0,
        colour: [0.14, 0.14, 0.16, 1.0],
    });
    let (step, box_w, box_h, y) = (50.0, 42.0, 58.0, 200.0);
    let x0 = (720.0 - 6.0 * step) / 2.0;
    for (i, d) in ["1", "A", "F", "0", "4", "C"].into_iter().enumerate() {
        let x = x0 + i as f32 * step;
        let on = i == 2;
        let colour = if on {
            [0.957, 0.945, 0.918, 1.0]
        } else {
            [0.0, 0.0, 0.0, 0.35]
        };
        out.push(Draw::Rect {
            x,
            y,
            w: box_w,
            h: box_h,
            colour,
        });
        let face = match on {
            true => digit_on(d),
            false => menu_face(d),
        };
        let (tex, w, h) = faces.face(face);
        out.push(Draw::Tex {
            x: (x + box_w / 2.0 - w as f32 / 2.0).floor(),
            y: y + 9.0,
            w: w as f32,
            h: h as f32,
            tex,
            alpha: 1.0,
        });
    }
}

fn digit_on(d: &str) -> UndoFace {
    slot_ui::menu_face_ink(d, [0x1c, 0x1a, 0x18])
}

fn centred(faces: &mut Faces, out: &mut Vec<Draw>, f: UndoFace, cy: f32) {
    let (tex, w, h) = faces.face(f);
    out.push(Draw::Tex {
        x: CANVAS.centred(w as f32).floor(),
        y: (cy - h as f32 / 2.0).round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

fn screen(name: &str) -> (Vec<u8>, u32, u32) {
    let mut faces = Faces(Vec::new());
    let mut out = Vec::new();
    match name {
        "etagere-court" => wall(&mut faces, &mut out, "Metroid Fusion", None),
        "etagere-long" => wall(
            &mut faces,
            &mut out,
            "Final Fantasy I & II - Dawn of Souls",
            None,
        ),
        "etagere-tres-long" => wall(
            &mut faces,
            &mut out,
            "\u{c9}dition fran\u{e7}aise : \u{e7}a, The Legend of Zelda, A Link to the Past & Four Swords",
            None,
        ),
        "menu-principal" => menu(&mut faces, &mut out, QuickRow::MAIN[0], false, &[], CANVAS),
        "menu-reglages" | "menu-reglages-640" => {
            let canvas = match name {
                "menu-reglages" => CANVAS,
                _ => NARROW,
            };
            let page = QuickRow::GENERAL;
            let vals: Vec<_> = page
                .iter()
                .enumerate()
                .map(|(i, r)| (*r, QuickValue::ALL[(i * 7) % QuickValue::ALL.len()]))
                .collect();
            menu(&mut faces, &mut out, page[1], false, &vals, canvas);
            let (w, h) = (canvas.w as u32, canvas.h as u32);
            return (raster(&out, &faces, canvas), w, h);
        }
        "menu-rapide" => menu(&mut faces, &mut out, QuickRow::States, true, &[], CANVAS),
        "extinction" => {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: 720.0,
                h: 480.0,
                colour: [0.0, 0.0, 0.0, 1.0],
            });
            centred(&mut faces, &mut out, menu_face("Powering Down"), 240.0);
        }
        "invite-reparer" => {
            let g = ground(&mut faces);
            slot_ui::draw_menu_ground(CANVAS, g, &mut out);
            centred(
                &mut faces,
                &mut out,
                menu_face("Repair the SD card?"),
                200.0,
            );
            centred(
                &mut faces,
                &mut out,
                menu_detail_face("Floppy restarts when it is done."),
                244.0,
            );
        }
        "message" => {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: 720.0,
                h: 480.0,
                colour: [0.35, 0.23, 0.16, 1.0],
            });
            let t = Toast::StateSaved;
            let f = toast_face(t);
            let (x, y, w, h) = toast_rect(CANVAS, t);
            let tex = faces.add(f.w, f.h, f.rgba);
            out.push(Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha: 1.0,
            });
        }
        "clavier" => {
            let kb = Keyboard::new(
                Layout::General,
                "Network Name",
                Some("HOME"),
                "Livebox-2C8F",
            );
            let g = ground(&mut faces);
            let tex = keyboard_faces(&kb, CANVAS).upload(|f| faces.add(f.w, f.h, f.rgba.clone()));
            draw_keyboard(CANVAS, g, &tex, &kb, &mut out);
            let slot = (
                faces.add(SLOT_W, SLOT_H, slot_back().to_vec()),
                faces.add(SLOT_W, SLOT_H, slot_front().to_vec()),
            );
            draw_empty_slot(CANVAS, Some(slot), &mut out);
            draw_keyboard_legends(CANVAS, &tex, &mut out);
        }
        "coque-perso-chiffres" => digits(&mut faces, &mut out),
        "entete-serie" => {
            let header = series_header_face(
                "The Legend of Zelda",
                series_emblem("The Legend of Zelda"),
                720.0,
            );
            wall(&mut faces, &mut out, "Zelda - The Minish Cap", Some(header));
        }
        _ => unreachable!(),
    }
    (raster(&out, &faces, CANVAS), 720, 480)
}

const SCREENS: [&str; 13] = [
    "coque-perso-chiffres",
    "etagere-court",
    "etagere-long",
    "etagere-tres-long",
    "menu-principal",
    "menu-reglages",
    "menu-reglages-640",
    "menu-rapide",
    "extinction",
    "invite-reparer",
    "message",
    "clavier",
    "entete-serie",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args
        .next()
        .expect("usage: render_lettering <folder> [prefix]");
    let prefix = args.next().unwrap_or_else(|| "shot".into());
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    set_pixel(true);
    // SLOT_LANG has the last word over this: run once per language.
    set_lang(Lang::En);
    let tongue = match lang() {
        Lang::Fr => "fr",
        Lang::En => "en",
    };
    for name in SCREENS {
        let (px, w, h) = screen(name);
        write_png(
            &dir.join(format!("{prefix}-{name}-{tongue}.png")),
            &px,
            w,
            h,
        );
    }
    set_pixel(false);
}
