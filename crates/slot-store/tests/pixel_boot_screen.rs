use slot_store::{read_slot_state, write_slot_state, SlotState};

#[test]
fn pixel_mode_starts_off_with_slots_own_boot_screen() {
    let s = SlotState::default();
    assert!(!s.pixel_ui);
    assert_eq!(s.boot_screen, "");
}

#[test]
fn pixel_mode_and_the_boot_screen_survive_a_restart() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let s = SlotState {
        pixel_ui: true,
        boot_screen: "Pixel Nuit".into(),
        pixel_wallpapers_given: true,
        collection_wallpapers_given: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    assert!(back.pixel_ui);
    assert_eq!(back.boot_screen, "Pixel Nuit");
    assert!(back.pixel_wallpapers_given);
    assert!(back.collection_wallpapers_given);
}

#[test]
fn the_defaults_write_nothing_for_them() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    write_slot_state(d.path(), &SlotState::default()).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    assert!(!text.contains("pixel_ui"), "{text}");
    assert!(!text.contains("boot_screen"), "{text}");
    assert!(!text.contains("pixel_wallpapers"), "{text}");
}
