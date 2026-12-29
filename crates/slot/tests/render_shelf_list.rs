//! A shelf as a list, as the whole app draws it: in both styles, both languages and both widths. On
//! its own: the style and the language are the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use common::{app_booting_at, through, tmp_root_with_carts, write_gb_cart, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::buttons_sheet::{SheetSync, TITLE};
use slot::shelf_header_faces::HeaderKey;
use slot::shelf_list_faces::ShelfListSync;
use slot_gfx::Draw;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Language, Platform, Recent, ShelfSort, ShelfView, SlotState};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::text::set_pixel;
use slot_ui::{album_legend_face, cart_face, clock_legend_faces, footer_ink, empty_shelf_face, list_cart_rect, quick_label_face, quick_value_face, shelf_list_rooms, QuickRow, QuickValue, TexId, LIST_ROWS, MENU_PAD, MOUTH_H};
use tempfile::TempDir;

const LONG: &str = "Quest for the Longest Title Ever Put on a Cartridge Sold in Europe Volume Two (Europe) (En,Fr,De)";
const GAMES: [&str; 10] = [
    "Advance Wars (USA)",
    "Castlevania - Aria of Sorrow (Europe)",
    "Charlie and the Chocolate Factory (USA)",
    "Digimon - Battle Spirit (USA)",
    "Kirby - Nightmare in Dream Land (USA)",
    "Lapin des neiges (Homebrew)",
    LONG,
    "Shining Force - Resurrection of the Dark Dragon (Europe)",
    "Spider-Man (USA)",
    "Worms World Party (USA)",
];

#[derive(Copy, Clone, Debug)]
struct Look {
    lang: Lang,
    pixel: bool,
    w: u32,
}

struct Shown {
    a: App,
    r: Raster,
    sync: ShelfListSync,
    sheet: SheetSync,
    /// The picture of each cartridge handed over, and the game it is of.
    carts: Vec<(TexId, String)>,
    look: Look,
    _d: TempDir,
}

