use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use slot_store::{check_game, duplicates, Blocker, Core, Platform};

fn card() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn put(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    path
}

fn zip_with(root: &Path, rel: &str, names: &[&str]) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for name in names {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"rom").unwrap();
    }
    zip.finish().unwrap();
    path
}

/// A CHD header as MAME's chd.h lays it out: tag, header length, version, big-endian.
fn chd(version: u32, length: u32) -> Vec<u8> {
    let mut bytes = b"MComprHD".to_vec();
    bytes.extend(length.to_be_bytes());
    bytes.extend(version.to_be_bytes());
    bytes.resize(length.max(16) as usize, 0);
    bytes
}

/// Every file under `root` with its size and modification time: the check must leave it as is.
fn snapshot(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut all = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let meta = entry.metadata().unwrap();
            match meta.is_dir() {
                true => dirs.push(entry.path()),
                false => all.push((entry.path(), meta.len(), meta.modified().unwrap())),
            }
        }
    }
    all.sort();
    all
}

#[test]
fn a_whole_game_has_nothing_against_it() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Game (Track 1).bin", b"data");
    put(root, "Games/PS1/Game (Track 2).bin", b"audio");
    let cue = put(
        root,
        "Games/PS1/Game.cue",
        b"FILE \"Game (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\nFILE \"Game (Track 2).bin\" BINARY\r\n  TRACK 02 AUDIO\r\n    INDEX 01 00:00:00\r\n",
    );
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    let rom = put(root, "Games/GBA/Game.gba", b"rom");
    assert_eq!(check_game(root, &rom, Platform::Gba, Core::Mgba), vec![]);
    // PlayStation's BIOS is optional (PCSX ReARMed falls back to its own): never asked for.
    let chd = put(root, "Games/PS1/Other.chd", &chd(5, 124));
    assert_eq!(check_game(root, &chd, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn a_cue_naming_an_absent_file_says_which_and_where() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Game (Track 1).bin", b"data");
    let cue = put(
        root,
        "Games/PS1/Game.cue",
        b"FILE \"Game (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\nFILE \"Game (Track 2).bin\" BINARY\n  TRACK 02 AUDIO\n    INDEX 01 00:00:00\n",
    );
    assert_eq!(
        check_game(root, &cue, Platform::Ps1, Core::Pcsx),
        vec![Blocker::CueFile {
            cue: "Game.cue".into(),
            file: "Game (Track 2).bin".into(),
            track: Some(2),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn a_cue_whose_only_file_is_absent_is_caught_too() {
    let card = card();
    let root = card.path();
    let cue = put(
        root,
        "Games/PS1/Solo.cue",
        b"\xef\xbb\xbfFILE Solo.bin BINARY\n  TRACK 01 MODE2/2352\n",
    );
    assert_eq!(
        check_game(root, &cue, Platform::Ps1, Core::Pcsx),
        vec![Blocker::CueFile {
            cue: "Solo.cue".into(),
            file: "Solo.bin".into(),
            track: Some(1),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn a_cue_written_with_the_ripper_s_own_folder_finds_the_file_beside_it() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Rip.bin", b"data");
    let cue = put(
        root,
        "Games/PS1/Rip.cue",
        b"FILE \"C:\\Rips\\PS1\\Rip.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
    );
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    fs::remove_file(root.join("Games/PS1/Rip.bin")).unwrap();
    assert_eq!(
        check_game(root, &cue, Platform::Ps1, Core::Pcsx),
        vec![Blocker::CueFile {
            cue: "Rip.cue".into(),
            file: "Rip.bin".into(),
            track: Some(1),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn a_cue_that_lists_no_file_cannot_be_read() {
    let card = card();
    let root = card.path();
    let cue = put(root, "Games/PS1/Empty.cue", b"REM nothing here\n");
    assert_eq!(
        check_game(root, &cue, Platform::Ps1, Core::Pcsx),
        vec![Blocker::Unreadable {
            file: "Empty.cue".into(),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn a_name_the_cue_s_encoding_garbled_is_given_the_benefit_of_the_doubt() {
    let card = card();
    let root = card.path();
    // Latin-1 "é": not UTF-8, so the name cannot be compared with the card's.
    let cue = put(
        root,
        "Games/PS1/Pokemon.cue",
        b"FILE \"Pok\xe9mon.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
    );
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn an_m3u_naming_an_absent_disc_says_which() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Saga (Disc 1).chd", &chd(5, 124));
    let m3u = put(
        root,
        "Games/PS1/Saga.m3u",
        b"# two discs\nSaga (Disc 1).chd\nSaga (Disc 2).chd|Disc 2\n",
    );
    assert_eq!(
        check_game(root, &m3u, Platform::Ps1, Core::Pcsx),
        vec![Blocker::M3uDisc {
            m3u: "Saga.m3u".into(),
            disc: "Saga (Disc 2).chd".into(),
            folder: "Games/PS1/".into(),
        }]
    );
    put(root, "Games/PS1/Saga (Disc 2).chd", &chd(5, 124));
    assert_eq!(check_game(root, &m3u, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn an_m3u_is_checked_down_to_the_tracks_of_its_discs() {
    let card = card();
    let root = card.path();
    put(
        root,
        "Games/PS1/discs/Saga (Disc 1).cue",
        b"FILE \"Saga (Disc 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n",
    );
    put(root, "Games/PS1/Saga (Disc 2).chd", b"not a chd at all");
    let m3u = put(
        root,
        "Games/PS1/Saga.m3u",
        b"discs/Saga (Disc 1).cue\nSaga (Disc 2).chd\n",
    );
    assert_eq!(
        check_game(root, &m3u, Platform::Ps1, Core::Pcsx),
        vec![
            Blocker::CueFile {
                cue: "Saga (Disc 1).cue".into(),
                file: "Saga (Disc 1).bin".into(),
                track: Some(1),
                folder: "Games/PS1/discs/".into(),
            },
            Blocker::Unreadable {
                file: "Saga (Disc 2).chd".into(),
                folder: "Games/PS1/".into(),
            },
        ]
    );
}

#[test]
fn an_empty_m3u_cannot_be_read() {
    let card = card();
    let root = card.path();
    let m3u = put(root, "Games/PS1/None.m3u", b"# nothing\n\n");
    assert_eq!(
        check_game(root, &m3u, Platform::Ps1, Core::Pcsx),
        vec![Blocker::Unreadable {
            file: "None.m3u".into(),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn an_m3u_line_pointing_out_of_the_card_is_neither_opened_nor_blamed() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Saga (Disc 1).chd", &chd(5, 124));
    let m3u = put(
        root,
        "Games/PS1/Saga.m3u",
        b"Saga (Disc 1).chd\n../../../outside.cue\n/etc/elsewhere.cue\n",
    );
    assert_eq!(check_game(root, &m3u, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn a_chd_is_read_at_its_header() {
    let card = card();
    let root = card.path();
    let folder = || "Games/PSP/".to_string();
    let unreadable = |file: &str| {
        vec![Blocker::Unreadable {
            file: file.into(),
            folder: folder(),
        }]
    };
    for (version, length) in [(1, 76), (2, 80), (3, 120), (4, 108), (5, 124)] {
        let good = put(root, "Games/PSP/Good.chd", &chd(version, length));
        assert_eq!(
            check_game(root, &good, Platform::Psp, Core::Ppsspp),
            vec![],
            "version {version}"
        );
    }
    let empty = put(root, "Games/PSP/Empty.chd", b"");
    assert_eq!(
        check_game(root, &empty, Platform::Psp, Core::Ppsspp),
        unreadable("Empty.chd")
    );
    let iso = put(root, "Games/PSP/Renamed.chd", &[0u8; 4096]);
    assert_eq!(
        check_game(root, &iso, Platform::Psp, Core::Ppsspp),
        unreadable("Renamed.chd")
    );
    let future = put(root, "Games/PSP/Future.chd", &chd(9, 124));
    assert_eq!(
        check_game(root, &future, Platform::Psp, Core::Ppsspp),
        unreadable("Future.chd")
    );
    let mut cut = chd(5, 124);
    cut.truncate(60);
    let cut = put(root, "Games/PSP/Cut.chd", &cut);
    assert_eq!(
        check_game(root, &cut, Platform::Psp, Core::Ppsspp),
        unreadable("Cut.chd")
    );
}

#[test]
fn geolith_asks_for_one_of_its_two_bios() {
    let card = card();
    let root = card.path();
    let neo = put(root, "Games/NEOGEO/mslug.neo", b"neo");
    assert_eq!(
        check_game(root, &neo, Platform::NeoGeo, Core::Geolith),
        vec![Blocker::Bios {
            any_of: &["neogeo.zip", "aes.zip"],
            folder: "BIOS/".into(),
        }]
    );
    put(root, "BIOS/aes.zip", b"zip");
    assert_eq!(check_game(root, &neo, Platform::NeoGeo, Core::Geolith), vec![]);
    fs::remove_file(root.join("BIOS/aes.zip")).unwrap();
    put(root, "BIOS/neogeo.zip", b"zip");
    assert_eq!(check_game(root, &neo, Platform::NeoGeo, Core::Geolith), vec![]);
}

#[test]
fn fbneo_asks_for_neogeo_zip_wherever_it_reads_it() {
    let card = card();
    let root = card.path();
    let set = zip_with(root, "Games/NEOGEO/mslug.zip", &["201-p1.p1", "201-s1.s1"]);
    assert_eq!(
        check_game(root, &set, Platform::NeoGeo, Core::Fbneo),
        vec![Blocker::Bios {
            any_of: &["neogeo.zip"],
            folder: "BIOS/fbneo/".into(),
        }]
    );
    for place in ["BIOS/fbneo/neogeo.zip", "BIOS/neogeo.zip", "Games/NEOGEO/neogeo.zip"] {
        put(root, place, b"zip");
        assert_eq!(
            check_game(root, &set, Platform::NeoGeo, Core::Fbneo),
            vec![],
            "{place}"
        );
        fs::remove_file(root.join(place)).unwrap();
    }
}

#[test]
fn a_romset_that_carries_its_own_bios_asks_for_none() {
    let card = card();
    let root = card.path();
    let set = zip_with(root, "Games/NEOGEO/full.zip", &["201-p1.p1", "000-lo.lo", "sp-s2.sp1"]);
    assert_eq!(check_game(root, &set, Platform::NeoGeo, Core::Fbneo), vec![]);
    // A set that cannot be listed is not blamed for a BIOS it may hold.
    let broken = put(root, "Games/NEOGEO/broken.zip", b"not a zip");
    assert_eq!(check_game(root, &broken, Platform::NeoGeo, Core::Fbneo), vec![]);
}

#[test]
fn a_disk_system_game_asks_for_disksys_rom_on_both_nes_cores() {
    let card = card();
    let root = card.path();
    let fds = put(root, "Games/NES/Zelda.FDS", b"fds");
    let nes = put(root, "Games/NES/Mario.nes", b"nes");
    for core in [Core::Nestopia, Core::Fceumm] {
        assert_eq!(
            check_game(root, &fds, Platform::Nes, core),
            vec![Blocker::Bios {
                any_of: &["disksys.rom"],
                folder: "BIOS/".into(),
            }]
        );
        assert_eq!(check_game(root, &nes, Platform::Nes, core), vec![]);
    }
    put(root, "BIOS/disksys.rom", b"bios");
    assert_eq!(check_game(root, &fds, Platform::Nes, Core::Nestopia), vec![]);
}

#[test]
fn checking_writes_nothing_and_removes_nothing() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/A.bin", b"same bytes");
    put(root, "Games/PS1/A.iso", b"same bytes");
    put(root, "Games/PS1/B.iso", b"same bytes");
    let cue = put(root, "Games/PS1/Game.cue", b"FILE \"gone.bin\" BINARY\n");
    let m3u = put(root, "Games/PS1/Saga.m3u", b"gone.chd\n");
    let neo = put(root, "Games/NEOGEO/mslug.neo", b"neo");
    let before = snapshot(root);
    assert!(!check_game(root, &cue, Platform::Ps1, Core::Pcsx).is_empty());
    assert!(!check_game(root, &m3u, Platform::Ps1, Core::Pcsx).is_empty());
    assert!(!check_game(root, &neo, Platform::NeoGeo, Core::Geolith).is_empty());
    assert_eq!(duplicates(root).len(), 1);
    assert_eq!(snapshot(root), before);
}

#[test]
fn the_same_game_under_two_names_is_found_once() {
    let card = card();
    let root = card.path();
    let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let mut other = big.clone();
    *other.last_mut().unwrap() ^= 1;
    put(root, "Games/GBA/Emerald.gba", &big);
    put(root, "Games/GBA/Pokemon Emerald (USA).gba", &big);
    put(root, "Games/GBA/Same size, last byte apart.gba", &other);
    put(root, "Games/GBA/Short.gba", b"short");
    put(root, "Games/SNES/Zelda.sfc", b"zelda");
    put(root, "Games/SNES/Zelda (Europe).smc", b"zelda");
    put(root, "Games/SNES/.Zelda hidden.sfc", b"zelda");
    put(root, "Games/SNES/notes.txt", b"zelda");
    put(root, "Games/NES/Empty one.nes", b"");
    put(root, "Games/NES/Empty two.nes", b"");
    let found = duplicates(root);
    let names = |group: &Vec<PathBuf>| -> Vec<String> {
        group
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(names(&found[0]), ["Emerald.gba", "Pokemon Emerald (USA).gba"]);
    assert_eq!(names(&found[1]), ["Zelda (Europe).smc", "Zelda.sfc"]);
}

#[test]
fn a_card_without_twins_has_no_duplicates() {
    let card = card();
    let root = card.path();
    put(root, "Games/GBA/One.gba", b"one");
    put(root, "Games/GBA/Two.gba", b"two");
    assert!(duplicates(root).is_empty());
    assert!(duplicates(&root.join("nowhere")).is_empty());
}

#[test]
fn a_launch_check_costs_next_to_nothing() {
    let card = card();
    let root = card.path();
    let mut sheet = String::new();
    for track in 1..=40 {
        put(root, &format!("Games/PS1/Long (Track {track:02}).bin"), b"track");
        sheet.push_str(&format!(
            "FILE \"Long (Track {track:02}).bin\" BINARY\n  TRACK {track:02} AUDIO\n    INDEX 01 00:00:00\n"
        ));
    }
    let cue = put(root, "Games/PS1/Long.cue", sheet.as_bytes());
    let set = zip_with(root, "Games/NEOGEO/mslug.zip", &["201-p1.p1"; 1]);
    put(root, "BIOS/fbneo/neogeo.zip", b"zip");
    let began = std::time::Instant::now();
    const RUNS: u32 = 50;
    for _ in 0..RUNS {
        assert!(check_game(root, &cue, Platform::Ps1, Core::Pcsx).is_empty());
        assert!(check_game(root, &set, Platform::NeoGeo, Core::Fbneo).is_empty());
    }
    let each = began.elapsed() / (RUNS * 2);
    println!("check_game: {:.3} ms a game (40-track cue, Neo Geo set)", each.as_secs_f64() * 1e3);
    assert!(each.as_millis() < 50, "{each:?} a game");
}
