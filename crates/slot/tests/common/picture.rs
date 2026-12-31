//! A screen as it is drawn, for the files that look at one: the app's own pictures, the frame and
//! its .png. Taken in by its path, by the tests that need it.
#![allow(dead_code)]

use slot::app::App;
use slot::search_faces::Pictures;
use slot_gfx::{Draw, OUT_H, OUT_W};
use slot_ui::{
    quick_description_face,
    footer_ink, hud_word, quick_label_cuts, quick_label_face, quick_legend_faces, quick_name_pointer_face,
    quick_pointer_face, quick_value_face, QuickMenuFaces, QuickRow, QuickValue, TexId, UndoFace,
};

use crate::raster::Raster;

pub fn up(raster: &mut Raster, f: UndoFace) -> (TexId, u32, u32) {
    (raster.tex(f.w, f.h, f.rgba), f.w, f.h)
}

/// The app's pictures, as the frontend hands them.
pub fn dress(a: &mut App, r: &mut Raster, size: (u32, u32), pixel: bool) {
    dress_with_pages(a, r, size, pixel, &[]);
}

pub fn dress_with_pages(a: &mut App, r: &mut Raster, (w, h): (u32, u32), pixel: bool, extra: &[&[QuickRow]]) {
    let ground = slot_ui::blur_background_at(w, h).expect("a ground");
    let ground = r.tex(w, h, ground);
    a.set_ground(ground);
    a.set_blur(ground);
    a.set_wallpaper(ground);
    a.set_ground_width(w);
    let (back, front) = match pixel {
        true => (slot_ui::slot_back(), slot_ui::slot_front()),
        false => (slot_ui::slot_back(), slot_ui::slot_front()),
    };
    let [back, front] = [back, front].map(|p| r.tex(OUT_W, p.len() as u32 / 4 / OUT_W, p.to_vec()));
    a.set_slot_faces(back, front);
    let labels = QuickRow::ALL.iter().map(|row| {
        let pages = [
            &QuickRow::MAIN[..],
            &QuickRow::GENERAL,
            &QuickRow::SYSTEM,
            &QuickRow::NETWORK,
            &QuickRow::SYNC,
            &QuickRow::PLAY,
            &QuickRow::MORE,
        ];
        match pages.iter().chain(extra).any(|page| page.contains(row)) {
            true => [false, true].map(|lit| up(r, quick_label_face(*row, lit))),
            false => [(TexId::from_raw(1), 1, 1); 2],
        }
    });
    let labels = labels.collect();
    let mut legend = |light| {
        quick_legend_faces(footer_ink(light)).map(|f| {
            let (tex, w, _) = up(r, f);
            (tex, w)
        })
    };
    let [legend, legend_light] = [legend(false), legend(true)];
    let none = (TexId::from_raw(1), 1, 1);
    let values = QuickValue::ALL
        .map(|v| [false, true].map(|lit| up(r, quick_value_face(v.text(), lit))))
        .to_vec();
    a.set_quick_menu_faces(QuickMenuFaces {
        labels,
        label_cuts: QuickRow::ALL.iter().map(|row| quick_label_cuts(*row)).collect(),
        pointer: up(r, quick_pointer_face()),
        values,
        legend,
        legend_light,
        descriptions: [
                quick_description_face(&["Supports single button and MENU+button."]),
                quick_description_face(&["Supports single button and two button chords."]),
        ].map(|f| up(r, f)),
        language_heading: none,
        name_pointer: up(r, quick_name_pointer_face()),
    });
    let ink = footer_ink(false);
    let (clock, w, _) = up(r, hud_word("21:48", ink));
    a.set_shelf_clock_face(clock, w);
    let (percent, w, _) = up(r, hud_word("76%", ink));
    a.set_battery_percent_face(percent, w);
}

impl Pictures for Raster {
    fn put(&mut self, _old: Option<TexId>, face: &UndoFace) -> TexId {
        self.tex(face.w, face.h, face.rgba.clone())
    }
}

/// The frame, in tiles of the size the raster draws.
pub fn shoot(r: &mut Raster, out: &[Draw], (w, h): (u32, u32)) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for top in (0..h).step_by(OUT_H as usize) {
        for left in (0..w).step_by(OUT_W as usize) {
            let moved: Vec<Draw> = out
                .iter()
                .map(|d| shifted(d, left as f32, top as f32))
                .collect();
            r.fill([0.0, 0.0, OUT_W as f32, OUT_H as f32], |_, _| {
                [0.0, 0.0, 0.0, 1.0]
            });
            r.draw(&moved);
            let tile = r.rgba8();
            let len = (OUT_W.min(w - left) * 4) as usize;
            for y in 0..OUT_H.min(h - top) {
                let from = (y * OUT_W * 4) as usize;
                let to = (((top + y) * w + left) * 4) as usize;
                px[to..to + len].copy_from_slice(&tile[from..from + len]);
            }
        }
    }
    px
}

fn shifted(d: &Draw, left: f32, top: f32) -> Draw {
    let mut d = *d;
    if let Draw::Rect { x, y, .. } | Draw::Tex { x, y, .. } | Draw::Part { x, y, .. } = &mut d {
        *x -= left;
        *y -= top;
    }
    if let Draw::Quad { corners, .. } = &mut d {
        *corners = corners.map(|[x, y]| [x - left, y - top]);
    }
    d
}

pub fn save_png(px: &[u8], (w, h): (u32, u32), name: &str) {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let file = std::fs::File::create(format!("{dir}/{name}.png")).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}