fn put(d: &TempDir, path: &str, bytes: &[u8]) {
    let path = d.path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn gba_card(stems: &[&str]) -> TempDir {
    let d = tmp_root_with_carts(&[]);
    stems.iter().for_each(|stem| put(&d, &format!("Games/GBA/{stem}.gba"), &[0u8; 0x200]));
    d
}

/// A card with these games, its shelves as lists.
fn shown(look: Look, d: TempDir, state: SlotState) -> Shown {
    let mut state = SlotState {
        clock_set: true,
        pixel_ui: look.pixel,
        language: if look.lang == Lang::Fr { Language::French } else { Language::English },
        language_picked: true,
        ..state
    };
    for shelf in ["gba", "gb", "favorites", "psp", "ports"] {
        state.shelf_views.set(shelf, ShelfView::List);
    }
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((look.w, 480));
    set_pixel(look.pixel);
    set_lang(look.lang);
    let mut r = Raster::new();
    dress(&mut a, &mut r, (look.w, 480), look.pixel);
    let clock = [false, true].map(|light| {
        clock_legend_faces(footer_ink(light)).map(|f| {
            let (tex, w, _) = up(&mut r, f);
            (tex, w)
        })
    });
    a.set_clock_legend_faces(clock);
    let (tex, w, _) = up(&mut r, album_legend_face("START", TITLE, true));
    a.set_buttons_legend((tex, w));
    Shown { a, r, sync: ShelfListSync::default(), sheet: SheetSync::default(), carts: Vec::new(), look, _d: d }
}

impl Shown {
    fn go_to(&mut self, key: &str) {
        for _ in 0..12 {
            if self.a.shelf_key() != key {
                through(&mut self.a, Btn::R1);
            }
        }
        assert_eq!(self.a.shelf_key(), key);
    }

    fn pick(&mut self, stem: &str) {
        for _ in 0..40 {
            if self.a.selected_stem() != Some(stem) {
                through(&mut self.a, Btn::Down);
            }
        }
        assert_eq!(self.a.selected_stem(), Some(stem));
    }

    /// The menu's row turns the list into a grid.
    fn as_grid(&mut self) {
        self.a.apply(Action::QuickMenu);
        for row in [QuickRow::General, QuickRow::ShelfView] {
            common::reach(&mut self.a, row, |a| a.quick_menu(), |a| through(a, Btn::Down));
            if row == QuickRow::General {
                through(&mut self.a, Btn::A);
            }
        }
        through(&mut self.a, Btn::Right);
        through(&mut self.a, Btn::B);
        through(&mut self.a, Btn::B);
        assert_eq!(self.a.shelf_view(), ShelfView::Grid);
    }

    /// The screen after `ms`, and its picture on the disk when one is asked for.
    fn after(&mut self, ms: u64, name: &str) -> Vec<Draw> {
        self.sync.sync(&mut self.a, &mut self.r);
        let visible = if self.a.shelf_view() == ShelfView::Grid { 12 } else { 1 };
        for want in self.a.face_wants().into_iter().filter(|w| w.on_screen).take(visible) {
            let cart = self.a.face_cart(want.shelf, want.index).unwrap();
            let (face, stem) = (cart_face(cart), cart.stem.clone());
            let tex = self.r.tex(face.w, face.h, face.rgba);
            self.carts.push((tex, stem));
            self.a.set_cart_face(want.shelf, want.index, tex);
        }
        let end = self.a.now() + ms;
        while self.a.now() < end {
            self.a.update(1.0 / 60.0);
        }
        self.sync.sync(&mut self.a, &mut self.r);
        self.sheet.sync(&mut self.a, &mut self.r);
        let header = HeaderKey::of(&self.a).map(|key| {
            up(&mut self.r, slot_ui::shelf_header_face(&key.name, key.canvas_w as f32))
        });
        self.a.set_shelf_header_face(header);
        if self.a.shelf_view() == ShelfView::Grid {
            if let Some(title) = self.a.title_text() {
                let (tex, w, h) = up(&mut self.r, slot_ui::title_line_face(&title));
                self.a.set_shelf_title_face(tex, w, h);
            }
        }
        let empty = self.a.empty_shelf_words().map(|words| up(&mut self.r, empty_shelf_face(words)));
        self.a.set_empty_shelf_face(empty);
        let mut out = Vec::new();
        self.a.draw(&mut out);
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let Look { lang, pixel, w } = self.look;
            let style = if pixel { "pixel" } else { "normal" };
            let px = shoot(&mut self.r, &out, (w, 480));
            save_png(&px, (w, 480), &format!("{name}-{style}-{lang:?}-{w}").to_lowercase());
        }
        out
    }

    /// Whether the picture shows something at that place of the screen.
    fn lit(&self, d: &Draw, px: f32, py: f32) -> bool {
        let (x, y, w, h, tex, uv) = match *d {
            Draw::Tex { x, y, w, h, tex, .. } => (x, y, w, h, tex, [0.0, 0.0, 1.0, 1.0]),
            Draw::Part { x, y, w, h, tex, uv, .. } => (x, y, w, h, tex, uv),
            _ => return false,
        };
        let (u, v) = ((px + 0.5 - x) / w, (py + 0.5 - y) / h);
        (0.0..1.0).contains(&u)
            && (0.0..1.0).contains(&v)
            && self.r.sample(tex, uv[0] + u * uv[2], uv[1] + v * uv[3])[3] > 0.1
    }

    /// Left, top, right and bottom of what shows of each picture drawn.
    fn inks<'a>(&self, out: &'a [Draw]) -> Vec<([f32; 4], &'a Draw)> {
        let of = |d: &'a Draw| {
            let (Draw::Tex { x, y, w, h, .. } | Draw::Part { x, y, w, h, .. }) = *d else {
                return None;
            };
            let span = |from: f32, len: f32| (0..len.ceil() as i32).map(move |n| from + n as f32);
            let xs: Vec<f32> = span(x, w).filter(|px| span(y, h).any(|py| self.lit(d, *px, py))).collect();
            let ys: Vec<f32> = span(y, h).filter(|py| span(x, w).any(|px| self.lit(d, px, *py))).collect();
            Some(([*xs.first()?, *ys.first()?, xs.last()? + 1.0, ys.last()? + 1.0], d))
        };
        out.iter().filter_map(of).collect()
    }

    /// Every word and mark in its row, apart from the bar and the cartridge; the cartridge whole
    /// in its column.
    fn check(&self, out: &[Draw], what: &str) {
        let what = format!("{what}, {:?}", self.look);
        let canvas = self.a.canvas();
        let right = 40.0 + shelf_list_rooms(canvas).0;
        let cart = self.a.selected_cart().unwrap();
        let cart = list_cart_rect(canvas, cart, slot_ui::home_mould_of(cart), false);
        // The wall and the list's veil first.
        let from = out.iter().position(|d| matches!(d, Draw::Rect { colour, .. } if colour[3] == 0.72));
        let list = &out[from.unwrap_or_else(|| panic!("{what}: no list"))..];
        let inks = self.inks(list);
        let rows: Vec<_> = inks.iter().filter(|(k, _)| k[1] >= 50.0 && k[3] < 480.0 - MOUTH_H && k[2] < cart[0]).collect();
        assert!(rows.len() >= self.a.list_place().unwrap().0.min(LIST_ROWS), "{what}: {}", rows.len());
        for (i, (k, d)) in rows.iter().enumerate() {
            assert!(k[0] >= 10.0 && k[2] <= right + 2.0, "{what}: {k:?} leaves the row, {right}");
            for (other, e) in &rows[i + 1..] {
                let span = |a: usize| k[a].max(other[a]) as i32..k[a + 2].min(other[a + 2]) as i32;
                let both = |x: i32, y: i32| self.lit(d, x as f32, y as f32) && self.lit(e, x as f32, y as f32);
                let over = span(1).any(|y| span(0).any(|x| both(x, y)));
                assert!(!over, "{what}: {k:?} over {other:?}");
            }
        }
        let drawn = list.iter().filter_map(|d| match d {
            Draw::Tex { x, y, w, h, tex, .. } if [*x, *y, *w, *h] == cart => self.carts.iter().find(|(t, _)| t == tex),
            _ => None,
        });
        let drawn: Vec<&str> = drawn.map(|(_, stem)| stem.as_str()).collect();
        assert_eq!(drawn, [self.a.selected_stem().unwrap()], "{what}: the cartridge, whole and once");
        assert!(cart[0] > right + 16.0 && cart[0] + cart[2] <= canvas.w - 8.0, "{what}: {cart:?}");
        assert!(cart[1] > 46.0 && cart[1] + cart[3] < 480.0 - MOUTH_H, "{what}: {cart:?}");
    }
}

