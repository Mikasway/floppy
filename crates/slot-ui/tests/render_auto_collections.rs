//! PNG renders of the Shelf menu and the Auto Collections check list, drawn on the CPU from
//! the same faces and draw lists the console uses. Off unless `AUTO_PNG_DIR` names a folder;
//! `AUTO_TAG` names the run (before / after), `AUTO_WALL` a wallpaper for the menu ground.

use std::path::Path;

use slot_gfx::{Canvas, Draw, TexId};
use slot_ui::{
    draw_empty_slot, prompt_legends, quick_label_face, quick_legend_faces, quick_pointer_face,
    quick_value_face, MenuGround, QuickMenu, QuickMenuFaces, QuickRow, QuickValue, UndoFace,
};

const FOOTER_INK: [u8; 3] = [0x36, 0x3a, 0x3a];

#[derive(Default)]
struct Faces {
    all: Vec<UndoFace>,
}

impl Faces {
    fn add(&mut self, face: UndoFace) -> (TexId, u32, u32) {
        let (w, h) = (face.w, face.h);
        self.all.push(face);
        (TexId::from_raw(self.all.len() - 1), w, h)
    }

    fn add2(&mut self, face: UndoFace) -> (TexId, u32) {
        let (t, w, _) = self.add(face);
        (t, w)
    }
}

fn get(faces: &Faces, tex: TexId) -> Option<&UndoFace> {
    (0..faces.all.len())
        .find(|&i| TexId::from_raw(i) == tex)
        .map(|i| &faces.all[i])
}

fn raster(list: &[Draw], faces: &Faces, canvas: Canvas) -> (Vec<u8>, usize, usize) {
    let (w, h) = (canvas.w as usize, canvas.h as usize);
    let mut px = vec![0u8; w * h * 4];
    for p in px.chunks_mut(4) {
        p.copy_from_slice(&[0, 0, 0, 255]);
    }
    let blend = |dst: &mut [u8], c: [f32; 3], a: f32| {
        for k in 0..3 {
            dst[k] = (c[k] * 255.0 * a + dst[k] as f32 * (1.0 - a)).round() as u8;
        }
    };
    for d in list {
        let (x, y, dw, dh, tex, alpha, uv) = match *d {
            Draw::Rect {
                x,
                y,
                w: rw,
                h: rh,
                colour,
            } => {
                let (x0, y0) = (x.round().max(0.0) as usize, y.round().max(0.0) as usize);
                let (x1, y1) = (
                    ((x + rw).round().max(0.0) as usize).min(w),
                    ((y + rh).round().max(0.0) as usize).min(h),
                );
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        let at = (yy * w + xx) * 4;
                        blend(&mut px[at..at + 4], [colour[0], colour[1], colour[2]], colour[3]);
                    }
                }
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
        let Some(face) = get(faces, tex) else {
            continue;
        };
        if face.w == 0 || face.h == 0 || face.rgba.is_empty() {
            continue;
        }
        let (cols, rows) = (dw.round() as i64, dh.round() as i64);
        for row in 0..rows {
            for col in 0..cols {
                let u = uv[0] + uv[2] * (col as f32 + 0.5) / dw;
                let v = uv[1] + uv[3] * (row as f32 + 0.5) / dh;
                let sx = ((u * face.w as f32) as u32).min(face.w - 1);
                let sy = ((v * face.h as f32) as u32).min(face.h - 1);
                let s = ((sy * face.w + sx) * 4) as usize;
                let a = face.rgba[s + 3] as f32 / 255.0 * alpha;
                let (dx, dy) = (x.round() as i64 + col, y.round() as i64 + row);
                if a <= 0.0 || dx < 0 || dy < 0 || dx >= w as i64 || dy >= h as i64 {
                    continue;
                }
                let at = (dy as usize * w + dx as usize) * 4;
                let c = [
                    face.rgba[s] as f32 / 255.0,
                    face.rgba[s + 1] as f32 / 255.0,
                    face.rgba[s + 2] as f32 / 255.0,
                ];
                blend(&mut px[at..at + 4], c, a);
            }
        }
    }
    (px, w, h)
}

fn save(path: &Path, (px, w, h): (Vec<u8>, usize, usize)) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    println!("wrote {}", path.display());
}

fn ground(faces: &mut Faces, canvas: Canvas) -> Option<MenuGround> {
    let wall = std::env::var("AUTO_WALL").ok()?;
    let rgba = slot_ui::wallpaper_face(Path::new(&wall), canvas.w as u32, canvas.h as u32)?;
    let (tex, w, _) = faces.add(UndoFace {
        rgba,
        w: canvas.w as u32,
        h: canvas.h as u32,
    });
    Some(MenuGround { tex, w, tint: 0.0 })
}

