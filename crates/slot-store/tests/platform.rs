use slot_store::Platform;

#[cfg(not(feature = "nds"))]
#[test]
fn every_platform_has_a_directory() {
    let names: Vec<&str> = Platform::ALL.iter().map(|p| p.dir_name()).collect();
    assert_eq!(
        names,
        vec!["GBA", "GBAV", "GBC", "GB", "GG", "NES", "SMS", "SNES", "MD", "PS1", "PSP", "NEOGEO"]
    );
}

#[cfg(not(feature = "nds"))]
#[test]
fn every_platform_is_a_shelf_of_its_own() {
    assert_eq!(
        Platform::ALL,
        [
            Platform::Gba,
            Platform::Gbav,
            Platform::Gbc,
            Platform::Gb,
            Platform::Gg,
            Platform::Nes,
            Platform::Sms,
            Platform::Snes,
            Platform::Md,
            Platform::Ps1,
            Platform::Psp,
            Platform::NeoGeo,
        ]
    );
    for (i, p) in Platform::ALL.iter().enumerate() {
        assert!(
            !Platform::ALL[..i].contains(p),
            "{p:?} is named twice in the ring, so two shelves would hold one platform"
        );
    }
}

#[test]
fn each_platform_takes_only_its_own_extensions() {
    assert!(Platform::Gba.accepts(std::path::Path::new("Metroid Fusion.gba")));
    assert!(!Platform::Gba.accepts(std::path::Path::new("Tetris.gb")));
    assert!(Platform::Gb.accepts(std::path::Path::new("Tetris.gb")));
    assert!(Platform::Gb.accepts(std::path::Path::new("Tetris.gbc")));
    assert!(!Platform::Gb.accepts(std::path::Path::new("Metroid Fusion.gba")));
    assert!(Platform::Gba.accepts(std::path::Path::new("Shrek.GBA")));
    assert!(Platform::Gbav.accepts(std::path::Path::new("Shrek.gba")));
    assert!(!Platform::Gbav.accepts(std::path::Path::new("Tetris.gb")));
    assert!(Platform::Md.accepts(std::path::Path::new("Sonic the Hedgehog (USA, Europe).md")));
    assert!(Platform::Md.accepts(std::path::Path::new("Streets of Rage.gen")));
    assert!(Platform::Sms.accepts(std::path::Path::new("Alex Kidd.sms")));
    assert!(Platform::Gg.accepts(std::path::Path::new("Shinobi.gg")));
    assert!(!Platform::Gg.accepts(std::path::Path::new("Alex Kidd.sms")));
}

#[test]
fn gba_video_runs_on_gba_hardware() {
    assert_eq!(Platform::Gbav.hardware(), Platform::Gba);
    assert_eq!(Platform::Gbav.picture(), Platform::Gba.picture());
    for p in [Platform::Gba, Platform::Gb, Platform::Gbc] {
        assert_eq!(p.hardware(), p);
    }
}

#[cfg(feature = "nds")]
#[test]
fn nds_is_a_platform_with_its_own_folder() {
    use std::path::Path;
    assert_eq!(Platform::Nds.dir_name(), "NDS");
    assert_eq!(Platform::Nds.name(), "Nintendo DS");
    assert_eq!(Platform::Nds.picture(), (256, 192));
    assert_eq!(Platform::Nds.hardware(), Platform::Nds);
    assert!(Platform::Nds.accepts(Path::new("Mario Kart DS.NDS")));
    assert!(!Platform::Gba.accepts(Path::new("Mario Kart DS.nds")));
    assert!(!Platform::Nds.accepts(Path::new("Emerald.gba")));
    assert_eq!(
        Platform::ALL,
        [
            Platform::Nds,
            Platform::Gba,
            Platform::Gbav,
            Platform::Gbc,
            Platform::Gb,
            Platform::Gg,
            Platform::Nes,
            Platform::Sms,
            Platform::Snes,
            Platform::Md,
            Platform::Ps1,
            Platform::Psp,
            Platform::NeoGeo,
        ]
    );
}

#[cfg(not(feature = "nds"))]
#[test]
fn an_sp_build_has_no_nds_platform() {
    assert!(Platform::ALL.iter().all(|p| p.dir_name() != "NDS"));
}

#[test]
fn neo_geo_selects_the_core_by_format_and_excludes_bios_archives() {
    use slot_store::Core;

    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Games/NEOGEO");
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["AES.ZIP", "neogeo.zip", "Example.NEO", "example.zip", "mslug.zip", "Example.chd"] {
        std::fs::write(folder.join(file), b"").unwrap();
    }
    let carts = slot_store::scan(root.path()).unwrap();
    assert_eq!(carts.len(), 2);
    assert!(carts.iter().all(|cart| cart.platform == Platform::NeoGeo));
    assert_eq!(carts[0].stem, "Example");
    assert_eq!(carts[0].core(root.path(), Core::Mgba), Core::Geolith);
    assert_eq!(carts[1].stem, "mslug");
    assert_eq!(carts[1].core(root.path(), Core::Mgba), Core::Fbneo);
    assert!(Platform::NeoGeo.is_console());
    assert!(!Core::Geolith.runs(Platform::Gba));
    assert!(!Core::Fbneo.runs(Platform::Gba));
}

