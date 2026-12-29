use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use slot_store::{check_game, duplicates, launch_blockers, Blocker, Core, Platform};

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
fn nodosumi_asks_for_the_dreamcasts_bios() {
    let card = card();
    let root = card.path();
    let game = put(root, "Games/DC/Game.chd", &chd(5, 124));
    assert_eq!(
        check_game(root, &game, Platform::Dc, Core::Nodosumi),
        vec![Blocker::Bios { any_of: &["boot.bin"], folder: "BIOS/dc/".into() }]
    );
    put(root, "BIOS/dc/boot.bin", b"bios");
    assert_eq!(check_game(root, &game, Platform::Dc, Core::Nodosumi), vec![]);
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
    let set = zip_with(root, "Games/NEOGEO/mslug.zip", &["201-p1.p1", "201-s1.s1", "201-c1.c1"]);
    assert_eq!(
        check_game(root, &set, Platform::NeoGeo, Core::Fbneo),
        vec![Blocker::Bios {
            any_of: &["neogeo.zip"],
            folder: "BIOS/fbneo/".into(),
        }]
    );
    for place in [
        "BIOS/fbneo/neogeo.zip",
        "BIOS/neogeo.zip",
        "Games/NEOGEO/neogeo.zip",
        "BIOS/fbneo/neogeo.7z",
    ] {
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
    let set = zip_with(
        root,
        "Games/NEOGEO/full.zip",
        &["201-p1.p1", "201-c1.c1", "roms/000-LO.LO", "sp-s2.sp1"],
    );
    assert_eq!(check_game(root, &set, Platform::NeoGeo, Core::Fbneo), vec![]);
    // FinalBurn Neo plays other boards from the same folder: they need no Neo Geo BIOS.
    let other = zip_with(root, "Games/NEOGEO/sf2.zip", &["sf2_29b.bin", "sf2.03", "sf2_9.bin"]);
    assert_eq!(check_game(root, &other, Platform::NeoGeo, Core::Fbneo), vec![]);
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
    // No BIOS on the card: the romset itself is listed, the dearest case.
    let names: Vec<String> = (0..60).map(|n| format!("201-c{n}.c1")).chain(["201-p1.p1".into()]).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let set = zip_with(root, "Games/NEOGEO/mslug.zip", &names);
    let began = std::time::Instant::now();
    const RUNS: u32 = 50;
    for _ in 0..RUNS {
        assert!(check_game(root, &cue, Platform::Ps1, Core::Pcsx).is_empty());
        assert!(launch_blockers(root, &cue, Platform::Ps1, Core::Pcsx).is_empty());
        assert_eq!(launch_blockers(root, &set, Platform::NeoGeo, Core::Fbneo).len(), 1);
    }
    let each = began.elapsed() / (RUNS * 3);
    println!("a check: {:.3} ms a game (40-track cue whole and at launch, Neo Geo set listed)", each.as_secs_f64() * 1e3);
    // A wide margin: this guards against reading the card, not against a busy machine.
    assert!(each.as_millis() < 500, "{each:?} a game");
}

const TWO_TRACKS: &[u8] = b"FILE \"Game (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Game (Track 2).bin\" BINARY\n  TRACK 02 AUDIO\n";

#[test]
fn a_launch_is_only_stopped_by_what_keeps_the_game_from_starting() {
    let card = card();
    let root = card.path();
    let cue = put(root, "Games/PS1/Game.cue", TWO_TRACKS);
    put(root, "Games/PS1/Game (Track 1).bin", b"data");
    // The music is missing: the report says so, the game still starts.
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx).len(), 1);
    assert_eq!(launch_blockers(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    // The data is missing: it cannot start.
    fs::remove_file(root.join("Games/PS1/Game (Track 1).bin")).unwrap();
    assert_eq!(
        launch_blockers(root, &cue, Platform::Ps1, Core::Pcsx),
        vec![Blocker::CueFile {
            cue: "Game.cue".into(),
            file: "Game (Track 1).bin".into(),
            track: Some(1),
            folder: "Games/PS1/".into(),
        }]
    );
    // The cores fall back to the image of the sheet's own name.
    put(root, "Games/PS1/Game.bin", b"data");
    assert_eq!(launch_blockers(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    let bare = put(root, "Games/PS1/Bare.cue", b"REM no file line\n");
    assert_eq!(launch_blockers(root, &bare, Platform::Ps1, Core::Pcsx).len(), 1);
    put(root, "Games/PS1/Bare.img", b"data");
    assert_eq!(launch_blockers(root, &bare, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn a_launch_asks_only_for_the_first_disc_of_a_playlist() {
    let card = card();
    let root = card.path();
    let m3u = put(
        root,
        "Games/PS1/Saga.m3u",
        b"Saga (Disc 1).cue\nSaga (Disc 2).chd\nSaga (Disc 3).cue\n",
    );
    put(root, "Games/PS1/Saga (Disc 1).cue", b"FILE \"Saga (Disc 1).bin\" BINARY\n");
    put(root, "Games/PS1/Saga (Disc 1).bin", b"data");
    put(root, "Games/PS1/Saga (Disc 3).cue", b"FILE \"gone.bin\" BINARY\n");
    assert_eq!(check_game(root, &m3u, Platform::Ps1, Core::Pcsx).len(), 2);
    assert_eq!(launch_blockers(root, &m3u, Platform::Ps1, Core::Pcsx), vec![]);
    fs::remove_file(root.join("Games/PS1/Saga (Disc 1).bin")).unwrap();
    assert_eq!(
        launch_blockers(root, &m3u, Platform::Ps1, Core::Pcsx),
        vec![Blocker::CueFile {
            cue: "Saga (Disc 1).cue".into(),
            file: "Saga (Disc 1).bin".into(),
            track: None,
            folder: "Games/PS1/".into(),
        }]
    );
    fs::remove_file(root.join("Games/PS1/Saga (Disc 1).cue")).unwrap();
    assert_eq!(
        launch_blockers(root, &m3u, Platform::Ps1, Core::Pcsx),
        vec![Blocker::M3uDisc {
            m3u: "Saga.m3u".into(),
            disc: "Saga (Disc 1).cue".into(),
            folder: "Games/PS1/".into(),
        }]
    );
}

#[test]
fn a_sheet_with_lone_carriage_returns_reads_line_by_line() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/a.bin", b"data");
    put(root, "Games/PS1/b.bin", b"audio");
    let cue = put(
        root,
        "Games/PS1/Mac.cue",
        b"FILE \"a.bin\" BINARY\r  TRACK 01 MODE2/2352\rFILE \"b.bin\" BINARY\r  TRACK 02 AUDIO\r",
    );
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    let m3u = put(root, "Games/PS1/Mac.m3u", b"Mac.cue\rMac.cue\r");
    assert_eq!(check_game(root, &m3u, Platform::Ps1, Core::Pcsx), vec![]);
}

#[test]
fn a_hostile_sheet_costs_nothing_and_blames_nothing_it_cannot_name() {
    let card = card();
    let root = card.path();
    // A name no card can hold, 200 KB of it, with spaces.
    let mut sheet = b"FILE \"".to_vec();
    sheet.extend(b"a ".repeat(100_000));
    sheet.extend(b".bin\" BINARY\n  TRACK 01 MODE2/2352\n");
    let cue = put(root, "Games/PS1/Huge.cue", &sheet);
    let began = std::time::Instant::now();
    assert_eq!(check_game(root, &cue, Platform::Ps1, Core::Pcsx), vec![]);
    let mut list = b"a ".repeat(100_000);
    list.extend(b".chd\n");
    let m3u = put(root, "Games/PS1/Huge.m3u", &list);
    assert_eq!(check_game(root, &m3u, Platform::Ps1, Core::Pcsx), vec![]);
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
    // The same broken disc listed again and again is one broken disc.
    put(root, "Games/PS1/Disc.cue", b"FILE \"gone.bin\" BINARY\n");
    let again = put(root, "Games/PS1/Again.m3u", b"Disc.cue\nDisc.cue\ndisc.CUE\n");
    assert_eq!(check_game(root, &again, Platform::Ps1, Core::Pcsx).len(), 1);
}

fn dreamcast_card() -> tempfile::TempDir {
    let card = card();
    put(card.path(), "BIOS/dc/boot.bin", b"bios");
    card
}

const GDI: &[u8] = b"3\r\n1 0 4 2352 track01.bin 0\r\n2 756 0 2352 \"track 02.raw\" 0\r\n3 45000 4 2352 'track03.bin' 0\r\n";

#[test]
fn a_gdi_is_asked_for_every_track_before_the_game_starts() {
    let card = dreamcast_card();
    let root = card.path();
    let game = put(root, "Games/DC/Game/Game.gdi", GDI);
    put(root, "Games/DC/Game/track01.bin", b"data");
    put(root, "Games/DC/Game/track03.bin", b"data");
    let missing = vec![Blocker::CueFile {
        cue: "Game.gdi".into(),
        file: "track 02.raw".into(),
        track: Some(2),
        folder: "Games/DC/Game/".into(),
    }];
    assert_eq!(check_game(root, &game, Platform::Dc, Core::Nodosumi), missing);
    assert_eq!(launch_blockers(root, &game, Platform::Dc, Core::Nodosumi), missing);
    let list = put(root, "Games/DC/List.m3u", b"Game/Game.gdi\n");
    assert_eq!(launch_blockers(root, &list, Platform::Dc, Core::Nodosumi), missing);
    put(root, "Games/DC/Game/track 02.raw", b"audio");
    assert_eq!(launch_blockers(root, &game, Platform::Dc, Core::Nodosumi), vec![]);
}

#[test]
fn a_dreamcast_image_that_is_cut_short_does_not_reach_the_core() {
    let card = dreamcast_card();
    let root = card.path();
    let mut whole = vec![0u8; 64];
    whole.extend(0x8000_0006u32.to_le_bytes());
    whole.extend(32u32.to_le_bytes());
    let game = put(root, "Games/DC/Whole.cdi", &whole);
    assert_eq!(launch_blockers(root, &game, Platform::Dc, Core::Nodosumi), vec![]);
    for (name, bytes) in [
        ("Cut.cdi", &whole[..60]),
        ("Empty.gdi", b"".as_slice()),
        ("Short.gdi", b"3\n1 0 4 2352 track01.bin 0\n"),
        ("Words.gdi", b"three\n"),
    ] {
        let game = put(root, &format!("Games/DC/{name}"), bytes);
        assert_eq!(
            launch_blockers(root, &game, Platform::Dc, Core::Nodosumi),
            vec![Blocker::Unreadable { file: name.into(), folder: "Games/DC/".into() }],
            "{name}"
        );
    }
}

#[test]
fn a_dreamcast_cue_is_not_saved_by_an_image_of_its_name() {
    let card = dreamcast_card();
    let root = card.path();
    let text = b"FILE \"one.bin\" BINARY\n  TRACK 01 MODE1/2352\n";
    put(root, "Games/DC/Game.bin", b"data");
    let game = put(root, "Games/DC/Game.cue", text);
    assert_eq!(launch_blockers(root, &game, Platform::Dc, Core::Nodosumi).len(), 1);
    // Nor by its file beside it when the sheet says another folder.
    put(root, "Games/DC/one.bin", b"data");
    let away = put(root, "Games/DC/Away.cue", b"FILE \"rip/one.bin\" BINARY\n  TRACK 01 MODE1/2352\n");
    assert_eq!(launch_blockers(root, &away, Platform::Dc, Core::Nodosumi).len(), 1);
    assert_eq!(launch_blockers(root, &game, Platform::Dc, Core::Nodosumi), vec![]);
    // Its second disc is asked for before the start.
    let list = put(root, "Games/DC/List.m3u", b"Game.cue\nAway.cue\n");
    assert_eq!(launch_blockers(root, &list, Platform::Dc, Core::Nodosumi).len(), 1);
    put(root, "Games/PS1/Game.bin", b"data");
    let game = put(root, "Games/PS1/Game.cue", text);
    assert_eq!(launch_blockers(root, &game, Platform::Ps1, Core::Pcsx), vec![]);
}
