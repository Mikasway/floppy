use slot_store::{core_for_platform, read_selected_cores, write_selected_core, Core, Platform};
use tempfile::tempdir;

fn core_for(root: &std::path::Path, stem: &str) -> Core {
    core_for_platform(root, stem, Platform::Gba, Core::Mgba)
}

fn root_with(ini: Option<&str>) -> tempfile::TempDir {
    let d = tempdir().unwrap();
    std::fs::create_dir(d.path().join("Config")).unwrap();
    if let Some(text) = ini {
        std::fs::write(d.path().join("Config/selected_core.txt"), text).unwrap();
    }
    d
}

#[test]
fn absent_file_means_everything_defaults() {
    let d = root_with(None);
    assert!(read_selected_cores(d.path()).is_empty());
    assert_eq!(core_for(d.path(), "Emerald"), Core::Mgba);
}

#[test]
fn a_listed_stem_gets_its_core() {
    let d = root_with(Some("Pokemon - Emerald Version (USA, Europe) = gpsp\n"));
    assert_eq!(
        core_for(d.path(), "Pokemon - Emerald Version (USA, Europe)"),
        Core::Gpsp
    );
}

#[test]
fn an_unlisted_stem_defaults_to_mgba() {
    let d = root_with(Some("Emerald = gpsp\n"));
    assert_eq!(core_for(d.path(), "Metroid Fusion"), Core::Mgba);
}

#[test]
fn malformed_lines_are_ignored_rather_than_fatal() {
    let d = root_with(Some(concat!(
        "\n",
        "# a comment\n",
        "; another comment\n",
        "[cores]\n",
        "no equals sign here\n",
        "Emerald = notacore\n",
        "  Spaced Out   =   gpsp  \n",
        "= gpsp\n",
        "Trailing =\n",
    )));
    let map = read_selected_cores(d.path());
    assert_eq!(
        map.get("Spaced Out"),
        Some(&Core::Gpsp),
        "whitespace not trimmed"
    );
    assert_eq!(
        map.get("Emerald"),
        None,
        "an unknown core name must not be stored"
    );
    assert_eq!(core_for(d.path(), "Emerald"), Core::Mgba);
    assert_eq!(map.len(), 1, "only the one good line should survive");
}

#[test]
fn a_later_duplicate_wins() {
    let d = root_with(Some("Emerald = mgba\nEmerald = gpsp\n"));
    assert_eq!(core_for(d.path(), "Emerald"), Core::Gpsp);
}

#[test]
fn the_last_line_for_a_cart_wins_even_when_it_is_the_typo() {
    let d = root_with(Some("Emerald = gpsp\nEmerald = notacore\n"));
    assert_eq!(
        core_for(d.path(), "Emerald"),
        Core::Mgba,
        "a line the later one superseded is still in force"
    );
    assert_eq!(
        read_selected_cores(d.path()).get("Emerald"),
        None,
        "the map and core_for read the same two lines differently"
    );

    let d = root_with(Some("Emerald = notacore\nEmerald = gpsp\n"));
    assert_eq!(core_for(d.path(), "Emerald"), Core::Gpsp);
    assert_eq!(
        read_selected_cores(d.path()).get("Emerald"),
        Some(&Core::Gpsp)
    );
}

#[test]
fn core_names_round_trip() {
    for c in Core::ALL {
        assert_eq!(Core::parse(c.as_str()), Some(c));
    }
    assert_eq!(
        Core::parse("MGBA"),
        Some(Core::Mgba),
        "case is not the user's problem"
    );
    assert_eq!(Core::parse("nonsense"), None);
    assert_eq!(Core::default(), Core::Mgba);
}

#[test]
fn writing_a_core_creates_the_file_when_absent() {
    let d = root_with(None);
    slot_store::write_selected_core(d.path(), Platform::Gba, "Emerald", Core::Gpsp).unwrap();
    assert_eq!(core_for(d.path(), "Emerald"), Core::Gpsp);
}

#[test]
fn writing_a_core_replaces_that_carts_line_and_leaves_the_rest_alone() {
    let d = root_with(Some(concat!(
        "# my notes\n",
        "\n",
        "Emerald = mgba\n",
        "Metroid Fusion = gpsp\n",
    )));
    slot_store::write_selected_core(d.path(), Platform::Gba, "Emerald", Core::Gpsp).unwrap();

    let text = std::fs::read_to_string(d.path().join("Config/selected_core.txt")).unwrap();
    assert!(
        text.contains("# my notes"),
        "a hand-written comment was destroyed"
    );
    assert!(
        text.contains("Metroid Fusion = gpsp"),
        "another cart's entry was lost"
    );
    assert_eq!(core_for(d.path(), "Emerald"), Core::Gpsp);
    assert_eq!(core_for(d.path(), "Metroid Fusion"), Core::Gpsp);
    assert_eq!(
        text.matches("Emerald").count(),
        1,
        "the old line was left behind"
    );
}

