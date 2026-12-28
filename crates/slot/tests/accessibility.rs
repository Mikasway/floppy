mod common;

use common::{reach, through, tmp_root_with_carts};
use slot::app::App;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use slot_ui::QuickRow;

#[test]
fn larger_text_defaults_off_and_stays_with_its_card() {
    let d = tmp_root_with_carts(&["Emerald"]);
    assert!(!read_slot_state(d.path()).large_text);
    assert!(!read_slot_state(d.path()).high_contrast);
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
    let saved = read_slot_state(d.path());
    assert!(saved.large_text && saved.high_contrast);
    through(&mut app, Btn::B);
    assert_eq!(app.quick_menu(), Some(QuickRow::Accessibility));
}