fn game(platform: Platform, stem: &str) -> Recent {
    Recent { platform, stem: stem.into() }
}

fn fixed_title(look: Look) {
    let mut scene = shown(look, gba_card(&GAMES), SlotState { reduced_motion: true, ..SlotState::default() });
    scene.go_to("gba");
    scene.pick(LONG);
    let first = scene.after(100, "21-titre-fixe");
    let later = scene.after(2_000, "22-titre-fixe-apres-2s");
    scene.check(&later, "fixed title");
    let title = |out: &[Draw]| {
        out.iter().copied().find(|draw| match *draw {
            Draw::Tex { x, y, h, .. } | Draw::Part { x, y, h, .. } =>
                (x - (40.0 - MENU_PAD as f32)).abs() < 0.1 && y >= 54.0 && h == 28.0,
            _ => false,
        }).expect("the chosen title is visible")
    };
    let first = title(&first);
    assert!(matches!(first, Draw::Tex { .. }), "the fitted title is drawn whole: {first:?}");
    assert_eq!(first, title(&later), "the title must stay in the same position");
}

/// Larger words on an opaque ground: the list's rows stay on their side, and the sheet of the
/// buttons on the screen.
fn larger(look: Look) {
    let state = SlotState { large_text: true, high_contrast: true, ..SlotState::default() };
    let mut s = shown(look, gba_card(&GAMES), state);
    s.go_to("gba");
    s.pick(LONG);
    let out = s.after(100, "31-liste-agrandie");
    let ground = Draw::Rect { x: 0.0, y: 0.0, w: look.w as f32, h: 480.0, colour: [0.0, 0.0, 0.0, 1.0] };
    let list = &out[out.iter().position(|d| *d == ground).expect("an opaque ground")..];
    let cart = s.a.selected_cart().unwrap();
    let cart = list_cart_rect(s.a.canvas(), cart, slot_ui::home_mould_of(cart), false);
    let inks = s.inks(list);
    let rows: Vec<_> = inks.iter().map(|(k, _)| k).filter(|k| k[1] >= 50.0 && k[3] < 480.0 - MOUTH_H && k[2] < cart[0]).collect();
    assert!((4..LIST_ROWS * 2).contains(&rows.len()), "{look:?}: {}", rows.len());
    for k in &rows {
        assert!(k[0] >= 10.0 && k[2] <= cart[0].min(look.w as f32 - 212.0) - 12.0, "{look:?}: {k:?}");
    }
    s.a.apply(Action::QuickMenu);
    through(&mut s.a, Btn::Start);
    let out = s.after(100, "32-boutons-agrandis");
    let wide = |d: &Draw| match *d {
        Draw::Tex { x, y, w, h, .. } if w > 300.0 && y >= slot_ui::SHEET_TOP && h > 100.0 => Some([x, y, x + w - MENU_PAD as f32, y + h]),
        _ => None,
    };
    let page = out.iter().find_map(wide).expect("the sheet");
    assert!(page[0] >= 0.0 && page[2] <= look.w as f32 && page[3] <= 480.0 - MOUTH_H, "{look:?}: {page:?}");
}