#[test]
fn writing_a_core_appends_a_cart_the_file_has_never_seen() {
    let d = root_with(Some("Emerald = gpsp\n"));
    slot_store::write_selected_core(d.path(), Platform::Gba, "Drill Dozer", Core::Gpsp).unwrap();
    assert_eq!(core_for(d.path(), "Emerald"), Core::Gpsp);
    assert_eq!(core_for(d.path(), "Drill Dozer"), Core::Gpsp);
}

#[test]
fn writing_the_default_still_records_it() {
    let d = root_with(Some("Emerald = gpsp\n"));
    slot_store::write_selected_core(d.path(), Platform::Gba, "Emerald", Core::Mgba).unwrap();
    assert_eq!(core_for(d.path(), "Emerald"), Core::Mgba);
    let text = std::fs::read_to_string(d.path().join("Config/selected_core.txt")).unwrap();
    assert!(text.contains("Emerald = mgba"));
}

#[test]
fn an_unlisted_gb_stem_takes_the_card_default() {
    let d = tempdir().unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gb, Core::Gambatte),
        Core::Gambatte
    );
    assert_eq!(
        core_for_platform(d.path(), "Tetris Chromatic", Platform::Gbc, Core::Gambatte),
        Core::Gambatte
    );
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gb, Core::Mgba),
        Core::Mgba
    );
}

#[test]
fn an_unlisted_gba_stem_stays_mgba() {
    let d = tempdir().unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Emerald", Platform::Gba, Core::Gambatte),
        Core::Mgba
    );
    assert_eq!(
        core_for_platform(d.path(), "Emerald", Platform::Gbav, Core::Gambatte),
        Core::Mgba
    );
}

#[test]
fn a_gb_stem_listed_gpsp_takes_the_card_default() {
    let d = tempdir().unwrap();
    write_selected_core(d.path(), Platform::Gb, "Tetris", Core::Gpsp).unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gb, Core::Gambatte),
        Core::Gambatte
    );
}

#[test]
fn a_gb_stem_listed_mgba_keeps_mgba() {
    let d = tempdir().unwrap();
    write_selected_core(d.path(), Platform::Gb, "Tetris", Core::Mgba).unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gb, Core::Gambatte),
        Core::Mgba
    );
}

#[test]
fn gambatte_round_trips() {
    let d = root_with(None);
    write_selected_core(d.path(), Platform::Gb, "Tetris", Core::Gambatte).unwrap();
    assert_eq!(
        read_selected_cores(d.path()).get("GB/Tetris"),
        Some(&Core::Gambatte)
    );
    assert_eq!(Core::parse("gambatte"), Some(Core::Gambatte));
    assert_eq!(Core::Gambatte.as_str(), "gambatte");
    assert_eq!(Core::Gambatte.text(), "Gambatte");
    assert!(Core::Gambatte.runs(Platform::Gb));
    assert!(Core::Gambatte.runs(Platform::Gbc));
    assert!(!Core::Gambatte.runs(Platform::Gba));
    assert!(!Core::Gambatte.runs(Platform::Gbav));
}

#[test]
fn pairs_by_platform() {
    assert_eq!(Core::pair(Platform::Gba), [Core::Mgba, Core::Gpsp]);
    assert_eq!(Core::pair(Platform::Gbav), [Core::Mgba, Core::Gpsp]);
    assert_eq!(Core::pair(Platform::Gb), [Core::Mgba, Core::Gambatte]);
    assert_eq!(Core::pair(Platform::Gbc), [Core::Mgba, Core::Gambatte]);
}

#[test]
fn a_cart_can_ask_for_a_non_default_core_by_hand() {
    let d = tempfile::tempdir().unwrap();
    write_selected_core(d.path(), Platform::Gba, "Emerald", Core::Gpsp).unwrap();
    assert_ne!(Core::Mgba, Core::Gpsp);
    assert_eq!(
        core_for_platform(d.path(), "Emerald", Platform::Gba, Core::Mgba),
        Core::Gpsp
    );
}

#[test]
fn a_line_naming_a_core_the_platform_cannot_run_is_dropped() {
    let d = root_with(Some("Tetris = gpsp\n"));
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gb, Core::Mgba),
        Core::Mgba
    );
    assert_eq!(
        core_for_platform(d.path(), "Tetris", Platform::Gbc, Core::Mgba),
        Core::Mgba
    );
}

