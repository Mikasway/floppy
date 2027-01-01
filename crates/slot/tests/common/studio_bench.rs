//! The studio drawn by the whole app, for the tests that look at its rows. Needs `picture` and
//! `raster` beside it. The language is the process's: one at a time.

use crate::common::{through, tmp_root_with_carts};
use crate::picture::{dress, save_png, shoot, up};
use crate::raster::Raster;
use slot::app::{App, StudioTex};
use slot::studio::LabelKind;
use slot::studio_faces::{build, legends, Cache};
use slot::studio_view::{case_rect, layout, view, Item, Style};
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState};
use slot_ui::CartFace;
use std::path::Path;

pub const LONG: &str = "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two (Europe) (En,Fr,De)";

pub struct Bench {
    pub d: tempfile::TempDir,
    pub a: App,
    r: Raster,
    cache: Cache,
    size: (u32, u32),
}

pub fn put(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A picture of the folder `var` names, else one colour.
pub fn picture(var: &str, name: &str, (w, h): (u32, u32), rgb: [u8; 3]) -> Vec<u8> {
    if let Some(dir) = std::env::var_os(var) {
        return std::fs::read(Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&rgb.repeat((w * h) as usize)).unwrap();
    out
}

pub fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// A card with `files`, on the shelf of `key`.
pub fn bench(key: &str, files: &[(String, Vec<u8>)], fr: bool, w: u32) -> Bench {
    let d = tmp_root_with_carts(&["Zzz"]);
    for (file, bytes) in files {
        put(d.path(), file, bytes);
    }
    let language = if fr { Language::French } else { Language::English };
    let state = SlotState { clock_set: true, language_picked: true, language, ..SlotState::default() };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    a.set_panel((w, 480));
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    for (legend, glyph, word) in legends() {
        for (left, light) in [(true, false), (false, false), (true, true), (false, true)] {
            let (tex, w, _) = up(&mut r, slot_ui::studio_legend(glyph, word, slot_ui::footer_ink(light), left));
            a.set_studio_legend((legend, left, light), (tex, w));
        }
    }
    for _ in 0..12 {
        if a.shelf_key() != key {
            through(&mut a, Btn::R1);
        }
    }
    assert_eq!(a.shelf_key(), key);
    Bench { d, a, r, cache: Cache::default(), size }
}

impl Bench {
    /// What the chosen row says under its name.
    pub fn value(&self) -> Option<String> {
        view(self.a.studio().unwrap(), self.size.0 as f32).items.into_iter().find_map(|i| match i {
            Item::Text { text, style: Style::ChosenDetail, .. } => Some(text),
            _ => None,
        })
    }

    fn draw(&mut self) -> Vec<Draw> {
        let faces = build(self.a.studio_preview().unwrap(), &mut self.cache);
        let mut tex = |face: CartFace| self.r.tex(face.w, face.h, face.rgba);
        let (w, h) = (faces.bare.w, faces.bare.h);
        let faces = StudioTex {
            faces: faces.faces.into_iter().map(|(kind, face)| (kind, tex(face))).collect(),
            wells: faces.wells,
            bare: tex(faces.bare),
            under: None,
            w,
            h,
            hand: None,
        };
        let cart = &self.a.studio().unwrap().cart;
        let worn = faces.faces.iter().any(|(k, _)| *k == LabelKind::Existing);
        assert_eq!(worn, cart.label.is_some(), "the worn label is shown");
        let width = self.size.0 as f32;
        // Beside the cartridge or the case, and not on it nor past the edge.
        let room = match slot_ui::disc_case(cart.platform) {
            true => width - case_rect(width, cart.platform)[0] - case_rect(width, cart.platform)[2],
            false => width - layout(width, cart.platform).edge,
        };
        self.a.set_studio_tex(faces);
        for (text, style) in self.a.studio_wanted_text() {
            let face = match style {
                Style::Heading => slot_ui::heading_face(&text),
                Style::ChosenHeading => slot_ui::chosen_heading_face(&text),
                Style::ChosenDetail => slot_ui::chosen_detail_face(&text),
                _ => slot_ui::menu_detail_face(&text),
            };
            assert!(face.w as f32 <= room, "{text} {}", face.w);
            self.a.set_studio_text((text, style), up(&mut self.r, face));
        }
        for _ in 0..40 {
            self.a.update(1.0 / 60.0);
        }
        let mut out = Vec::new();
        self.a.draw(&mut out);
        out
    }

    pub fn shot(&mut self, name: &str) {
        let out = self.draw();
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let px = shoot(&mut self.r, &out, self.size);
            save_png(&px, self.size, name);
        }
    }
}
