mod common;

use common::{reach, through, tmp_root_with_carts};
use slot::app::App;
use slot_gfx::{Draw, TexId, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use slot_ui::QuickRow;

#[test]
fn accessibility_options_default_off_and_stay_with_their_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    assert!(!read_slot_state(d.path()).large_text);
    assert!(!read_slot_state(d.path()).high_contrast);
    assert!(!read_slot_state(d.path()).reduced_motion);
    write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
    let mut app = App::boot(d.path());
    for _ in 0..30 {
        app.update(1.0 / 60.0);
    }

    app.apply(Action::QuickMenu);
    for row in [QuickRow::General, QuickRow::Accessibility] {
        reach(&mut app, row, App::quick_menu, |a| through(a, Btn::Down));
        through(&mut app, Btn::A);
    }
    assert_eq!(app.quick_menu(), Some(QuickRow::LargeText));
    through(&mut app, Btn::Right);
    assert!(read_slot_state(d.path()).large_text);
    through(&mut app, Btn::Down);
    assert_eq!(app.quick_menu(), Some(QuickRow::HighContrast));
    through(&mut app, Btn::Right);
    through(&mut app, Btn::Down);
    assert_eq!(app.quick_menu(), Some(QuickRow::ReducedMotion));
    through(&mut app, Btn::Right);
    let saved = read_slot_state(d.path());
    assert!(saved.large_text && saved.high_contrast && saved.reduced_motion);
    through(&mut app, Btn::B);
    assert_eq!(app.quick_menu(), Some(QuickRow::Accessibility));
}

#[test]
fn reduced_motion_centers_the_next_cartridge_in_one_frame() {
    for reduced_motion in [false, true] {
        let d = tmp_root_with_carts(&["Amber", "Birch", "Cedar"]);
        write_slot_state(d.path(), &SlotState { clock_set: true, reduced_motion, ..SlotState::default() }).unwrap();
        let mut app = App::boot(d.path());
        for _ in 0..180 {
            app.update(1.0 / 60.0);
        }
        let next = TexId::from_raw(1001);
        for want in app.face_wants() {
            app.set_cart_face(want.shelf, want.index, TexId::from_raw(1000 + want.index));
        }
        through(&mut app, Btn::Right);
        app.update(1.0 / 60.0);
        assert_eq!(app.selected_stem(), Some("Birch"));

        let mut frame = Vec::new();
        app.draw(&mut frame);
        let middle = frame.iter().find_map(|draw| match *draw {
            Draw::Tex { x, w, tex, .. } if tex == next => Some(x + w / 2.0),
            _ => None,
        }).expect("the chosen cartridge is on screen");
        assert_eq!((middle - OUT_W as f32 / 2.0).abs() < 0.5, reduced_motion);
    }
}

fn booted(d: &std::path::Path, state: SlotState) -> App {
    write_slot_state(d, &SlotState { clock_set: true, ..state }).unwrap();
    let mut app = App::boot(d);
    for _ in 0..180 {
        app.update(1.0 / 60.0);
    }
    app
}

/// The frame a refusal puts around the screen: its four sides.
fn refused_frame(app: &App) -> usize {
    let mut out = Vec::new();
    app.draw(&mut out);
    let red = |c: &[f32; 4]| c[0] > 0.7 && c[1] < 0.2 && c[3] == 1.0;
    out.iter().filter(|d| matches!(d, Draw::Rect { colour, .. } if red(colour))).count()
}

#[test]
fn without_movement_a_refusal_is_a_still_frame() {
    for reduced_motion in [false, true] {
        let d = tmp_root_with_carts(&["Amber", "Birch"]);
        let mut app = booted(d.path(), SlotState { reduced_motion, ..SlotState::default() });
        app.refuse();
        assert_eq!(app.shelf_shake() == 0.0, reduced_motion);
        assert_eq!(refused_frame(&app), if reduced_motion { 4 } else { 0 });
        let now = app.now();
        app.tick_ms(now + 250);
        assert_eq!(app.shelf_shake() == 0.0, reduced_motion);
        assert_eq!(refused_frame(&app), if reduced_motion { 4 } else { 0 });
        app.tick_ms(now + 301);
        assert_eq!((app.shelf_shake(), refused_frame(&app)), (0.0, 0));
    }
}
