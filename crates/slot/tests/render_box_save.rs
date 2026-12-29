mod common;
#[path = "../../slot-store/tests/support/box_save.rs"]
mod fixture;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{reach, tmp_root_with_carts};
use picture::{dress, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot::booklet::BookletSync;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, SlotState};
use slot_ui::{PageFace, QuickRow};

fn press(app: &mut App, button: Btn) {
    app.apply(Action::GbaDown(button));
    app.apply(Action::GbaUp(button));
}

#[test]
fn the_box_shows_local_progress_and_leaves_the_save_untouched() {
    std::env::remove_var("SLOT_LANG");
    for width in [640, 720] {
        for pixel in [false, true] {
            for fr in [false, true] {
                let card = tmp_root_with_carts(&[]);
                let root = card.path();
                let (platform, title) = if pixel {
                    (Platform::Gbc, b"POKEMON_GLDAAUE".as_slice())
                } else {
                    (Platform::Gb, b"POKEMON RED".as_slice())
                };
                let tag = platform.dir_name();
                let games = root.join("Games").join(tag);
                let saves = root.join("Saves").join(tag);
                std::fs::create_dir_all(&games).unwrap();
                std::fs::create_dir_all(&saves).unwrap();
                let suffix = if pixel { "gbc" } else { "gb" };
                std::fs::write(
                    games.join(format!("Sample.{suffix}")),
                    fixture::header(title),
                )
                .unwrap();
                let save = saves.join("Sample.sav");
                let bytes = fixture::save(pixel);
                std::fs::write(&save, &bytes).unwrap();
                write_slot_state(
                    root,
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

                let mut app = App::boot(root);
                app.set_panel((width, 480));
                app.set_platform(platform);
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                let mut raster = Raster::new();
                dress(&mut app, &mut raster, size, pixel);
                for _ in 0..90 {
                    app.update(1.0 / 60.0);
                }

                app.apply(Action::QuickMenu);
                reach(&mut app, QuickRow::System, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                press(&mut app, Btn::A);
                reach(&mut app, QuickRow::GameBox, App::quick_menu, |app| {
                    press(app, Btn::Down)
                });
                press(&mut app, Btn::A);
                let mut sync = BookletSync::default();
                sync.sync(&mut app, &mut raster);
                let (booklet, _) = app.booklet().unwrap();
                assert!(matches!(booklet.face(), PageFace::Picture(_)));
                assert_eq!(booklet.count_text(), "1/1");
                let mut out = Vec::new();
                app.draw(&mut out);
                let image = shoot(&mut raster, &out, size);
                let lang = if fr { "fr" } else { "en" };
                let style = if pixel { "pixel" } else { "normal" };
                save_png(&image, size, &format!("box-save-{style}-{lang}-{width}"));

                assert_eq!(std::fs::read(&save).unwrap(), bytes);
                press(&mut app, Btn::Y);
                std::fs::write(&save, [0; 31]).unwrap();
                press(&mut app, Btn::A);
                sync.sync(&mut app, &mut raster);
                let (booklet, _) = app.booklet().unwrap();
                assert!(matches!(booklet.face(), PageFace::Said(_)));
                assert_eq!(std::fs::read(&save).unwrap(), vec![0; 31]);
            }
        }
    }
}