#[test]
fn same_named_games_on_two_systems_keep_their_own_cores() {
    let d = root_with(None);
    write_selected_core(d.path(), Platform::Gba, "Harry Potter", Core::Gpsp).unwrap();
    write_selected_core(d.path(), Platform::Gbc, "Harry Potter", Core::Mgba).unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Harry Potter", Platform::Gba, Core::Gambatte),
        Core::Gpsp
    );
    assert_eq!(
        core_for_platform(d.path(), "Harry Potter", Platform::Gbc, Core::Gambatte),
        Core::Mgba
    );
}

#[test]
fn a_line_without_a_system_still_counts_for_every_system() {
    let d = root_with(Some("Harry Potter = mgba\n"));
    assert_eq!(
        core_for_platform(d.path(), "Harry Potter", Platform::Gba, Core::Gambatte),
        Core::Mgba
    );
    assert_eq!(
        core_for_platform(d.path(), "Harry Potter", Platform::Gbc, Core::Gambatte),
        Core::Mgba
    );
}

#[test]
fn a_line_with_a_system_wins_over_one_without() {
    let d = root_with(Some("GBC/Harry Potter = gambatte\nHarry Potter = mgba\n"));
    assert_eq!(
        core_for_platform(d.path(), "Harry Potter", Platform::Gbc, Core::Mgba),
        Core::Gambatte
    );
}

#[test]
fn writing_a_core_moves_a_line_without_a_system_onto_one_with() {
    let d = root_with(Some("Emerald = mgba\n"));
    write_selected_core(d.path(), Platform::Gba, "Emerald", Core::Gpsp).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/selected_core.txt")).unwrap();
    assert_eq!(text, "GBA/Emerald = gpsp\n");
}

#[cfg(not(feature = "nds"))]
#[test]
fn the_core_list_has_the_handheld_cores_and_the_console_cores() {
    assert_eq!(
        Core::ALL,
        [
            Core::Mgba,
            Core::Gpsp,
            Core::Gambatte,
            Core::Pcsx,
            Core::Snes9x,
            Core::Fceumm,
            Core::Ppsspp,
            Core::Snes9x2005,
            Core::GenesisPlusGx,
            Core::Geolith,
            Core::Fbneo,
            Core::Nestopia,
            Core::Nodosumi,
            Core::Tic80,
        ]
    );
}

#[test]
fn the_sega_games_run_on_genesis_plus_gx() {
    let d = root_with(None);
    for platform in [Platform::Md, Platform::Sms, Platform::Gg] {
        assert_eq!(
            core_for_platform(d.path(), "Sonic", platform, Core::Mgba),
            Core::GenesisPlusGx
        );
        assert!(Core::GenesisPlusGx.runs(platform));
        assert!(!Core::Mgba.runs(platform));
    }
    assert_eq!(Core::parse("genesis_plus_gx"), Some(Core::GenesisPlusGx));
}

#[test]
fn a_console_game_runs_on_its_own_core_whatever_the_card_says() {
    let d = root_with(Some("PS1/Crash = mgba\nSNES/Zelda = gambatte\n"));
    assert_eq!(
        core_for_platform(d.path(), "Crash", Platform::Ps1, Core::Gambatte),
        Core::Pcsx
    );
    assert_eq!(
        core_for_platform(d.path(), "Zelda", Platform::Snes, Core::Gambatte),
        slot_store::default_snes_core()
    );
}

#[cfg(feature = "nds")]
#[test]
fn nds_games_always_run_dsperate() {
    let d = root_with(Some("x=mgba\n"));
    assert_eq!(
        core_for_platform(d.path(), "x", Platform::Nds, Core::Gambatte),
        Core::Dsperate
    );
    assert_eq!(
        core_for_platform(d.path(), "y", Platform::Nds, Core::Mgba),
        Core::Dsperate
    );
    assert!(Core::Dsperate.runs(Platform::Nds));
    assert!(!Core::Dsperate.runs(Platform::Gba));
    assert!(!Core::Mgba.runs(Platform::Nds));
    assert_eq!(Core::parse("dsperate"), Some(Core::Dsperate));
}

#[cfg(feature = "nds")]
#[test]
fn an_nds_game_can_be_moved_to_melonds_by_hand() {
    let d = root_with(None);
    assert_eq!(Core::pair(Platform::Nds), [Core::Dsperate, Core::MelonDs]);
    assert_eq!(Core::parse("melonds"), Some(Core::MelonDs));
    assert_eq!(Core::MelonDs.as_str(), "melonds");
    assert!(Core::MelonDs.runs(Platform::Nds));
    assert!(!Core::MelonDs.runs(Platform::Gba));
    write_selected_core(d.path(), Platform::Nds, "Mario", Core::MelonDs).unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Mario", Platform::Nds, Core::Gambatte),
        Core::MelonDs
    );
    assert_eq!(
        core_for_platform(d.path(), "Zelda", Platform::Nds, Core::Gambatte),
        Core::Dsperate
    );
}

