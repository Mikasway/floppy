//! The Form row of the studio, as the whole app draws it: on each console that had two regional
//! cartridges, in both languages and both widths. On its own: the language is the process's.
//! `SCRATCH_PNG_DIR` keeps the pictures, and `FORM_LABELS` is a folder of real labels
//! (`NES.png`, `SNES.png`...) to draw them with.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::tmp_root_with_carts;
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::{App, StudioTex};
use slot::studio::{LabelKind, Legend, Row};
use slot::studio_faces::{build, legends, Cache};
use slot::studio_view::{view, Item, Style};
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{form_of, write_slot_state, CartForm, Language, Platform, SlotState, CART_FORM_FILE};
use slot_ui::CartFace;
use std::path::Path;

const LONG: &str = "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two (Europe) (En,Fr,De)";

fn put(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A label the owner has, else one colour in the usual western shape.
fn label(sys: &str, (w, h): (u32, u32)) -> Vec<u8> {
    if let Some(dir) = std::env::var_os("FORM_LABELS") {
        return std::fs::read(Path::new(&dir).join(format!("{sys}.png"))).unwrap();
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&[200, 60, 40].repeat((w * h) as usize)).unwrap();
    out
}

struct Bench {
    d: tempfile::TempDir,
    a: App,
    r: Raster,
    cache: Cache,
    size: (u32, u32),
}

const CONSOLES: [(Platform, &str, &str, (u32, u32)); 4] = [
    (Platform::Nes, "NES", "nes", (365, 600)),
    (Platform::Snes, "SNES", "sfc", (600, 257)),
    (Platform::Md, "MD", "md", (600, 500)),
    (Platform::Sms, "SMS", "sms", (600, 90)),
];

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn bench(at: usize, stem: &str, fr: bool, w: u32) -> Bench {
    let (_, sys, ext, shape) = CONSOLES[at];
    let key = sys.to_lowercase();
    let d = tmp_root_with_carts(&["Zzz"]);
    put(d.path(), &format!("Games/{sys}/{stem}.{ext}"), &[0; 0x8000]);
    put(d.path(), &format!("Labels/{sys}/{stem}.png"), &label(sys, shape));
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
            common::through(&mut a, Btn::R1);
        }
    }
    assert_eq!(a.shelf_key(), key);
    a.apply(Action::SelectTap);
    Bench { d, a, r, cache: Cache::default(), size }
}

impl Bench {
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
        assert!(faces.faces.iter().any(|(k, _)| *k == LabelKind::Existing), "the worn label is shown");
        self.a.set_studio_tex(faces);
        for (text, style) in self.a.studio_wanted_text() {
            let face = match style {
                Style::Heading => slot_ui::heading_face(&text),
                Style::ChosenHeading => slot_ui::chosen_heading_face(&text),
                Style::ChosenDetail => slot_ui::chosen_detail_face(&text),
                _ => slot_ui::menu_detail_face(&text),
            };
            // Beside the cartridge, and not on it nor past the edge.
            let l = slot::studio_view::layout(self.size.0 as f32, self.a.studio().unwrap().cart.platform);
            assert!(face.w as f32 <= self.size.0 as f32 - l.edge, "{text} {}", face.w);
            self.a.set_studio_text((text, style), up(&mut self.r, face));
        }
        for _ in 0..40 {
            self.a.update(1.0 / 60.0);
        }
        let mut out = Vec::new();
        self.a.draw(&mut out);
        out
    }

    fn shot(&mut self, name: &str) {
        let out = self.draw();
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let px = shoot(&mut self.r, &out, self.size);
            save_png(&px, self.size, name);
        }
    }
}

#[test]
fn the_form_row_shows_on_the_four_consoles_and_changes_the_cartridge() {
    std::env::remove_var("SLOT_LANG");
    for w in [640, 720] {
        for fr in [false, true] {
            for (at, (platform, sys, ..)) in CONSOLES.into_iter().enumerate() {
                let stem = if at == 1 { LONG } else { "Game (Europe)" };
                let mut b = bench(at, stem, fr, w);
                let lang = if fr { "fr" } else { "en" };
                assert_eq!(b.a.studio().unwrap().rows(), [Row::Label, Row::Shape]);
                press(&mut b.a, Btn::Down);
                let values = |a: &App| -> Vec<String> {
                    let items = view(a.studio().unwrap(), w as f32).items;
                    items.into_iter().filter_map(|i| match i {
                        Item::Text { text, style: Style::ChosenDetail, .. } => Some(text),
                        _ => None,
                    }).collect()
                };
                assert_eq!(values(&b.a), ["Automatic"]);
                b.shot(&format!("forme-{sys}-auto-{lang}-{w}"));
                let mut said = values(&b.a);
                for form in CartForm::of(platform) {
                    press(&mut b.a, Btn::Right);
                    let studio = b.a.studio().unwrap();
                    assert_eq!(form_of(studio.shell), Some(*form));
                    assert!(studio.legends().contains(&Legend::Reset));
                    said.extend(values(&b.a));
                    b.shot(&format!("forme-{sys}-{}-{lang}-{w}", form.name()));
                }
                said.dedup();
                assert_eq!(said.len(), 3, "{said:?}");
                // Automatic again past the last one, and back the other way.
                press(&mut b.a, Btn::Right);
                assert!(b.a.studio().unwrap().shell.is_none());
                press(&mut b.a, Btn::Left);
                assert_eq!(form_of(b.a.studio().unwrap().shell), CartForm::of(platform).last().copied());
                // Kept on closing, for this game alone, and the shelf has it at once.
                b.a.close_studio();
                let kept = std::fs::read_to_string(b.d.path().join(CART_FORM_FILE)).unwrap();
                let last = CartForm::of(platform).last().unwrap();
                assert_eq!(kept, format!("{sys}/{stem} = {}\n", last.name()));
                // On every shelf it stands on.
                let on_shelves = b.a.cart_shells(platform, stem);
                assert!(!on_shelves.is_empty() && on_shelves.iter().all(|s| form_of(*s) == Some(*last)));
                b.a.apply(Action::SelectTap);
                press(&mut b.a, Btn::Down);
                press(&mut b.a, Btn::X);
                let studio = b.a.studio().unwrap();
                assert!(studio.shell.is_none() && !studio.legends().contains(&Legend::Reset));
                b.a.close_studio();
                assert!(b.a.cart_shells(platform, stem).iter().all(Option::is_none));
                assert!(slot_store::scan(b.d.path()).unwrap().iter().all(|c| c.shell.is_none()));
            }
        }
    }
}
