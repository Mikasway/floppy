//! What the wall of collections holds in pictures and takes to draw, beside the shelf of one
//! collection. The numbers are printed: `--nocapture`.

mod common;

use std::time::Instant;

use common::tmp_root_with_carts;
use slot::app::App;
use slot::collection_wall_faces::WallSync;
use slot::search_faces::Pictures;
use slot_store::{write_slot_state, Platform, Recent, ShelfView, SlotState, COLLECTIONS_MAX};
use slot_ui::{cart_face, TexId, UndoFace};

#[derive(Default)]
struct Kept(Vec<(TexId, usize)>);

impl Pictures for Kept {
    fn put(&mut self, old: Option<TexId>, face: &UndoFace) -> TexId {
        let id = old.unwrap_or(TexId::from_raw(5000 + self.0.len()));
        self.0.retain(|(had, _)| *had != id);
        self.0.push((id, face.rgba.len()));
        id
    }
}

/// The bytes of the carts asked for, then the time of an update and a draw, in microseconds.
fn cost(a: &mut App) -> (usize, usize, f64) {
    let (mut bytes, mut count) = (0, 0);
    for _ in 0..4 {
        for want in a.face_wants() {
            let face = cart_face(a.face_cart(want.shelf, want.index).unwrap());
            a.set_cart_face(want.shelf, want.index, TexId::from_raw(100 + count));
            bytes += face.rgba.len();
            count += 1;
        }
        (0..30).for_each(|_| a.update(1.0 / 60.0));
    }
    let mut out = Vec::new();
    let start = Instant::now();
    for _ in 0..200 {
        out.clear();
        a.update(1.0 / 60.0);
        a.draw(&mut out);
    }
    (bytes, count, start.elapsed().as_secs_f64() * 1e6 / 200.0)
}

#[test]
fn the_wall_holds_only_what_is_in_sight_and_no_more_than_a_shelf() {
    let stems: Vec<String> = (0..60).map(|i| format!("Jeu {i:02}")).collect();
    let names: Vec<&str> = stems.iter().map(String::as_str).collect();
    let d = tmp_root_with_carts(&names);
    let dir = d.path().join("Collections");
    std::fs::create_dir_all(&dir).unwrap();
    let mut held = Vec::new();
    for collections in [6, COLLECTIONS_MAX] {
        for i in 0..collections {
            let body: String = (0..20).map(|n| format!("gba/{}\n", stems[(i * 3 + n) % 60])).collect();
            std::fs::write(dir.join(format!("n{i:02}.txt")), body).unwrap();
        }
        for (what, shelf, view) in [
            ("wall", "collections", ShelfView::Carts),
            ("wall scrolled", "collections", ShelfView::Carts),
            ("shelf", "collection/n01", ShelfView::Carts),
            ("grid", "collection/n01", ShelfView::Grid),
        ] {
            let game = |stem: &str| Recent { platform: Platform::Gba, stem: stem.into() };
            let mut state = SlotState {
                clock_set: true,
                language_picked: true,
                favorites: stems.iter().map(|s| game(s)).collect(),
                shelf: Some(shelf.into()),
                shelf_cart: Some(game(&stems[3])),
                ..SlotState::default()
            };
            state.shelf_views.set("collection/n01", view);
            write_slot_state(d.path(), &state).unwrap();
            let mut a = App::boot(d.path());
            assert_eq!(a.shelf_key(), shelf);
            if what == "wall scrolled" {
                (0..2).for_each(|_| common::through(&mut a, slot_input::Btn::Down));
                (0..90).for_each(|_| a.update(1.0 / 60.0));
            }
            let (mut wall, mut kept) = (WallSync::default(), Kept::default());
            wall.sync(&mut a, &mut kept);
            while !wall.all_in() {
                std::thread::sleep(std::time::Duration::from_millis(2));
                wall.sync(&mut a, &mut kept);
            }
            let (carts, count, us) = cost(&mut a);
            let own: usize = kept.0.iter().map(|k| k.1).sum();
            eprintln!("{collections} collections, {what}: {count} carts {} KB, own pictures {} KB, {us:.0} us a frame", carts / 1024, own / 1024);
            held.push(carts + own);
        }
    }
    let [top, down, shelf, _, top_64, down_64, shelf_64, _] = held[..] else { panic!("{held:?}") };
    assert_eq!(top, top_64, "64 collections hold no more than six");
    assert!(top.max(down) <= shelf && top_64.max(down_64) <= shelf_64, "{held:?}");
}
