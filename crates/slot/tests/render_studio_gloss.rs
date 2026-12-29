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
use slot::studio::Row;
use slot::studio_faces::{build, legends, Cache};
use slot::studio_view::Style;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, ShellFinish, SlotState};

fn press(app: &mut App, btn: Btn) {
    app.apply(Action::GbaDown(btn));
    app.apply(Action::GbaUp(btn));
}

fn studio_faces(app: &mut App, raster: &mut Raster) {
    let preview = build(app.studio_preview().unwrap(), &mut Cache::default());
    let tex = |r: &mut Raster, face: slot_ui::CartFace| r.tex(face.w, face.h, face.rgba);
    let (w, h) = (preview.bare.w, preview.bare.h);
    let textures = StudioTex {
        faces: preview
            .faces
            .into_iter()
            .map(|(kind, face)| (kind, tex(raster, face)))
            .collect(),
        wells: preview.wells,
        bare: tex(raster, preview.bare),
        under: preview
            .under
            .map(|faces| faces.map(|face| tex(raster, face))),
        w,
        h,
        hand: None,
    };
    app.set_studio_tex(textures);
    for (text, style) in app.studio_wanted_text() {
        let face = match style {
            Style::Heading => slot_ui::heading_face(&text),
            Style::ChosenHeading => slot_ui::chosen_heading_face(&text),
            Style::Digit => slot_ui::menu_face(&text),
            Style::DigitOn => slot_ui::menu_face_ink(&text, [0x1c, 0x1a, 0x18]),
            Style::Detail => slot_ui::menu_detail_face(&text),
            Style::Small => slot_ui::word_face(&text),
            Style::ChosenDetail => slot_ui::chosen_detail_face(&text),
        };
        app.set_studio_text((text, style), up(raster, face));
    }
}

#[test]
fn the_studio_draws_and_resets_the_reflective_shell() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for pixel in [false, true] {
            for fr in [false, true] {
                let card = tmp_root_with_carts(&["Sample"]);
                let label = card.path().join("Labels/GBA/Sample.png");
                std::fs::create_dir_all(label.parent().unwrap()).unwrap();
                let mut png = png::Encoder::new(std::fs::File::create(label).unwrap(), 300, 140);
                png.set_color(png::ColorType::Rgba);
                png.set_depth(png::BitDepth::Eight);
                let art: Vec<u8> = (0..140)
                    .flat_map(|y| {
                        (0..300).flat_map(move |x| {
                            if !(12..288).contains(&x) || !(12..128).contains(&y) {
                                [211, 124, 234, 255]
                            } else {
                                [32, 82, 137, 255]
                            }
                        })
                    })
                    .collect();
                png.write_header().unwrap().write_image_data(&art).unwrap();
                write_slot_state(
                    card.path(),
                    &SlotState {
                        clock_set: true,
                        pixel_ui: pixel,
                        language_picked: true,
                        language: if fr {
                            Language::French
                        } else {
                            Language::English
                        },
                        ..SlotState::default()
                    },
                )
                .unwrap();
                let mut app = App::boot(card.path());
                app.set_panel((width, 480));
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                let mut raster = Raster::new();
                dress(&mut app, &mut raster, size, pixel);
                let carts = slot_store::scan(card.path())
                    .unwrap()
                    .into_iter()
                    .map(|cart| {
                        let face = slot_ui::cart_face(&cart);
                        raster.tex(face.w, face.h, face.rgba)
                    });
                app.set_faces(carts.collect());
                for (legend, glyph, word) in legends() {
                    for (left, light) in
                        [(true, false), (false, false), (true, true), (false, true)]
                    {
                        let face =
                            slot_ui::studio_legend(glyph, word, slot_ui::footer_ink(light), left);
                        let (tex, w, _) = up(&mut raster, face);
                        app.set_studio_legend((legend, left, light), (tex, w));
                    }
                }
                for _ in 0..40 {
                    app.update(1.0 / 60.0);
                }
                app.apply(Action::SelectTap);
                for _ in 0..5 {
                    if app.studio().and_then(|studio| studio.row()) == Some(Row::Finish) {
                        break;
                    }
                    press(&mut app, Btn::Down);
                }
                assert_eq!(app.studio().unwrap().row(), Some(Row::Finish));
                press(&mut app, Btn::Left);
                let studio = app.studio().unwrap();
                assert_eq!(studio.current_shell().finish, ShellFinish::Gloss);

                let mut cart = studio.cart.clone();
                cart.shell = studio.shell;
                let glossy = slot_ui::cart_face(&cart);
                cart.shell.as_mut().unwrap().finish = ShellFinish::Solid;
                let solid = slot_ui::cart_face(&cart);
                assert_ne!(glossy.rgba, solid.rgba);
                let (_, (x, y, w, h)) = slot_ui::label_geometry(&cart);
                for row in y..y + h {
                    let start = ((row * glossy.w + x) * 4) as usize;
                    let end = start + (w * 4) as usize;
                    assert_eq!(&glossy.rgba[start..end], &solid.rgba[start..end]);
                }

                studio_faces(&mut app, &mut raster);
                for _ in 0..40 {
                    app.update(1.0 / 60.0);
                }
                let mut out = Vec::new();
                app.draw(&mut out);
                let image = shoot(&mut raster, &out, size);
                let lang = if fr { "fr" } else { "en" };
                let style = if pixel { "pixel" } else { "normal" };
                save_png(
                    &image,
                    size,
                    &format!("studio-reflections-{style}-{lang}-{width}"),
                );

                press(&mut app, Btn::X);
                assert!(app.studio().unwrap().shell.is_none());
            }
        }
    }
}
