use slot_store::{read_slot_state, write_slot_state, SlotState};

#[test]
fn slots_own_boot_screen_is_the_default() {
    let s = SlotState::default();
    assert_eq!(s.boot_screen, "");
}

#[test]
fn the_boot_screen_survives_a_restart() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let s = SlotState {
        boot_screen: "Pixel Nuit".into(),
        pixel_wallpapers_given: true,
        collection_wallpapers_given: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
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

#[test]
fn legacy_pixel_flags_do_not_change_any_setting() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("Config");
    std::fs::create_dir(&config).unwrap();
    let state = SlotState {
        appearance: slot_store::Appearance::Light,
        volume: 12,
        language_picked: true,
        boot_screen: "Pixel Nuit".into(),
        ..SlotState::default()
    };
    write_slot_state(dir.path(), &state).unwrap();
    let expected = read_slot_state(dir.path());
    let path = config.join("slot.state");
    let clean = std::fs::read_to_string(&path).unwrap();
    for flag in [0, 1] {
        std::fs::write(&path, format!("{clean}pixel_ui={flag}\n")).unwrap();
        assert_eq!(read_slot_state(dir.path()), expected);
        write_slot_state(dir.path(), &expected).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), clean);
    }
}