/// The footer as the menu draws it: the empty slot, B on the left, the row's A on the right.
fn footer(faces: &mut Faces, canvas: Canvas, no: &str, yes: &str, out: &mut Vec<Draw>) {
    draw_empty_slot(canvas, None, out);
    let [back, act] = prompt_legends(FOOTER_INK, no, yes);
    let y = 427.0 + canvas.h - 480.0;
    let (b, bw) = faces.add2(back);
    let (a, aw) = faces.add2(act);
    let mouth = slot_ui::MOUTH_H;
    out.push(Draw::Tex {
        x: 0.0,
        y,
        w: bw as f32,
        h: mouth,
        tex: b,
        alpha: 1.0,
    });
    let seen = aw.saturating_sub(slot_ui::HINT_EDGE) as f32;
    out.push(Draw::Tex {
        x: (canvas.w - seen).round(),
        y,
        w: aw as f32,
        h: mouth,
        tex: a,
        alpha: 1.0,
    });
}

fn menu_faces(faces: &mut Faces) -> QuickMenuFaces {
    let labels = QuickRow::ALL
        .iter()
        .map(|r| [faces.add(quick_label_face(*r, false)), faces.add(quick_label_face(*r, true))])
        .collect();
    let values = QuickValue::ALL
        .iter()
        .map(|v| {
            [
                faces.add(quick_value_face(v.text(), false)),
                faces.add(quick_value_face(v.text(), true)),
            ]
        })
        .collect();
    let pointer = faces.add(quick_pointer_face());
    let legend = quick_legend_faces(FOOTER_INK).map(|f| faces.add2(f));
    let legend_light = quick_legend_faces(FOOTER_INK).map(|f| faces.add2(f));
    let blank = faces.add(UndoFace {
        rgba: vec![0; 4],
        w: 1,
        h: 1,
    });
    QuickMenuFaces {
        labels,
        label_cuts: Vec::new(),
        pointer,
        values,
        legend,
        legend_light,
        descriptions: [blank, blank],
        language_heading: blank,
        name_pointer: blank,
    }
}

fn setup(pixel: bool) {
    slot_ui::text::set_pixel(pixel);
    let lang = match std::env::var("SLOT_LANG").as_deref() {
        Ok("fr") => slot_ui::i18n::Lang::Fr,
        _ => slot_ui::i18n::Lang::En,
    };
    slot_ui::i18n::set_lang(lang);
}

fn tag() -> String {
    std::env::var("SLOT_LANG").unwrap_or_else(|_| "en".into())
}

#[test]
fn render_shelf_menu() {
    let Ok(dir) = std::env::var("AUTO_PNG_DIR") else {
        return;
    };
    let run = std::env::var("AUTO_TAG").unwrap_or_else(|_| "after".into());
    for pixel in [false, true] {
        setup(pixel);
        let canvas = Canvas { w: 720.0, h: 480.0 };
        let mut faces = Faces::default();
        let ground = ground(&mut faces, canvas);
        let qf = menu_faces(&mut faces);
        let row = QuickRow::GENERAL
            .iter()
            .copied()
            .find(|r| r.label() == "Auto Collections")
            .unwrap_or(QuickRow::ShelfMode);
        let mut values = [None; QuickRow::ALL.len()];
        for (r, v) in [
            (QuickRow::Theme, QuickValue::Dark),
            (QuickRow::PixelMode, QuickValue::flag(pixel)),
            (QuickRow::WallpaperTint, QuickValue::Medium),
            (QuickRow::ShelfMode, QuickValue::All),
            (QuickRow::Recents, QuickValue::Show),
            (QuickRow::ShowTitles, QuickValue::Show),
            (QuickRow::KidMode, QuickValue::Off),
        ] {
            values[r.index()] = Some(v);
        }
        let wallpaper = [faces.add(quick_value_face("Shelf", false)), faces.add(quick_value_face("Shelf", true))];
        let mut out = Vec::new();
        QuickMenu {
            row,
            hidden: &[],
            off: &[],
            values,
            clock: None,
            wallpaper: Some(wallpaper),
            networks: None,
            romm: [None; 4],
            sync: [None; 3],
            kid_shelf: None,
            nickname: None,
            ra: None,
            boot_screen: None,
            faces: Some(&qf),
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
            over_game: false,
            footer_top: canvas.h,
            canvas,
        }
        .draw(&mut out);
        let act = if row.opens() { "Open" } else { "Change" };
        footer(&mut faces, canvas, "Back", act, &mut out);
        let font = if pixel { "pixel" } else { "classic" };
        let name = format!("{run}-shelf-menu-{}-{font}-720.png", tag());
        save(&Path::new(&dir).join(name), raster(&out, &faces, canvas));
    }
}

