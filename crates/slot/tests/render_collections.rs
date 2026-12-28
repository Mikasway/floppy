//! The list of the player's collections, the keyboard that names one and its shelf as they are
//! drawn, in both styles, both languages and at each width. On its own: the style and the language
//! are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::cell::RefCell;
use std::collections::HashMap;

use common::{tmp_root_with_carts, write_gb_cart};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::auto_collections::AutoListFaces;
use slot::collection_list::{delete_faces, OPTIONS};
use slot::screen::Screen;
use slot::series_header_faces::HeaderKey;
use slot::wallpaper::WallpaperLoader;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, SlotState, COLLECTION_LETTERS};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{
    album_legend_face, cart_face, check_box_face, clock_legend_faces, footer_ink, keyboard_faces, prompt_legends, quick_name_cuts,
    net_row_top, net_window, quick_name_face, series_header_face, title_line_face, CheckLine, TexId, MOUTH_H,
    QUICK_PITCH,
};

/// The bar's distance to the top of START's legend over it: the middle of its ink is 20 px up.
const LEGEND_OVER_BAR: f32 = 20.0 + 14.0;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// The shelf, the list and the keyboard, as the frontend makes them.
fn faces(a: &mut App, r: &mut Raster, carts: &mut HashMap<String, TexId>) {
    for want in a.face_wants() {
        let cart = a.face_cart(want.shelf, want.index).expect("a cart");
        // Drawn once: they are long to draw, and the same on every screen.
        let tex = *carts.entry(cart.stem.clone()).or_insert_with(|| {
            let face = cart_face(cart);
            r.tex(face.w, face.h, face.rgba)
        });
        a.set_cart_face(want.shelf, want.index, tex);
    }
    let mut legend = |face| {
        let (tex, w, _) = up(r, face);
        (tex, w)
    };
    let inks = [false, true].map(footer_ink);
    a.set_moving_faces(inks.map(|ink| prompt_legends(ink, "Cancel", "Put Down").map(&mut legend)));
    a.set_collection_options(legend(album_legend_face("START", OPTIONS, true)));
    a.set_clock_legend_faces(inks.map(|ink| clock_legend_faces(ink).map(&mut legend)));
    let question = delete_faces().into_iter().map(|f| up(r, f)).collect();
    a.set_delete_collection_faces(question);
    let header = HeaderKey::of(a).map(|k| up(r, series_header_face(&k.name, k.emblem, k.canvas_w as f32)));
    a.set_series_header_face(header);
    if let Some(text) = a.slot_text() {
        let (tex, w, h) = up(r, title_line_face(&text));
        a.set_shelf_platform_face(tex, w, h);
    }
    let keys = a
        .keyboard()
        .map(|kb| keyboard_faces(kb, a.canvas(), a.light()).upload(|f| r.tex(f.w, f.h, f.rgba.clone())));
    a.set_keyboard_tex(keys);
    let Some((rows, _)) = a.tick_list_view() else {
        return;
    };
    let mut word = |text: &str| [false, true].map(|lit| up(r, quick_name_face(text, lit)));
    let lines = rows
        .iter()
        .map(|row| CheckLine {
            label: word(&row.label),
            cuts: quick_name_cuts(&row.label),
            count: row.count.map(|c| word(&c.to_string())),
            on: row.on,
        })
        .collect();
    let boxes = [false, true].map(|on| [false, true].map(|lit| up(r, check_box_face(on, lit))));
    let mut legends = |yes| {
        [false, true].map(|light| {
            prompt_legends(footer_ink(light), "Back", yes).map(|f| {
                let (tex, w, _) = up(r, f);
                (tex, w)
            })
        })
    };
    let (tick, create) = (legends("Tick"), legends("Create").map(|[_, yes]| yes));
    a.set_tick_list_faces(AutoListFaces { lines, boxes: Some(boxes), legends: Some(tick), create: Some(create) });
}

