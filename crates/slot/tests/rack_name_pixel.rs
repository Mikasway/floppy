//! Pixel style, on its own: the style is one switch for the whole process.
//! On a rack change the rack's finished count gives way to the game's title at once: never the two of
//! them together, never one half faded.

mod common;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::App;
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Platform, Recent, SlotState};

const TITLE: usize = 900;
const RACK: usize = 901;

fn alpha_of(a: &App, face: usize) -> f32 {
    let mut out = Vec::new();
    a.draw(&mut out);
    let shown = out.iter().find_map(|d| match *d {
        Draw::Tex { tex, alpha, .. } if tex == TexId::from_raw(face) => Some(alpha),
        _ => None,
    });
    shown.unwrap_or(0.0)
}

#[test]
fn the_racks_count_gives_way_to_the_title_at_once() {
    let d = tmp_root_with_carts(&["Emerald (USA, Europe)", "Fusion"]);
    write_gb_cart(&d, "Tetris", "TETRIS");
    let state = SlotState {
        finished: vec![Recent { platform: Platform::Gb, stem: "Tetris".into() }],
        clock_set: true,
        show_titles: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).expect("write slot.state");
    let mut a = App::boot(d.path());
    let faces = |a: &mut App| {
        a.set_shelf_title_face(TexId::from_raw(TITLE), 120, slot_ui::TITLE_LINE_H);
        a.set_shelf_platform_face(TexId::from_raw(RACK), 80, slot_ui::TITLE_LINE_H);
    };
    faces(&mut a);
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    common::through(&mut a, Btn::R1);
    faces(&mut a);

    let mut seen = Vec::new();
    for frame in 0..180 {
        a.update(1.0 / 60.0);
        let (rack, title) = (alpha_of(&a, RACK), alpha_of(&a, TITLE));
        assert!(
            [(1.0, 0.0), (0.0, 1.0)].contains(&(rack, title)),
            "frame {frame}: the rack's count at {rack}, the title at {title}"
        );
        seen.push(rack == 1.0);
    }
    let held = seen.iter().take_while(|rack| **rack).count();
    assert!((90..=102).contains(&held), "the rack's count held {held} frames");
    assert!(seen[held..].iter().all(|rack| !rack), "the rack's count came back");
}

#[test]
fn the_title_of_a_drawn_game_comes_up_whole_once_the_shelf_is_there() {
    let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar", "Dune", "Ember", "Fjord"]);
    let state = SlotState {
        clock_set: true,
        show_titles: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).expect("write slot.state");
    let mut a = App::boot(d.path());
    a.set_shelf_title_face(TexId::from_raw(TITLE), 120, slot_ui::TITLE_LINE_H);
    a.set_shelf_platform_face(TexId::from_raw(RACK), 80, slot_ui::TITLE_LINE_H);
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::GbaDown(Btn::B));
    for _ in 0..31 {
        a.update(1.0 / 60.0);
    }
    assert_ne!(a.selected_stem(), Some("Amber"), "nothing was drawn");
    let mut titles = Vec::new();
    for _ in 0..120 {
        assert_eq!(alpha_of(&a, RACK), 0.0);
        titles.push(alpha_of(&a, TITLE));
        a.update(1.0 / 60.0);
    }
    let gone = titles.iter().take_while(|t| **t == 0.0).count();
    assert!((6..60).contains(&gone), "no title for {gone} frames");
    assert!(titles[gone..].iter().all(|t| *t == 1.0), "{titles:?}");
}