fn every_shelf(look: Look) {
    let marked = vec![game(Platform::Gba, GAMES[4]), game(Platform::Gba, GAMES[1]), game(Platform::Gba, LONG)];
    let mut s = shown(look, gba_card(&GAMES), SlotState { favorites: marked.clone(), finished: marked, ..SlotState::default() });
    s.go_to("gba");
    let out = s.after(0, "1-console-en-haut");
    s.check(&out, "the first");
    s.pick(LONG);
    let still = s.after(100, "2-console-nom-trop-long");
    s.check(&still, "too long");
    // Two seconds later it has scrolled: the same face, further.
    let later = s.after(2_000, "3-console-nom-qui-defile");
    s.check(&later, "scrolled");
    let part = |out: &[Draw]| {
        out.iter().find_map(|d| match *d {
            Draw::Part { x, w, uv, .. } if x < 40.0 + MENU_PAD as f32 && w < 500.0 => Some((w, uv[0])),
            _ => None,
        })
    };
    let (from, to) = (part(&still).expect("a cut title"), part(&later).expect("a cut title"));
    assert!(from.1 < to.1, "{look:?}: it does not scroll: {from:?} {to:?}");

    s.a.apply(Action::QuickMenu);
    s.after(500, "11-menu");
    through(&mut s.a, Btn::Start);
    for page in 0.. {
        assert_eq!(s.a.button_sheet(), Some(page), "{look:?}");
        s.after(100, &format!("12-boutons-page{}", page + 1));
        through(&mut s.a, Btn::Right);
        if s.a.button_sheet() == Some(page) {
            break;
        }
    }
    through(&mut s.a, Btn::Start);
    assert_eq!(s.a.button_sheet(), None);
    for row in [QuickRow::General, QuickRow::ShelfView] {
        common::reach(&mut s.a, row, |a| a.quick_menu(), |a| through(a, Btn::Down));
        if row == QuickRow::General {
            through(&mut s.a, Btn::A);
        }
    }
    s.after(500, "8-ligne-du-menu");
    through(&mut s.a, Btn::Right);
    s.after(500, "8b-ligne-du-menu-cartouches");
    // The name keeps its size beside the longest value.
    let ink = |f: slot_ui::UndoFace| (f.w - 2 * MENU_PAD) as f32;
    let row = ink(quick_label_face(QuickRow::ShelfView, true));
    let value = ink(quick_value_face(QuickValue::Cartridges.text(), true));
    let room = look.w as f32 - slot_ui::QUICK_LABEL_X - slot_ui::QUICK_EDGE;
    println!("{look:?}: {row} + {value} of {room}");
    assert!(row + value + 17.0 <= room, "{look:?}: {row} + {value} of {room}");

    let d = gba_card(&GAMES);
    let gb = ["Final Fantasy Legend, The (USA)", "Mystic Quest (Germany)", "Pokemon - Version Rouge (France) (SGB Enhanced)"];
    gb.iter().for_each(|stem| write_gb_cart(&d, stem, "GAME"));
    put(&d, "Games/PSP/Echoes of the Tide (Europe).iso", &[0u8; 0x200]);
    put(&d, "Games/PORTS/Blobby.port", b"blobbyvolley2\n");
    let favorites = GAMES[..3].iter().map(|g| game(Platform::Gba, g)).chain(gb.iter().map(|g| game(Platform::Gb, g)));
    let favorites = favorites.chain([game(Platform::Psp, "Echoes of the Tide (Europe)"), game(Platform::Port, "Blobby")]).collect();
    let mut s = shown(look, d, SlotState { favorites, finished: vec![game(Platform::Gb, gb[0])], ..SlotState::default() });
    for (shelf, stem, name) in [
        ("favorites", gb[0], "4-favoris"),
        ("psp", "Echoes of the Tide (Europe)", "9-psp-un-seul-jeu"),
        ("ports", "Blobby", "10-portages-un-seul-jeu"),
    ] {
        s.go_to(shelf);
        s.pick(stem);
        let out = s.after(100, name);
        s.check(&out, name);
    }

    let d = gba_card(&GAMES);
    let day = |n: i64| CLOCK_IS_SET - n * 86_400;
    let played = format!("60 {} gba/{}\n9000 {} gba/{}\n45600 {} gba/{LONG}\n", day(0), GAMES[8], day(1), GAMES[2], day(200));
    put(&d, "Config/played.txt", played.as_bytes());
    let mut s = shown(look, d, SlotState { shelf_sort: ShelfSort::LastPlayed, ..SlotState::default() });
    s.go_to("gba");
    s.pick(GAMES[2]);
    let out = s.after(100, "5-tri-par-habitude");
    s.check(&out, "by habit");

    let mut s = shown(look, gba_card(&GAMES[4..5]), SlotState::default());
    let out = s.after(100, "6-un-seul-jeu");
    s.check(&out, "alone");
    let mut s = shown(look, tmp_root_with_carts(&[]), SlotState::default());
    assert!(s.a.empty_shelf().is_some());
    s.after(100, "7-etagere-vide");
}