/// The keys are there, whatever the row or the capital.
fn write(a: &mut App, text: &str) {
    for ch in text.chars() {
        if ch == ' ' {
            press(a, Btn::X);
            continue;
        }
        'key: loop {
            for _ in 0..a.keyboard().unwrap().rows().len() {
                let kb = a.keyboard().unwrap();
                let caps = kb.rows()[kb.row()];
                if let Some(col) = caps.iter().position(|cap| kb.label(*cap) == ch.to_string()) {
                    while a.keyboard().unwrap().col() != col {
                        press(a, Btn::Right);
                    }
                    press(a, Btn::A);
                    break 'key;
                }
                press(a, Btn::Down);
            }
            press(a, Btn::Select);
        }
    }
}

fn check(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let what = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let d = tmp_root_with_carts(&["Advance Wars", "Golden Sun", "Metroid Fusion", "Pokemon Emerald"]);
    write_gb_cart(&d, "Catrap", "CATRAP");
    let state = SlotState {
        clock_set: true,
        pixel_ui: pixel,
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let ready = |r: &mut Raster| {
        let mut a = App::boot(d.path());
        a.set_two_panels(panel.0 == 1024);
        a.set_panel(panel);
        set_pixel(pixel);
        set_lang(lang);
        let size = (a.canvas().w as u32, a.canvas().h as u32);
        dress(&mut a, r, size, pixel);
        a
    };
    let carts = RefCell::new(HashMap::new());
    let shot = |a: &mut App, r: &mut Raster, name: &str| {
        let size = (a.canvas().w as u32, a.canvas().h as u32);
        for _ in 0..2 {
            faces(a, r, &mut carts.borrow_mut());
            (0..60).for_each(|_| a.update(1.0 / 60.0));
        }
        let mut frames = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if out.is_empty() {
                continue;
            }
            let px = shoot(r, &out, size);
            save_png(&px, size, &format!("{name}{tag}-{what}"));
            frames.push(px);
        }
        frames
    };

    let mut r = Raster::new();
    let mut a = ready(&mut r);
    a.apply(Action::FavoriteHold);
    let mut all = vec![shot(&mut a, &mut r, "1-first-time")];
    drop(a);

    std::fs::create_dir_all(d.path().join("Collections")).unwrap();
    let put = |name: &str, body: &str| std::fs::write(d.path().join(format!("Collections/{name}.txt")), body).unwrap();
    let [one, two, name] = match fr {
        true => ["Courses entre amis", "Pour les vacances", "RPG du soir"],
        false => ["Finish this summer", "Racing for two", "Evening RPGs"],
    };
    // Forty of the widest letter, whole or cut and never over the count.
    let long = "W".repeat(COLLECTION_LETTERS);
    put(one, "gba/Golden Sun\ngba/Advance Wars\ngb/Catrap\n");
    put(two, "gba/Advance Wars\ngba/Golden Sun\ngba/Metroid Fusion\ngba/Pokemon Emerald\n");
    put(&long, "gb/Catrap\ngba/Golden Sun\n");
    let mut a = ready(&mut r);
    a.apply(Action::FavoriteHold);
    all.push(shot(&mut a, &mut r, "2-list"));
    press(&mut a, Btn::Up);
    all.push(shot(&mut a, &mut r, "3-list-on-new"));
    press(&mut a, Btn::A);
    write(&mut a, name);
    all.push(shot(&mut a, &mut r, "4-keyboard"));
    press(&mut a, Btn::Start);
    all.push(shot(&mut a, &mut r, "5-list-made"));
    while a.tick_list_view().is_some_and(|(rows, at)| rows[at].on.is_some()) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    write(&mut a, name);
    press(&mut a, Btn::Start);
    assert!(a.keyboard().unwrap().alert(), "{what}: the refusal is not told");
    all.push(shot(&mut a, &mut r, "6-keyboard-taken"));
    drop(a);

    // More than fit: START's legend stands under the last row, whichever it is.
    for i in 0..9 {
        put(&format!("Zelda {i}"), "gb/Catrap\n");
    }
    let mut a = ready(&mut r);
    a.apply(Action::FavoriteHold);
    for (rows, name) in [(0, "9-list-full"), (6, "9-list-full-middle"), (6, "9-list-full-end")] {
        (0..rows).for_each(|_| press(&mut a, Btn::Down));
        all.push(shot(&mut a, &mut r, name));
        let (count, at) = a.tick_list_view().map(|(rows, at)| (rows.len(), at)).unwrap();
        let (start, len) = net_window(a.canvas(), count, at);
        assert!(len < count, "{what}: the list does not scroll");
        let bottom = net_row_top(a.canvas(), count, at, start + len - 1) + QUICK_PITCH;
        let legend = a.canvas().h - MOUTH_H - LEGEND_OVER_BAR;
        assert!(bottom <= legend, "{what}: the last row ends at {bottom}, the legend starts at {legend}");
    }
    for i in 0..9 {
        std::fs::remove_file(d.path().join(format!("Collections/Zelda {i}.txt"))).unwrap();
    }
    a.flush_state();
    drop(a);

    let mut a = ready(&mut r);
    for (key, shot_name) in [(one, "7-shelf"), (long.as_str(), "8-shelf-long-name")] {
        for _ in 0..12 {
            if a.shelf_key() == format!("collection/{key}") {
                break;
            }
            let step = if a.shelf_key().starts_with("collection/") { Btn::R2 } else { Btn::R1 };
            common::through(&mut a, step);
        }
        assert_eq!(a.shelf_key(), format!("collection/{key}"), "{what}");
        press(&mut a, Btn::Right);
        all.push(shot(&mut a, &mut r, shot_name));
        if key == one {
            a.apply(Action::SelectHold);
            all.push(shot(&mut a, &mut r, "7-shelf-taken"));
            press(&mut a, Btn::Right);
            all.push(shot(&mut a, &mut r, "7-shelf-moved"));
            press(&mut a, Btn::B);
        }
        a.apply(Action::FavoriteHold);
        while a.tick_list_view().is_some_and(|(rows, at)| rows[at].label != key) {
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::Start);
        all.push(shot(&mut a, &mut r, &format!("{shot_name}-options")));
        press(&mut a, Btn::Down);
        press(&mut a, Btn::A);
        all.push(shot(&mut a, &mut r, &format!("{shot_name}-delete")));
        a.apply(Action::QuickMenu);
    }
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
}

