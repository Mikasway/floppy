//! Picture profiles, as the player meets them: for a console, for one game, and none at all.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_playing_in, reach, tmp_root_with_carts, tmp_root_with_gb_carts};
use picture::{dress_with_pages, save_png, shoot};
use raster::Raster;
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{BezelPick, Platform, Shader};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

const FILE: &str = "Config/picture_profiles.json";

fn press(app: &mut App, btn: Btn) {
    app.apply(Action::GbaDown(btn));
    app.apply(Action::GbaUp(btn));
}

fn with_snes() -> TempDir {
    let card = tmp_root_with_carts(&[]);
    let games = card.path().join("Games/SNES");
    std::fs::create_dir_all(&games).unwrap();
    for stem in ["Alpha", "Beta"] {
        std::fs::write(games.join(format!("{stem}.sfc")), b"fixture").unwrap();
    }
    card
}

/// A row of the menu of the game being played, `path` pages down.
fn in_game(app: &mut App, path: &[QuickRow]) {
    app.apply(Action::QuickMenu);
    for (at, row) in path.iter().enumerate() {
        reach(app, *row, |a| a.in_game_menu(), |a| press(a, Btn::Down));
        if at + 1 < path.len() {
            press(app, Btn::A);
        }
    }
}

const THIS_GAME: [QuickRow; 4] =
    [QuickRow::More, QuickRow::Settings, QuickRow::PlayScreen, QuickRow::PlayScreenThisGame];

fn game_row(app: &mut App, row: QuickRow) {
    in_game(app, &[&THIS_GAME[..], &[row]].concat());
}

fn close(app: &mut App) {
    while app.in_game_menu().is_some() {
        press(app, Btn::B);
    }
}

fn set(card: &TempDir, json: &str) {
    std::fs::write(card.path().join(FILE), json).unwrap();
}

#[test]
fn with_no_profile_the_picture_is_the_one_the_settings_make() {
    let card = tmp_root_with_gb_carts(&["Alpha"]);
    let app = app_playing_in(card.path(), "Alpha");
    assert_eq!(app.screen_shader(), Shader::Simpletex);
    assert_eq!(app.shown_bezel(Platform::Gb), app.resolved_bezel(Platform::Gb));
    assert_eq!(app.picture_grade(), (app.blue_light(), app.saturation(), app.contrast()));
    assert!(!card.path().join(FILE).exists());
}