fn grid(look: Look) {
    let names = (0..13).map(|i| format!("Voyage des Îles oubliées {i:02}")).collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let mut scene = shown(look, gba_card(&names), SlotState { show_titles: true, ..SlotState::default() });
    scene.go_to("gba");
    scene.as_grid();
    assert_eq!(scene.a.face_wants().iter().filter(|w| w.on_screen).count(), 12);
    let draws = scene.after(180, "13-grille");
    let faces = draws.iter().filter(|d| {
        matches!(d, Draw::Tex { tex, .. } if scene.carts.iter().any(|(t, _)| t == tex))
    }).count();
    assert_eq!(faces, 12);
}

/// A grid with its marks, its short last row, and gifts: one in its box, one whose box is not there.
fn grid_marks(look: Look) {
    let d = gba_card(&GAMES);
    put(&d, slot::romm::GIFTS, format!("GBA/{}\nGBA/{}\n", GAMES[7], GAMES[8]).as_bytes());
    let games = |at: &[usize]| at.iter().map(|i| game(Platform::Gba, GAMES[*i])).collect::<Vec<_>>();
    let state = SlotState { show_titles: true, favorites: games(&[1, 4, 9]), finished: games(&[2, 4, 9]), ..SlotState::default() };
    let mut scene = shown(look, d, state);
    let marks = [slot_ui::heart_face(slot_ui::HEART_SCALE, slot_ui::HEART_INK), slot_ui::check_face(slot_ui::CHECK_SCALE)];
    let [heart, check] = marks.map(|f| (scene.r.tex(f.w, f.h, f.rgba), f.w, f.h));
    scene.a.set_heart_face(heart.0, heart.1, heart.2);
    scene.a.set_check_face(check.0, check.1, check.2);
    scene.go_to("gba");
    common::connect(&mut scene.a);
    scene.as_grid();
    let art = slot::unwrap_scene::unwrap_art().unwrap();
    let (w, h) = slot_ui::box_size(Platform::Gba);
    let boxed = scene.r.tex(w, h, slot::unwrap_scene::box_face(&art, Platform::Gba, GAMES[7]));
    scene.a.set_gift_box(7, boxed);
    // From the last column, the last row is short: its last game.
    for btn in [Btn::Right, Btn::Right, Btn::Right, Btn::Up] {
        through(&mut scene.a, btn);
    }
    assert_eq!(scene.a.selected_stem(), Some(GAMES[9]));
    let draws = scene.after(180, "23-grille-marques");
    let times = |tex: TexId| draws.iter().filter(|d| matches!(d, Draw::Tex { tex: t, .. } if *t == tex)).count();
    assert_eq!([heart.0, check.0, boxed].map(times), [3, 3, 1]);
    let hidden = [7, 8].map(|i| scene.carts.iter().filter(|(t, s)| s == GAMES[i] && times(*t) > 0).count());
    assert_eq!(hidden, [0, 0], "a gift is seen");
}

