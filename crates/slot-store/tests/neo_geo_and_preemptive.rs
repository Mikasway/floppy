use slot_store::{read_slot_state, write_slot_state, GameLanguage, NeoGeoBios, NeoGeoRegion, SlotState};

#[test]
fn the_neo_geo_starts_on_auto_in_the_usa_and_preemptive_frames_off() {
    let s = SlotState::default();
    assert_eq!(s.neogeo_bios, NeoGeoBios::Auto);
    assert_eq!(s.neogeo_region, NeoGeoRegion::Usa);
    assert_eq!(s.preemptive_frames, 0);
}

#[test]
fn the_neo_geo_choice_and_preemptive_frames_survive_a_restart() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let s = SlotState {
        neogeo_bios: NeoGeoBios::UniBios,
        neogeo_region: NeoGeoRegion::Japan,
        game_language: GameLanguage::Spanish,
        preemptive_frames: 2,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let back = read_slot_state(d.path());
    assert_eq!(back.neogeo_bios, NeoGeoBios::UniBios);
    assert_eq!(back.neogeo_region, NeoGeoRegion::Japan);
    assert_eq!(back.game_language, GameLanguage::Spanish);
    assert_eq!(back.preemptive_frames, 2);
}

#[test]
fn a_card_written_before_the_settings_reads_with_their_defaults() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let s = SlotState {
        neogeo_bios: NeoGeoBios::Mvs,
        preemptive_frames: 1,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let path = d.path().join("Config/slot.state");
    let old: String = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("neogeo_") && !l.starts_with("preemptive_frames="))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&path, old.clone() + "preemptive_frames=9\n").unwrap();
    let back = read_slot_state(d.path());
    assert_eq!(back.neogeo_bios, NeoGeoBios::Auto);
    assert_eq!(back.preemptive_frames, 0, "an impossible count is not taken");
}
