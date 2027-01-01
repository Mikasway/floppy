use slot_store::Platform;

#[cfg(not(feature = "nds"))]
#[test]
fn every_platform_has_a_directory() {
    let names: Vec<&str> = Platform::ALL.iter().map(|p| p.dir_name()).collect();
    assert_eq!(
        names,
        vec!["GBA", "GBAV", "GBC", "GB", "GG", "NES", "SMS", "SNES", "MD", "PS1", "DC", "PSP", "NEOGEO", "TIC80", "PORTS"]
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
            Platform::Dc,
            Platform::Psp,
            Platform::NeoGeo,
            Platform::Tic80,
            Platform::Port,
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
fn a_dreamcast_game_is_shown_once_and_plays_on_nodosumi() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Games/DC");
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["A (Disc 1).chd", "A (Disc 2).chd", "b.gdi", "track01.bin", "track02.raw", "c.cdi", "d.zip"] {
        std::fs::write(folder.join(name), b"x").unwrap();
    }
    std::fs::write(folder.join("A.m3u"), "A (Disc 1).chd\nA (Disc 2).chd\n").unwrap();
    let mut shown: Vec<String> = slot_store::scan(root.path()).unwrap().into_iter().map(|cart| {
        assert_eq!(cart.platform, Platform::Dc);
        assert_eq!(cart.core(root.path(), slot_store::Core::Mgba), slot_store::Core::Nodosumi);
        cart.stem
    }).collect();
    shown.sort();
    assert_eq!(shown, ["A", "b", "c"]);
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
            Platform::Dc,
            Platform::Psp,
            Platform::NeoGeo,
            Platform::Tic80,
            Platform::Port,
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

fn write_zip(path: &std::path::Path, entries: &[(&str, &[u8])]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn zipped_cartridges_are_listed_read_and_unpacked_to_play() {
    use slot_store::{archive, Core};

    let root = tempfile::tempdir().unwrap();
    let games = root.path().join("Games");
    for dir in ["GBA", "GB", "PS1", "NEOGEO"] {
        std::fs::create_dir_all(games.join(dir)).unwrap();
    }
    let mut rom = vec![0u8; 0x200];
    rom[0xa0..0xa9].copy_from_slice(b"ZIPPED GA");
    rom[0xac..0xb0].copy_from_slice(b"AZPE");
    let zipped = games.join("GBA/Zipped Game (Europe).zip");
    write_zip(
        &zipped,
        &[
            ("__MACOSX/._Zipped Game.gba", b"junk"),
            ("readme.txt", b"read me"),
            ("Zipped Game.gba", &rom),
        ],
    );
    write_zip(&games.join("GBA/Both.zip"), &[("Both.gba", &rom)]);
    std::fs::write(games.join("GBA/both.gba"), &rom).unwrap();
    write_zip(&games.join("GB/Tetris.zip"), &[("Tetris.gb", &[0u8; 0x150])]);
    write_zip(&games.join("PS1/Disc.zip"), &[("Disc.cue", b"FILE")]);
    write_zip(&games.join("NEOGEO/mslug.zip"), &[("201-p1.p1", b"P1")]);

    let carts = slot_store::scan(root.path()).unwrap();
    let names: Vec<_> = carts
        .iter()
        .map(|c| (c.platform, c.rom.file_name().unwrap().to_str().unwrap()))
        .collect();
    assert_eq!(
        names,
        [
            (Platform::Gba, "both.gba"),
            (Platform::Gba, "Zipped Game (Europe).zip"),
            (Platform::Gb, "Tetris.zip"),
            (Platform::NeoGeo, "mslug.zip"),
        ]
    );
    assert!(!Platform::Ps1.takes_zip() && !Platform::Psp.takes_zip());
    assert_eq!(carts[3].core(root.path(), Core::Mgba), Core::Fbneo);

    assert_eq!(
        slot_store::header_title_code(&zipped),
        Some(("ZIPPED GA".to_string(), "AZPE".to_string()))
    );
    assert_eq!(archive::rom_len(&zipped).unwrap(), rom.len() as u64);

    let tmp = root.path().join("tmp");
    let played = archive::playable_rom(&zipped, "Zipped Game (Europe)", &tmp).unwrap();
    assert_eq!(played, tmp.join("Zipped Game (Europe).gba"));
    assert_eq!(std::fs::read(&played).unwrap(), rom);
    // The next game takes the folder's place: one unpacked ROM at a time.
    let tetris = archive::playable_rom(&games.join("GB/Tetris.zip"), "Tetris", &tmp).unwrap();
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 1);
    assert_eq!(tetris, tmp.join("Tetris.gb"));
    // A romset and a plain file are handed over as they are.
    let set = games.join("NEOGEO/mslug.zip");
    assert_eq!(archive::playable_rom(&set, "mslug", &tmp).unwrap(), set);
    let plain = games.join("GBA/both.gba");
    assert_eq!(archive::playable_rom(&plain, "both", &tmp).unwrap(), plain);
}