/// Every series with two games or more in `AUTO_LUDO` (a list of `CONSOLE/file` lines), by
/// name, with its count.
fn ludo_series() -> Vec<(String, usize)> {
    let Ok(path) = std::env::var("AUTO_LUDO") else {
        return vec![
            ("Castlevania".into(), 11),
            ("Final Fantasy".into(), 27),
            ("Mario".into(), 18),
        ];
    };
    let text = std::fs::read_to_string(path).unwrap();
    let games: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| {
            let (dir, file) = l.trim().split_once('/')?;
            let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
            Some((dir.to_ascii_lowercase(), stem.to_string()))
        })
        .collect();
    let mut out: Vec<(String, usize)> =
        slot_store::group_series(games.iter().map(|(d, s)| (d.as_str(), s.as_str())))
            .into_iter()
            .map(|s| (s.name.to_string(), s.games.len()))
            .collect();
    out.sort_by_cached_key(|(n, _)| (n.to_lowercase(), n.clone()));
    out
}

struct Screen<'a> {
    name: &'a str,
    selected: &'a str,
    ticked: &'a [&'a str],
}

#[test]
fn render_auto_list() {
    let Ok(dir) = std::env::var("AUTO_PNG_DIR") else {
        return;
    };
    let series = ludo_series();
    let longest = series
        .iter()
        .map(|(n, _)| n.as_str())
        .max_by_key(|n| n.len())
        .unwrap_or("Mario")
        .to_string();
    let screens = [
        Screen {
            name: "list-longest-name",
            selected: &longest,
            ticked: &[],
        },
        Screen {
            name: "list-top",
            selected: "Finished Games",
            ticked: &["Finished Games", "Castlevania"],
        },
        Screen {
            name: "list-one-checked",
            selected: "Castlevania",
            ticked: &["Castlevania"],
        },
        Screen {
            name: "list-scrolled",
            selected: "Final Fantasy",
            ticked: &["Final Fantasy", "Mario"],
        },
    ];
    for pixel in [false, true] {
        setup(pixel);
        for width in [720.0, 640.0] {
            let canvas = Canvas { w: width, h: 480.0 };
            for screen in &screens {
                let mut faces = Faces::default();
                let ground = ground(&mut faces, canvas);
                let finished = slot_ui::i18n::tr("Completed");
                let rows: Vec<(String, bool, usize)> = std::iter::once((finished.to_string(), true, 9))
                    .chain(series.iter().map(|(n, c)| (n.clone(), false, *c)))
                    .collect();
                let lines: Vec<slot_ui::CheckLine> = rows
                    .iter()
                    .map(|(name, first, count)| {
                        let label = |lit| slot_ui::quick_name_face(name, lit);
                        slot_ui::CheckLine {
                            label: [faces.add(label(false)), faces.add(label(true))],
                            cuts: slot_ui::quick_name_cuts(name),
                            count: Some([
                                faces.add(slot_ui::quick_name_face(&count.to_string(), false)),
                                faces.add(slot_ui::quick_name_face(&count.to_string(), true)),
                            ]),
                            on: Some(
                                screen.ticked.contains(&name.as_str())
                                    || (*first && screen.ticked.contains(&"Finished Games")),
                            ),
                        }
                    })
                    .collect();
                let boxes = [false, true].map(|on| {
                    [false, true].map(|lit| faces.add(slot_ui::check_box_face(on, lit)))
                });
                let selected = rows.iter().position(|r| r.0 == screen.selected).unwrap_or(0);
                let pointer = Some(faces.add(quick_pointer_face()));
                let mut out = Vec::new();
                slot_ui::CheckList {
                    lines: &lines,
                    boxes,
                    selected,
                    pointer,
                    ground,
                    canvas,
                }
                .draw(&mut out);
                footer(&mut faces, canvas, "Back", "Tick", &mut out);
                let font = if pixel { "pixel" } else { "classic" };
                let file = format!("after-{}-{}-{font}-{}.png", screen.name, tag(), width as u32);
                save(&Path::new(&dir).join(file), raster(&out, &faces, canvas));
            }
        }
    }
}