/// The marks on the cartridge of each console, all favorites and finished.
fn grid_consoles(look: Look) {
    let d = tmp_root_with_carts(&[]);
    let consoles = [Platform::Gba, Platform::Gb, Platform::Gbc, Platform::Snes, Platform::Nes, Platform::Md, Platform::Sms, Platform::Gg, Platform::NeoGeo, Platform::Ps1, Platform::Psp];
    let mut favorites = Vec::new();
    for console in consoles {
        let ext = if console == Platform::Ps1 { "chd" } else { *console.extensions().last().unwrap() };
        put(&d, &format!("Games/{}/Echo {}.{ext}", console.dir_name(), console.name()), &[0u8; 0x200]);
        favorites.push(game(console, &format!("Echo {}", console.name())));
    }
    put(&d, "Games/PORTS/Blobby.port", b"blobbyvolley2\n");
    favorites.push(game(Platform::Port, "Blobby"));
    let mut scene = shown(look, d, SlotState { finished: favorites.clone(), favorites, ..SlotState::default() });
    let marks = [slot_ui::heart_face(slot_ui::HEART_SCALE, slot_ui::HEART_INK), slot_ui::check_face(slot_ui::CHECK_SCALE)];
    let [heart, check] = marks.map(|f| (scene.r.tex(f.w, f.h, f.rgba), f.w, f.h));
    scene.a.set_heart_face(heart.0, heart.1, heart.2);
    scene.a.set_check_face(check.0, check.1, check.2);
    scene.go_to("favorites");
    scene.as_grid();
    let draws = scene.after(180, "24-grille-consoles");
    let of = |tex: TexId| draws.iter().filter_map(move |d| match *d {
        Draw::Tex { x, y, w, h, tex: t, .. } if t == tex => Some([x, y, x + w, y + h]),
        _ => None,
    });
    let cell = (look.w as f32 - 40.0) / 4.0;
    for (at, mark) in [of(heart.0).collect::<Vec<_>>(), of(check.0).collect()].concat().into_iter().enumerate() {
        let left = 20.0 + ((mark[0] - 20.0) / cell).floor() * cell;
        assert!(mark[0] >= left + 5.0 && mark[2] <= left + cell - 5.0, "{look:?}: {at}: {mark:?} leaves its cell");
        // The foot of the cart alone: a title is higher.
        let its = scene.carts.iter().flat_map(|(tex, _)| of(*tex)).find(|cart| {
            mark[0] < cart[2] && mark[2] > cart[0] && (mark[3] - cart[3]).abs() < 10.0
        });
        let cart = its.unwrap_or_else(|| panic!("{look:?}: {at}: {mark:?} at the foot of no cart"));
        assert!(cart[3] - mark[1] <= 18.0, "{look:?}: {at}: {mark:?} over {cart:?}");
    }
}

/// `SCRATCH_LOOK` keeps to the looks it names, as `pixel-fr`: they can then go side by side.
#[test]
fn the_list_is_drawn_whole_on_each_shelf() {
    std::env::remove_var("SLOT_LANG");
    let only = std::env::var("SCRATCH_LOOK").unwrap_or_default();
    for w in [640, 720] {
        for lang in [Lang::Fr, Lang::En] {
            for pixel in [false, true] {
                let name = format!("{}-{lang:?}-{w}", if pixel { "pixel" } else { "normal" }).to_lowercase();
                if name.contains(&only) {
                    every_shelf(Look { lang, pixel, w });
                    fixed_title(Look { lang, pixel, w });
                    larger(Look { lang, pixel, w });
                    grid(Look { lang, pixel, w });
                    grid_marks(Look { lang, pixel, w });
                    grid_consoles(Look { lang, pixel, w });
                }
            }
        }
    }
}