#[test]
fn a_profile_brings_its_grid_its_colours_and_its_frame() {
    let card = tmp_root_with_gb_carts(&["Alpha"]);
    set(&card, r#"{"GB":{"":"handheld"}}"#);
    let app = app_playing_in(card.path(), "Alpha");
    assert_eq!(app.screen_shader(), Shader::Lcd3x);
    assert_eq!(app.shown_bezel(Platform::Gb), BezelPick::Default);
    assert_eq!(app.picture_grade(), (0, 0, 2));

    set(&card, r#"{"GB":{"":"vivid"}}"#);
    let app = app_playing_in(card.path(), "Alpha");
    assert_eq!((app.screen_shader(), app.shown_bezel(Platform::Gb)), (Shader::Off, BezelPick::None));
    assert_eq!(app.picture_grade(), (0, 4, 4));
}

#[test]
fn a_profile_chosen_in_a_game_is_that_game_s_alone_and_stays() {
    let card = with_snes();
    let mut app = app_playing_in(card.path(), "Alpha");
    game_row(&mut app, QuickRow::GameProfile);
    assert_eq!(app.quick_value(QuickRow::GameProfile), Some(QuickValue::Off));
    press(&mut app, Btn::Left);
    assert_eq!(app.quick_value(QuickRow::GameProfile), Some(QuickValue::ProfileEvening));
    assert_eq!((app.screen_shader(), app.picture_grade()), (Shader::Sharp, (5, 0, 0)));
    drop(app);
    assert_eq!(app_playing_in(card.path(), "Alpha").picture_grade(), (5, 0, 0));
    assert_eq!(app_playing_in(card.path(), "Beta").picture_grade(), (0, 0, 0));
}

#[test]
fn a_game_can_refuse_its_console_s_profile_and_take_it_back() {
    let card = with_snes();
    set(&card, r#"{"SNES":{"":"living_room"}}"#);
    let mut app = app_playing_in(card.path(), "Alpha");
    assert_eq!(app.screen_shader(), Shader::OldTvMedium);
    game_row(&mut app, QuickRow::GameProfile);
    press(&mut app, Btn::Left);
    assert_eq!(app.quick_value(QuickRow::GameProfile), Some(QuickValue::Off));
    assert_eq!((app.screen_shader(), app.picture_grade()), (Shader::Sharp, (0, 0, 0)));
    press(&mut app, Btn::Down);
    assert_eq!(app.in_game_menu(), Some(QuickRow::RestoreGameScreen));
    press(&mut app, Btn::A);
    assert_eq!(app.screen_shader(), Shader::OldTvMedium);
    assert!(app.in_game_hidden().contains(&QuickRow::RestoreGameScreen));
}

/// The shortcut and the filter row both change what is seen, and leave the console's filter.
#[test]
fn a_filter_chosen_for_the_game_wins_over_the_profile() {
    let card = with_snes();
    set(&card, r#"{"SNES":{"":"living_room"}}"#);
    let mut app = app_playing_in(card.path(), "Alpha");
    app.apply(Action::ShaderNext);
    assert_eq!((app.screen_shader(), app.picture_grade()), (Shader::OldTvHigh, (0, 2, 2)));
    in_game(&mut app, &[QuickRow::More, QuickRow::Settings, QuickRow::PlayScreen, QuickRow::Shader]);
    assert_eq!(app.quick_value(QuickRow::Shader), Some(QuickValue::OldTvHigh));
    press(&mut app, Btn::Left);
    assert_eq!(app.screen_shader(), Shader::OldTvMedium);
    close(&mut app);
    drop(app);
    let state = slot_store::read_slot_state(card.path());
    assert_eq!(state.console_picture(Platform::Snes).0, Shader::Sharp);
}

#[test]
fn a_console_page_hides_the_filter_its_profile_replaces() {
    let card = with_snes();
    let mut app = app_playing_in(card.path(), "Alpha");
    app.apply(Action::Eject);
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    app.apply(Action::QuickMenu);
    for row in [QuickRow::Screen, QuickRow::ScreenSnes] {
        reach(&mut app, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut app, Btn::A);
    }
    assert_eq!(app.quick_menu(), Some(QuickRow::ConsoleProfile));
    assert!(!app.hidden_rows().contains(&QuickRow::ConsoleShader));
    press(&mut app, Btn::Right);
    assert_eq!(app.quick_value(QuickRow::ConsoleProfile), Some(QuickValue::ProfileLivingRoom));
    assert!(app.hidden_rows().contains(&QuickRow::ConsoleShader));
    assert_eq!(app.picture_grade(), (0, 0, 0), "the shelf took the game's colours");
    press(&mut app, Btn::Left);
    assert!(!app.hidden_rows().contains(&QuickRow::ConsoleShader));
    press(&mut app, Btn::B);
    assert_eq!(app.quick_menu(), Some(QuickRow::ScreenSnes));
}

/// PPSSPP draws its own picture: a profile would change nothing there.
#[test]
fn a_psp_game_played_outside_has_no_profile() {
    let card = with_snes();
    let games = card.path().join("Games/PSP");
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("Gamma.iso"), b"fixture").unwrap();
    for file in ["System/PPSSPP/PPSSPPSDL", "System/external/psp.sh"] {
        let file = card.path().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"x").unwrap();
    }
    let mut app = App::boot(card.path());
    for _ in 0..240 {
        app.update(1.0 / 60.0);
    }
    app.apply(Action::QuickMenu);
    for row in [QuickRow::Screen, QuickRow::ScreenPsp] {
        reach(&mut app, row, |a| a.quick_menu(), |a| press(a, Btn::Down));
        press(&mut app, Btn::A);
    }
    assert_eq!(app.quick_menu(), Some(QuickRow::ConsoleShader));
    assert!(app.hidden_rows().contains(&QuickRow::ConsoleProfile));
}

#[test]
fn the_game_page_draws_every_profile() {
    std::env::remove_var("SLOT_LANG");
    let card = with_snes();
    for width in [640, 720] {
        for pixel in [false, true] {
            for lang in [Lang::En, Lang::Fr] {
                let mut app = app_playing_in(card.path(), "Alpha");
                app.set_panel((width, 480));
                set_pixel(pixel);
                set_lang(lang);
                let mut raster = Raster::new();
                let size = (app.canvas().w as u32, app.canvas().h as u32);
                let pages: [&[QuickRow]; 1] = [&QuickRow::THIS_GAME_SCREEN];
                dress_with_pages(&mut app, &mut raster, size, pixel, &pages);
                let carts = slot_store::scan(card.path()).unwrap().into_iter().map(|cart| {
                    let face = slot_ui::cart_face(&cart);
                    raster.tex(face.w, face.h, face.rgba)
                });
                app.set_faces(carts.collect());
                game_row(&mut app, QuickRow::GameProfile);
                for name in ["living-room", "vivid", "evening", "off"] {
                    press(&mut app, Btn::Right);
                    for _ in 0..25 {
                        app.update(1.0 / 60.0);
                    }
                    let mut draw = Vec::new();
                    app.draw(&mut draw);
                    let image = shoot(&mut raster, &draw, size);
                    let lang = if lang == Lang::Fr { "fr" } else { "en" };
                    let style = if pixel { "pixel" } else { "normal" };
                    save_png(&image, size, &format!("profile-{name}-{style}-{lang}-{width}"));
                }
                std::fs::remove_file(card.path().join(FILE)).unwrap();
            }
        }
    }
}
