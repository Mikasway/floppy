//! The text guide as it is drawn over a game and from the shelf, in both themes, both languages
//! and at each width: its row, its page, lines too long for the screen, the largest letters, the
//! help and a guide that can't be read. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{tmp_root_with_carts, StubSnapshot};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::screen::Screen;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Appearance, Language, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{
    album_legend_face, cart_face, guide_help_face, page_box, title_face, toast_face, GuideGlyphs, QuickRow, Toast,
    GUIDE_HELP_HINT, GUIDE_HELP_TITLE, GUIDE_HINTS,
};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
    common::guide_comes(a);
}

/// A table of 79 columns, a paragraph on one line, then enough lines to scroll.
fn text(fr: bool) -> String {
    let rule = "=".repeat(79);
    let (title, long) = match fr {
        true => ("SOLUCE", "Après le château, suivez la côte jusqu’au phare : l’épée est cachée derrière l’œil. "),
        false => ("WALKTHROUGH", "After the castle, follow the coast to the lighthouse: the sword is behind the eye. "),
    };
    let rest: String = (1..60).map(|n| format!("  {n}. {title}\n")).collect();
    format!("{rule}\n{title}\n{rule}\n\n{}\n\n{rest}", long.repeat(4))
}

fn check(lang: Lang, light: bool, panel: (u32, u32), over_game: bool) -> Vec<u8> {
    let fr = lang == Lang::Fr;
    let what = format!(
        "{}-{}-{}-{}",
        if over_game { "game" } else { "shelf" },
        if light { "light" } else { "dark" },
        if fr { "fr" } else { "en" },
        panel.0
    );
    let d = tmp_root_with_carts(&["Emerald"]);
    let file = d.path().join("Guides/GBA/Emerald.txt");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text(fr)).unwrap();
    let state = SlotState {
        cart: over_game.then(|| "Emerald".into()),
        clock_set: true,
        appearance: if light { Appearance::Light } else { Appearance::Dark },
        language: if fr { Language::French } else { Language::English },
        language_picked: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let mut a = App::boot(d.path());
    if over_game {
        a.set_snapshot(StubSnapshot::boxed());
        a.on_core_ready();
        for _ in 0..120 {
            a.update(1.0 / 60.0);
        }
        a.set_game_ready(true);
    }
    a.set_two_panels(panel.0 == 1024);
    a.set_panel(panel);
    set_lang(lang);
    let size = (a.canvas().w as u32, a.canvas().h as u32);
    let mut r = Raster::new();
    dress(&mut a, &mut r, size, true);
    let carts = slot_store::scan(d.path()).unwrap();
    let carts = carts.iter().map(cart_face).map(|f| r.tex(f.w, f.h, f.rgba)).collect();
    a.set_faces(carts);
    let toasts = Toast::all().into_iter().map(|t| match t {
        Toast::GuideClosed => {
            let f = toast_face(t);
            r.tex(f.w, f.h, f.rgba)
        }
        _ => slot_ui::TexId::from_raw(1),
    });
    let toasts = toasts.collect();
    a.set_toast_faces(toasts);
    let hints: Vec<_> = GUIDE_HINTS
        .iter()
        .chain([&GUIDE_HELP_HINT])
        .map(|&(key, label)| up(&mut r, album_legend_face(key, label, key == "MENU")))
        .map(|(tex, w, _)| (tex, w))
        .collect();
    let used: u32 = hints[..2].iter().map(|h| h.1).sum();
    assert!(used < size.0, "{what}: the legends meet");
    a.set_guide_hint_faces(hints);
    let help = up(&mut r, guide_help_face());
    assert!(help.1 <= size.0, "{what}: the help is too wide");
    let title = up(&mut r, title_face(GUIDE_HELP_TITLE)).0;
    a.set_guide_help_face(help, title);

    let mut glyphs = GuideGlyphs::default();
    let mut shot = |a: &mut App, name: &str| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
        let canvas = a.canvas();
        if let Some(g) = a.guide() {
            let mut row = 0;
            while let Some(line) = g.visible_text(row) {
                let wide = line.chars().count() + g.visible_indent(row).unwrap();
                assert!(wide <= g.cols(canvas), "{what}: {name}: {line:?}");
                row += 1;
            }
            let (view, face) = (g.view(canvas), g.render(canvas, &mut glyphs));
            let (x, _, w, _) = page_box(canvas);
            assert!(x + w as f32 <= canvas.w && face.w == w);
            let tex = up(&mut r, face).0;
            a.set_guide_page_face(tex, view);
        }
        // Of two screens, both: from the shelf the guide is on the bottom one.
        let mut px = Vec::new();
        for (screen, tag) in [(Screen::Top, ""), (Screen::Bottom, "-below")] {
            let mut out = Vec::new();
            a.draw_screen(screen, &mut out);
            if !out.is_empty() {
                let one = shoot(&mut r, &out, size);
                save_png(&one, size, &format!("{name}{tag}-{what}"));
                px.extend(one);
            }
        }
        px
    };

    a.apply(Action::QuickMenu);
    let rows = match over_game {
        true => [QuickRow::More, QuickRow::Guide],
        false => [QuickRow::System, QuickRow::GameGuide],
    };
    for (i, row) in rows.into_iter().enumerate() {
        let at = |a: &App| if over_game { a.in_game_menu() } else { a.quick_menu() };
        common::reach(&mut a, row, at, |a| press(a, Btn::Down));
        if i == 0 {
            press(&mut a, Btn::A);
        }
    }
    let menu = shot(&mut a, "1-menu");
    press(&mut a, Btn::A);
    assert!(a.guide().is_some_and(|g| g.wrap()), "{what}");
    let page = shot(&mut a, "2-page");
    for _ in 0..8 {
        press(&mut a, Btn::A);
    }
    let large = shot(&mut a, "3-largest");
    a.apply(Action::QuickMenu);
    let help = shot(&mut a, "4-help");
    press(&mut a, Btn::B);
    press(&mut a, Btn::Y);
    assert!(menu == shot(&mut a, "1-menu"), "{what}: Y does not give the menu back as it was");
    std::fs::write(&file, b"PK\0").unwrap();
    press(&mut a, Btn::A);
    assert!(a.guide().is_none());
    let refused = shot(&mut a, "5-unreadable");
    let all = [menu, page.clone(), large, help, refused];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{what}: screen {i} looks like one before");
    }
    page
}

/// One test: the language is the process's.
#[test]
fn the_guide_keeps_to_the_screen_over_a_game_and_from_the_shelf() {
    std::env::remove_var("SLOT_LANG");
    // On two screens the guide of a running game is on the other one: see render_guide_below.
    if cfg!(feature = "nds") {
        for lang in [Lang::Fr, Lang::En] {
            check(lang, false, (1024, 768), false);
        }
    }
    let panels: &[(u32, u32)] = &[(640, 480), (720, 480)];
    for &panel in panels {
        for lang in [Lang::Fr, Lang::En] {
            // The page has no theme: the light one is looked at on the narrow screen.
            for light in [false, true].into_iter().take(1 + usize::from(panel.0 == 640)) {
                let [game, shelf] = [true, false].map(|over_game| check(lang, light, panel, over_game));
                // Its own two keys at the bottom, never the menu's bar over its last lines.
                assert!(game == shelf, "{lang:?}, {panel:?}: the shelf draws over the guide");
            }
        }
    }
}
