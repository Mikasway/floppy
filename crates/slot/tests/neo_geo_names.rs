//! A Neo Geo set is shown by its title, and everything kept for it stays under its file's name.
//! On its own: the language is the process's. `SCRATCH_PNG_DIR` keeps the pictures.

mod common;
#[path = "common/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../../slot-ui/tests/support/raster.rs"]
mod raster;

use std::path::Path;

use common::{app_booting_at, through, tmp_root_with_carts, to_shelf, CLOCK_IS_SET};
use picture::{dress, save_png, shoot, up};
use raster::Raster;
use slot::app::App;
use slot::shelf_header_faces::HeaderKey;
use slot::shelf_list_faces::ShelfListSync;
use slot::video_mode::{video_mode_for, write_video_mode, VideoMode};
use slot_gfx::OUT_W;
use slot_input::Btn;
use slot_store::{
    read_slot_state, scan_platform, write_slot_state, Core, Platform, PlayLog, Recent, ShelfView, ShotDir,
    SlotState, StateRing,
};
use slot_ui::i18n::{set_lang, Lang};
use slot_ui::{title_line_face, SLOT_H};
use tempfile::TempDir;

const SETS: [&str; 7] = ["BLAZSTAR", "mslug3", "mslug3h", "kof98", "aof3", "ct2k3sp", "monjeu"];

fn put(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn game(stem: &str) -> Recent {
    Recent { platform: Platform::NeoGeo, stem: stem.into() }
}

fn card(state: SlotState) -> TempDir {
    let d = tmp_root_with_carts(&[]);
    SETS.iter().for_each(|set| put(d.path(), &format!("Games/NEOGEO/{set}.zip"), b"PK"));
    put(d.path(), "Games/NEOGEO/Pulstar (World).neo", b"NEO");
    write_slot_state(d.path(), &SlotState { clock_set: true, language_picked: true, show_titles: true, ..state }).unwrap();
    d
}

fn pick(a: &mut App, stem: &str, next: Btn) {
    for _ in 0..SETS.len() + 1 {
        if a.selected_stem() != Some(stem) {
            through(a, next);
        }
    }
    assert_eq!(a.selected_stem(), Some(stem));
}

/// One test for all: the language is the process's.
#[test]
fn a_neo_geo_set_is_shown_by_its_title() {
    what_is_kept_for_a_game_stays_under_its_file_s_name();
    for w in [640, 720] {
        for view in [ShelfView::default(), ShelfView::List] {
            drawn(w, view);
        }
    }
}

fn what_is_kept_for_a_game_stays_under_its_file_s_name() {
    let d = card(SlotState { favorites: vec![game("BLAZSTAR")], ..SlotState::default() });
    let root = d.path();
    put(root, "Labels/NEOGEO/BLAZSTAR.png", b"png");
    put(root, "Config/played.txt", b"600 1735689600 NEOGEO/BLAZSTAR\n");
    put(root, "Screenshots/NEOGEO/BLAZSTAR/20260101-120000.png", b"png");
    write_video_mode(root, "BLAZSTAR", VideoMode::Stretch).unwrap();
    StateRing::new(root, Platform::NeoGeo, Core::Fbneo, "BLAZSTAR").write_resume(b"state").unwrap();

    let carts = scan_platform(root, Platform::NeoGeo).unwrap();
    let names: Vec<_> = carts.iter().map(|c| (c.name(), c.stem.as_str())).collect();
    assert_eq!(names, [
        ("Art of Fighting 3 - The Path of the Warrior", "aof3"),
        ("Blazing Star", "BLAZSTAR"),
        ("Crouching Tiger Hidden Dragon 2003 Super Plus (hack of The King of Fighters 2001)", "ct2k3sp"),
        ("Metal Slug 3", "mslug3"),
        ("Metal Slug 3 (NGH-2560)", "mslug3h"),
        ("monjeu", "monjeu"),
        ("Pulstar (World)", "Pulstar (World)"),
        ("The King of Fighters '98", "kof98"),
    ]);
    assert_eq!(carts[4].tags, ["NGH-2560"], "the two versions are told apart");
    let cart = &carts[1];
    assert_eq!(cart.label.as_deref(), Some(&*root.join("Labels/NEOGEO/BLAZSTAR.png")));
    assert!(StateRing::new(root, cart.platform, Core::Fbneo, &cart.stem).has_resume());
    assert!(ShotDir::new(root, cart.platform, &cart.stem).path("x").starts_with(root.join("Screenshots/NEOGEO/BLAZSTAR")));
    assert_eq!(PlayLog::read(root, &[]).of(cart.platform, &cart.stem).games()[0].secs, 600);
    assert_eq!(video_mode_for(root, &cart.stem), VideoMode::Stretch);

    let (mut a, _) = app_booting_at(root, CLOCK_IS_SET);
    to_shelf(&mut a, "Favorites");
    assert_eq!((a.selected_stem(), a.title_text().as_deref()), (Some("BLAZSTAR"), Some("Blazing Star")));
    to_shelf(&mut a, "neogeo");
    pick(&mut a, "mslug3", Btn::Right);
    assert_eq!(a.title_text().as_deref(), Some("Metal Slug 3"));
    through(&mut a, Btn::Y);
    let favorites = read_slot_state(root).favorites;
    assert!(favorites.contains(&game("BLAZSTAR")) && favorites.contains(&game("mslug3")), "{favorites:?}");
    assert_eq!(favorites.len(), 2);
}

fn drawn(w: u32, view: ShelfView) {
    let mut state = SlotState::default();
    state.shelf_views.set("neogeo", view);
    let d = card(state);
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((w, 480));
    set_lang(Lang::Fr);
    let mut r = Raster::new();
    dress(&mut a, &mut r, (w, 480), true);
    to_shelf(&mut a, "neogeo");
    let list = view == ShelfView::List;
    let mut sync = ShelfListSync::default();
    for stem in ["BLAZSTAR", "kof98", "aof3", "ct2k3sp", "mslug3h"] {
        pick(&mut a, stem, if list { Btn::Down } else { Btn::Right });
        (0..120).for_each(|_| a.update(1.0 / 60.0));
        for want in a.face_wants() {
            let cart = a.face_cart(want.shelf, want.index).unwrap().clone();
            let (face, _) = slot::cart_build::build(d.path(), &cart, want.opens);
            let tex = r.tex(face.w, face.h, face.rgba);
            a.set_cart_face(want.shelf, want.index, tex);
        }
        let slot = a.wanted_slot();
        let faces = slot.faces(false).map(|f| r.tex(OUT_W, SLOT_H, f));
        a.set_console_slot(slot, faces);
        let header = HeaderKey::of(&a).map(|key| up(&mut r, key.face()));
        a.set_shelf_header_face(header);
        if let Some(text) = a.title_text().filter(|_| !list) {
            let (tex, tw, th) = up(&mut r, title_line_face(&text));
            a.set_shelf_title_face(tex, tw, th);
        }
        sync.sync(&mut a, &mut r);
        a.update(1.0 / 60.0);
        sync.sync(&mut a, &mut r);
        let mut out = Vec::new();
        a.draw(&mut out);
        if std::env::var_os("SCRATCH_PNG_DIR").is_some() {
            let px = shoot(&mut r, &out, (w, 480));
            save_png(&px, (w, 480), &format!("neogeo-{}-{stem}-{w}", if list { "liste" } else { "etagere" }));
        }
    }
}