#[cfg(feature = "nds")]
#[test]
fn an_nds_game_with_melonds_states_stays_on_melonds_unless_told_otherwise() {
    let d = root_with(None);
    let r = d.path();
    let ring = slot_store::StateRing::new(r, Platform::Nds, Core::MelonDs, "Mario");
    ring.write_resume(b"resume").unwrap();
    ring.retire_resume("2026-08-09_00-00-01").unwrap();
    assert_eq!(
        core_for_platform(r, "Mario", Platform::Nds, Core::Gambatte),
        Core::MelonDs,
        "a game with states on melonDS went back to DSperate"
    );
    write_selected_core(r, Platform::Nds, "Mario", Core::Dsperate).unwrap();
    assert_eq!(
        core_for_platform(r, "Mario", Platform::Nds, Core::Gambatte),
        Core::Dsperate,
        "the game's own choice comes first"
    );
}

#[test]
fn the_nes_runs_nestopia_unless_told_fceumm() {
    let d = root_with(None);
    assert_eq!(Core::pair(Platform::Nes), [Core::Nestopia, Core::Fceumm]);
    assert_eq!(Core::parse("nestopia"), Some(Core::Nestopia));
    assert_eq!(Core::Nestopia.as_str(), "nestopia");
    assert!(Core::Nestopia.runs(Platform::Nes));
    assert!(!Core::Nestopia.runs(Platform::Snes));
    assert_eq!(
        core_for_platform(d.path(), "Mario", Platform::Nes, Core::Mgba),
        Core::Nestopia
    );
    write_selected_core(d.path(), Platform::Nes, "Mario", Core::Fceumm).unwrap();
    assert_eq!(
        core_for_platform(d.path(), "Mario", Platform::Nes, Core::Mgba),
        Core::Fceumm
    );
}

#[test]
fn an_old_fceumm_choice_still_reads() {
    let d = root_with(Some("NES/Mario = fceumm\nZelda = fceumm\n"));
    assert_eq!(
        core_for_platform(d.path(), "Mario", Platform::Nes, Core::Mgba),
        Core::Fceumm
    );
    assert_eq!(
        core_for_platform(d.path(), "Zelda", Platform::Nes, Core::Mgba),
        Core::Fceumm
    );
}

#[test]
fn an_nes_game_left_mid_play_on_fceumm_stays_on_it() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let left = r.join("States/NES/fceumm/Old Game");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("resume.state"), b"state").unwrap();
    assert_eq!(
        core_for_platform(r, "Old Game", Platform::Nes, Core::Mgba),
        Core::Fceumm,
        "a game with an FCEUmm resume state was moved to a core that cannot open it"
    );
    assert_eq!(
        core_for_platform(r, "Fresh Game", Platform::Nes, Core::Mgba),
        Core::Nestopia
    );
    write_selected_core(r, Platform::Nes, "Old Game", Core::Nestopia).unwrap();
    assert_eq!(
        core_for_platform(r, "Old Game", Platform::Nes, Core::Mgba),
        Core::Nestopia,
        "a core chosen by hand wins over the resume state"
    );
}

#[test]
fn an_nes_game_whose_fceumm_resume_was_retired_keeps_fceumm_for_its_states() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let ring = slot_store::StateRing::new(r, Platform::Nes, Core::Fceumm, "Old Game");
    ring.push(b"by hand", b"png", "2026-08-09_00-00-01").unwrap();
    ring.write_resume(b"resume").unwrap();
    assert!(ring.retire_resume("2026-08-09_00-00-02").unwrap().is_some());
    assert!(!ring.has_resume());
    assert_eq!(
        core_for_platform(r, "Old Game", Platform::Nes, Core::Mgba),
        Core::Fceumm,
        "the states saved on FCEUmm went out of sight once its resume was moved aside"
    );
    let retired_only = slot_store::StateRing::new(r, Platform::Nes, Core::Fceumm, "Other Game");
    retired_only.write_resume(b"resume").unwrap();
    retired_only.retire_resume("2026-08-09_00-00-03").unwrap();
    assert_eq!(
        core_for_platform(r, "Other Game", Platform::Nes, Core::Mgba),
        Core::Fceumm,
        "a retired FCEUmm resume alone still keeps the game on FCEUmm"
    );
}

#[test]
fn a_snes_game_left_mid_play_on_snes9x_stays_on_it() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    slot_store::set_default_snes_core(Core::Snes9x2005);
    assert_eq!(
        core_for_platform(r, "Fresh Game", Platform::Snes, Core::Mgba),
        Core::Snes9x2005
    );
    let left = r.join("States/SNES/snes9x/Old Game");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("resume.state"), b"state").unwrap();
    assert_eq!(
        core_for_platform(r, "Old Game", Platform::Snes, Core::Mgba),
        Core::Snes9x,
        "a game with a Snes9x resume state was moved to a core that cannot open it"
    );
}
