use slot::editing::{soft_jiggle, Edit};
use slot_store::{Platform, Recent};

fn gbc(stem: &str) -> Recent {
    Recent {
        platform: Platform::Gbc,
        stem: stem.into(),
    }
}

#[test]
fn selecting_toggles_ticks() {
    let mut edit = Edit::selecting();
    edit.toggle(gbc("Crystal"));
    assert!(edit.is_checked(Platform::Gbc, "Crystal"));
    edit.toggle(gbc("Crystal"));
    assert!(!edit.is_checked(Platform::Gbc, "Crystal"));
}

#[test]
fn motion_soft_jiggle_stays_within_1_6() {
    let peak = (0..2000)
        .map(|t| soft_jiggle(t, 0.0).abs())
        .fold(0.0, f32::max);
    assert!(peak > 1.59 && peak <= 1.6, "{peak}");
    assert_ne!(soft_jiggle(100, 0.0), soft_jiggle(100, 0.45));
}
