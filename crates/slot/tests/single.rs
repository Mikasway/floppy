//! A card with one game is a card like any other: the shelf comes first, A starts the game and
//! the game comes back out to the shelf.

mod common;

use std::path::Path;

use common::{app_playing_in, boot, hold, through, tmp_root_with_carts, StubSnapshot};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use slot_ui::{Draw, TexId};

const CART: TexId = TexId::from_raw(77);

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(root, &SlotState { clock_set: true, ..state }).unwrap();
    App::boot(root)
}

fn settle(a: &mut App) {
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
}

/// Every drawing of the cart on the wall: left edge, top edge, width, height.
fn carts_drawn(a: &mut App) -> Vec<[f32; 4]> {
    for want in a.face_wants() {
        a.set_cart_face(want.shelf, want.index, CART);
    }
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if tex == CART => Some([x, y, w, h]),
            _ => None,
        })
        .collect()
}

#[test]
fn one_cart_boots_on_the_shelf_and_a_starts_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "started by itself: {:?}", a.phase());
    assert_eq!(a.selected_stem(), Some("Emerald"));
    through(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn one_cart_left_running_resumes_at_power_on() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = boot_with(
        d.path(),
        SlotState {
            cart: Some("Emerald".into()),
            ..SlotState::default()
        },
    );
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn one_cart_boots_on_the_shelf_when_slot_state_names_a_cart_that_is_gone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = boot_with(
        d.path(),
        SlotState {
            cart: Some("Deleted".into()),
            ..SlotState::default()
        },
    );
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
}

#[test]
fn one_cart_ejects_to_the_shelf_and_the_next_power_on_stays_there() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::Eject);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }), "{:?}", a.phase());
    assert!(!a.refusal_active(a.now()), "the held MENU was refused");
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(read_slot_state(d.path()).cart, None);
    drop(a);
    assert!(matches!(App::boot(d.path()).phase(), Phase::Shelf));
}

#[test]
fn one_cart_goes_back_in_after_an_eject() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::Eject);
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.set_snapshot(StubSnapshot::boxed());
    through(&mut a, Btn::A);
    a.on_core_ready();
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
}

#[test]
fn the_lone_cart_stands_centred_and_nothing_scrolls_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    for panel in [(640, 480), (720, 480), (1024, 768)] {
        a.set_panel(panel);
        settle(&mut a);
        assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
        let rest = carts_drawn(&mut a);
        assert_eq!(rest.len(), 1, "{panel:?}: one cart, drawn once: {rest:?}");
        let [x, _, w, _] = rest[0];
        let off = x + w / 2.0 - a.canvas().w / 2.0;
        assert!(off.abs() <= 0.5, "{panel:?}: {off} px off the middle");
        for btn in [Btn::Left, Btn::Right, Btn::Up, Btn::Down] {
            a.apply(Action::GbaDown(btn));
            for frame in 0..90 {
                let t = a.now();
                a.tick_ms(t + 16);
                a.update(1.0 / 60.0);
                assert_eq!(carts_drawn(&mut a), rest, "{panel:?}: {btn:?} moved it, frame {frame}");
            }
            a.apply(Action::GbaUp(btn));
        }
        assert_eq!(a.selected_stem(), Some("Emerald"));
    }
}

#[test]
fn the_shoulders_favorites_and_the_selection_work_with_one_cart() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    settle(&mut a);
    let home = a.shelf_platform_name().map(str::to_string);
    a.apply(Action::Favorite);
    let mut seen = Vec::new();
    for btn in [Btn::R1, Btn::R1, Btn::R1, Btn::L1, Btn::L1, Btn::L1] {
        through(&mut a, btn);
        settle(&mut a);
        assert!(matches!(a.phase(), Phase::Shelf), "{btn:?}: {:?}", a.phase());
        assert_eq!(a.selected_stem(), Some("Emerald"), "{btn:?} landed on an empty shelf");
        seen.extend(a.shelf_platform_name().map(str::to_string));
    }
    assert!(seen.iter().any(|s| s == "Favorites"), "{seen:?}");
    assert_eq!(a.shelf_platform_name().map(str::to_string), home, "{seen:?}");
    a.apply(Action::Favorite);
    hold(&mut a, Btn::Select, 800);
    through(&mut a, Btn::A);
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf), "A started the game while selecting");
    through(&mut a, Btn::B);
    through(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
}

#[test]
fn two_carts_still_show_the_shelf_and_still_eject() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = boot(d.path());
    assert!(matches!(a.phase(), Phase::Shelf));
    let mut a2 = app_playing_in(d.path(), "Emerald");
    a2.apply(Action::Eject);
    assert!(matches!(a2.phase(), Phase::Ejecting { .. }));
}

#[test]
fn a_single_cart_that_will_not_load_falls_back_to_the_shelf() {
    let d = tmp_root_with_carts(&["Broken"]);
    let mut a = boot(d.path());
    through(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
    a.on_core_failed();
    settle(&mut a);
    assert!(matches!(a.phase(), Phase::Shelf));
}