fn cover_demo(lang: Lang, pixel: bool, panel: (u32, u32)) {
    let fr = lang == Lang::Fr;
    let style = if pixel { "pixel" } else { "normal" };
    let tag = format!("{style}-{}-{}", if fr { "fr" } else { "en" }, panel.0);
    let name = if fr { "RPG du soir" } else { "Evening RPGs" };
    let d = tmp_root_with_carts(&["Golden Sun", "Metroid Fusion", "Pokemon Emerald"]);
    let root = d.path();
    std::fs::create_dir_all(root.join("Collections")).unwrap();
    std::fs::write(root.join(format!("Collections/{name}.txt")), "gba/Golden Sun\ngba/Metroid Fusion\ngba/Pokemon Emerald\n").unwrap();
    std::fs::create_dir_all(root.join("Wallpapers")).unwrap();
    let file = "Vallée au crépuscule.png";
    // Gamebit puts uploaded covers in Wallpapers/Collections. Keep the top-level case too.
    let folder = if pixel { "Wallpapers/Collections" } else { "Wallpapers" };
    std::fs::create_dir_all(root.join(folder)).unwrap();
    let path = root.join(folder).join(file);
    let (w, h) = (128, 256);
    let mut art = Vec::new();
    for y in 0i32..h {
        for x in 0i32..w {
            let ridge = 184 - (x - 37).abs() * 4 / 5;
            let near = 220 - (x - 96).abs() / 2;
            let colour = if y < 5 { [245, 194, 110] }
                else if y >= h - 5 { [114, 232, 198] }
                else if y > near { [18, 30, 55] }
                else if y > ridge { [49, 55, 102] }
                else if (x - 65).pow(2) + (y - 47).pow(2) < 23i32.pow(2) { [253, 175, 109] }
                else if (x * 29 + y * 83) % 797 == 0 { [255, 227, 188] }
                else { [34 + (y / 5) as u8, 24 + (y / 19) as u8, 64 + (y / 4) as u8] };
            art.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
        }
    }
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&art).unwrap();

    write_slot_state(root, &SlotState { clock_set: true, pixel_ui: pixel, language_picked: true,
        language: if fr { Language::French } else { Language::English }, ..SlotState::default() }).unwrap();
    let mut app = App::boot(root);
    app.set_two_panels(panel.0 == 1024);
    app.set_panel(panel);
    set_pixel(pixel);
    set_lang(lang);
    let size = (app.canvas().w as u32, app.canvas().h as u32);
    let mut raster = Raster::new();
    let mut carts = HashMap::new();
    dress(&mut app, &mut raster, size, pixel);
    for _ in 0..120 { app.update(1.0 / 60.0); }
    app.apply(Action::FavoriteHold);
    press(&mut app, Btn::Start);
    press(&mut app, Btn::Up);
    press(&mut app, Btn::A);
    let (rows, selected) = app.tick_list_view().unwrap();
    assert_eq!(selected, 0);
    let target = rows.iter().position(|row| row.label == file).unwrap();
    for _ in 0..target { press(&mut app, Btn::Down); }
    let mut capture = |app: &mut App, raster: &mut Raster, name: &str| {
        faces(app, raster, &mut carts);
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let mut draw = Vec::new();
            app.draw_screen(Screen::Top, &mut draw);
            save_png(&shoot(raster, &draw, size), size, &format!("{name}-{tag}"));
        }
    };
    press(&mut app, Btn::A);
    press(&mut app, Btn::A);
    assert_eq!(app.tick_list_view().unwrap().1, target, "the choice is kept when reopened");
    capture(&mut app, &mut raster, "21-choisir-couverture");
    app.apply(Action::QuickMenu);
    for _ in 0..24 {
        if app.shelf_key() == format!("collection/{name}") { break; }
        common::through(&mut app, Btn::R1);
    }
    let relative = if pixel { format!("Collections/{file}") } else { file.into() };
    assert_eq!(app.collection_cover_here().as_deref(), Some(relative.as_str()));
    let loader = WallpaperLoader::spawn();
    loader.request_cover(root, &relative, size);
    let start = std::time::Instant::now();
    let cover = loop {
        if let Some(cover) = loader.take() { break cover; }
        assert!(start.elapsed().as_secs() < 5, "cover decode timed out");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert!(cover.cover);
    for (row, colour) in [(0, [245, 194, 110, 255]), (size.1 - 1, [114, 232, 198, 255])] {
        let at = ((row * size.0 + size.0 / 2) * 4) as usize;
        assert_eq!(&cover.rgba[at..at + 4], &colour, "both ends of the portrait stay visible");
    }
    save_png(&cover.rgba, size, &format!("23-fond-entier-{tag}"));
    let tex = raster.tex(size.0, size.1, cover.rgba);
    app.show_collection_cover(cover.name, tex);
    (0..120).for_each(|_| app.update(1.0 / 60.0));
    capture(&mut app, &mut raster, "22-couverture-entiere");
    assert_eq!(slot_store::read_collections(root)[0].cover.as_deref(), Some(file));
    app.apply(Action::FavoriteHold);
    press(&mut app, Btn::Start);
    press(&mut app, Btn::Up);
    press(&mut app, Btn::A);
    for _ in 0..target { press(&mut app, Btn::Up); }
    press(&mut app, Btn::A);
    assert!(app.collection_cover_here().is_none(), "Automatic restores the usual backdrop");
}

#[test]
fn the_list_the_keyboard_and_the_shelf_are_drawn() {
    std::env::remove_var("SLOT_LANG");
    let panels: &[(u32, u32)] = match cfg!(feature = "nds") {
        true => &[(1024, 768)],
        false => &[(640, 480), (720, 480)],
    };
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                let focus = std::env::var_os("FLOPPY_COVER_DEMO").is_some();
                if focus && (lang != Lang::Fr || panel.0 != 640) {
                    continue;
                }
                cover_demo(lang, pixel, panel);
                if focus {
                    continue;
                }
                check(lang, pixel, panel);
            }
        }
    }
}