#[test]
fn the_playstation_takes_disc_images_and_nothing_else() {
    for name in ["Crash.cue", "Crash.CHD", "Final Fantasy VII.m3u", "Game.pbp", "Game.iso"] {
        assert!(Platform::Ps1.accepts(std::path::Path::new(name)), "{name}");
    }
    for name in ["Crash.bin", "Metroid Fusion.gba", "Tetris.gb"] {
        assert!(!Platform::Ps1.accepts(std::path::Path::new(name)), "{name}");
    }
    assert!(!Platform::Gba.accepts(std::path::Path::new("Crash.cue")));
    assert!(Platform::Ps1.is_console());
    assert_eq!(Platform::Ps1.hardware(), Platform::Ps1);
}

#[test]
fn the_playstation_runs_on_pcsx_and_no_game_boy_core_runs_it() {
    use slot_store::Core;
    assert!(Core::Pcsx.runs(Platform::Ps1));
    assert!(!Core::Pcsx.runs(Platform::Gba));
    assert!(!Core::Mgba.runs(Platform::Ps1));
    assert!(!Core::Gpsp.runs(Platform::Ps1));
    assert!(!Core::Gambatte.runs(Platform::Ps1));
    assert_eq!(Core::pair(Platform::Ps1), [Core::Pcsx, Core::Pcsx]);
    assert_eq!(Core::Pcsx.as_str(), "pcsx_rearmed");
    assert_eq!(Core::parse("pcsx_rearmed"), Some(Core::Pcsx));
}

#[test]
fn the_super_nintendo_takes_its_rom_extensions_and_runs_on_snes9x() {
    use slot_store::Core;
    for name in ["Zelda.sfc", "Mario World.SMC", "Game.swc", "Game.fig"] {
        assert!(Platform::Snes.accepts(std::path::Path::new(name)), "{name}");
    }
    assert!(!Platform::Snes.accepts(std::path::Path::new("Zelda.gba")));
    assert!(Core::Snes9x.runs(Platform::Snes));
    assert!(!Core::Snes9x.runs(Platform::Gba));
    assert!(!Core::Mgba.runs(Platform::Snes));
    assert_eq!(Core::Snes9x.as_str(), "snes9x");
}

#[test]
fn the_game_boy_cores_still_run_every_handheld() {
    use slot_store::Core;
    for p in [Platform::Gba, Platform::Gbav, Platform::Gb, Platform::Gbc] {
        assert!(Core::Mgba.runs(p), "{p:?}");
        assert!(!p.is_console(), "{p:?}");
    }
}

#[test]
fn the_nes_takes_its_rom_extensions_and_runs_on_fceumm() {
    use slot_store::Core;
    for name in ["Zelda.nes", "Metroid.NES", "Zelda no Densetsu.fds"] {
        assert!(Platform::Nes.accepts(std::path::Path::new(name)), "{name}");
    }
    assert!(!Platform::Nes.accepts(std::path::Path::new("Zelda.sfc")));
    assert!(!Platform::Snes.accepts(std::path::Path::new("Zelda.nes")));
    assert!(Platform::Nes.is_console());
    assert!(Core::Fceumm.runs(Platform::Nes));
    assert!(!Core::Fceumm.runs(Platform::Snes));
    assert!(!Core::Mgba.runs(Platform::Nes));
    assert_eq!(Core::Fceumm.as_str(), "fceumm");
    assert_eq!(Platform::Nes.dir_name(), "NES");
}

#[test]
fn the_psp_takes_umd_images_from_its_own_folder_and_runs_on_ppsspp() {
    use slot_store::Core;
    for name in ["Crisis Core.iso", "Patapon.CSO", "EBOOT.PBP", "Lumines.chd"] {
        assert!(Platform::Psp.accepts(std::path::Path::new(name)), "{name}");
    }
    assert!(!Platform::Psp.accepts(std::path::Path::new("Crash.cue")));
    assert_eq!(Platform::Psp.dir_name(), "PSP");
    assert!(Platform::Psp.is_console());
    assert!(Core::Ppsspp.runs(Platform::Psp));
    assert!(!Core::Ppsspp.runs(Platform::Ps1));
    assert!(!Core::Pcsx.runs(Platform::Psp));
    assert_eq!(Core::Ppsspp.as_str(), "ppsspp");
}
