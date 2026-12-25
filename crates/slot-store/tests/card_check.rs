use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use slot_store::{
    check_card, scan, Blocker, CardCheck, CardReport, Fault, Platform, Problem, Recent, Visibility,
};

fn card() -> tempfile::TempDir {
    let card = tempfile::tempdir().unwrap();
    fs::create_dir(card.path().join("Games")).unwrap();
    card
}

fn put(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    path
}

/// A Neo Geo romset, without the BIOS.
fn romset(root: &Path, name: &str) {
    let path = put(root, &format!("Games/NEOGEO/{name}.zip"), b"");
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for file in ["201-p1.p1", "201-c1.c1"] {
        zip.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"rom").unwrap();
    }
    zip.finish().unwrap();
}

fn check(root: &Path) -> CardCheck {
    check_card(root, &Visibility::default(), &AtomicBool::new(false), &mut |_, _| {})
}

fn report(root: &Path) -> CardReport {
    match check(root) {
        CardCheck::Done(report) => report,
        other => panic!("{other:?}"),
    }
}

/// "Missing Games/PS1/a.bin x2", with "starts" when the games do.
fn said(root: &Path) -> Vec<String> {
    report(root).problems.iter().map(say).collect()
}

fn say(p: &Problem) -> String {
    let place = match &p.blocker {
        Blocker::Bios { any_of, folder } => format!("{folder}{}", any_of.join("|")),
        Blocker::CueFile { file, folder, .. }
        | Blocker::PortFile { file, folder }
        | Blocker::Unreadable { file, folder }
        | Blocker::M3uDisc { disc: file, folder, .. } => format!("{folder}{file}"),
    };
    let starts = if p.starts { " starts" } else { "" };
    format!("{:?} {place} x{}{starts}", p.fault, p.games.len())
}

fn sheet(files: &[&str]) -> Vec<u8> {
    let track = |(n, file): (usize, &&str)| format!("FILE \"{file}\" BINARY\n  TRACK {:02} AUDIO\n", n + 1);
    files.iter().enumerate().map(track).collect::<String>().into_bytes()
}

#[test]
fn a_whole_card_has_nothing_against_it() {
    let card = card();
    let root = card.path();
    assert_eq!(report(root), CardReport::default());
    put(root, "Games/GBA/Emerald.gba", b"rom");
    put(root, "Games/PS1/Solo.cue", &sheet(&["Solo.bin"]));
    put(root, "Games/PS1/Solo.bin", b"data");
    put(root, "Games/NEOGEO/mslug.neo", b"neo");
    put(root, "BIOS/aes.zip", b"bios");
    assert_eq!(report(root), CardReport { games: 3, ..CardReport::default() });
}

#[test]
fn one_missing_bios_is_one_line_whatever_the_games() {
    let card = card();
    let root = card.path();
    for n in 0..40 {
        put(root, &format!("Games/NEOGEO/game{n:02}.neo"), b"neo");
    }
    assert_eq!(said(root), ["Missing BIOS/neogeo.zip|aes.zip x40"]);
    let found = report(root);
    assert_eq!((found.games, found.problems[0].platform), (40, Platform::NeoGeo));
    assert_eq!(found.problems[0].games[39], "game39");
}

#[test]
fn the_two_neo_geo_cores_ask_for_one_file_in_the_place_both_read() {
    let card = card();
    let root = card.path();
    romset(root, "kof98");
    assert_eq!(said(root), ["Missing BIOS/fbneo/neogeo.zip x1"]);
    put(root, "Games/NEOGEO/mslug.neo", b"neo");
    put(root, "Games/NEOGEO/aaa.neo", b"neo");
    assert_eq!(said(root), ["Missing BIOS/neogeo.zip x3"]);
    // It does for both, as said.
    let bios = put(root, "BIOS/neogeo.zip", b"bios");
    assert_eq!(said(root), [""; 0]);
    // aes.zip is for one of the two only.
    fs::rename(bios, root.join("BIOS/aes.zip")).unwrap();
    assert_eq!(said(root), ["Missing BIOS/fbneo/neogeo.zip x1"]);
}

#[test]
fn a_disk_system_game_lacks_its_bios() {
    let card = card();
    let root = card.path();
    put(root, "Games/NES/Zelda.fds", b"disk");
    put(root, "Games/NES/Mario.nes", b"rom");
    assert_eq!(said(root), ["Missing BIOS/disksys.rom x1"]);
}

#[test]
fn a_renamed_cue_beside_its_image_plays_and_is_not_blamed() {
    let card = card();
    let root = card.path();
    let cue = put(root, "Games/PS1/New.cue", &sheet(&["Old.bin"]));
    put(root, "Games/PS1/New.bin", b"data");
    assert_eq!(said(root), [""; 0]);
    // Nor one that names no file at all, nor behind a playlist.
    fs::write(&cue, b"REM nothing\n").unwrap();
    assert_eq!(said(root), [""; 0]);
    fs::write(&cue, sheet(&["Old.bin"])).unwrap();
    put(root, "Games/PS1/Saga.m3u", b"New.cue\n");
    assert_eq!(said(root), [""; 0]);
    // The image only stands for the data: the music is still missing.
    fs::write(&cue, sheet(&["Old.bin", "Old (Track 2).bin"])).unwrap();
    assert_eq!(said(root), ["Missing Games/PS1/Old (Track 2).bin x1 starts"]);
    // Without the image, or with an empty one, the game does not start.
    fs::write(root.join("Games/PS1/New.bin"), b"").unwrap();
    assert_eq!(
        said(root),
        [
            "Missing Games/PS1/Old.bin x1",
            "Missing Games/PS1/Old (Track 2).bin x1 starts"
        ]
    );
}

#[test]
fn what_keeps_a_game_from_starting_is_told_from_what_it_can_start_without() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Saga.m3u", b"Saga (Disc 1).chd\nSaga (Disc 2).chd\n");
    let mut chd = b"MComprHD\0\0\0\x7c\0\0\0\x05".to_vec();
    chd.resize(124, 0);
    put(root, "Games/PS1/Saga (Disc 1).chd", &chd);
    assert_eq!(said(root), ["Missing Games/PS1/Saga (Disc 2).chd x1 starts"]);
    put(root, "Games/PS1/Saga (Disc 2).chd", b"not a chd");
    assert_eq!(said(root), ["Unreadable Games/PS1/Saga (Disc 2).chd x1 starts"]);
    fs::write(root.join("Games/PS1/Saga (Disc 2).chd"), &chd).unwrap();
    fs::remove_file(root.join("Games/PS1/Saga (Disc 1).chd")).unwrap();
    assert_eq!(said(root), ["Missing Games/PS1/Saga (Disc 1).chd x1"]);
}

#[test]
fn a_file_two_games_lack_is_one_line_and_the_worst_of_the_two() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/A.cue", &sheet(&["A.bin", "Shared.bin"]));
    put(root, "Games/PS1/A.bin", b"data");
    put(root, "Games/PS1/B.cue", &sheet(&["shared.BIN"]));
    assert_eq!(said(root), ["Missing Games/PS1/Shared.bin x2"]);
}

#[test]
fn an_empty_file_is_seen_on_every_console() {
    let card = card();
    let root = card.path();
    let mut want = Vec::new();
    for platform in Platform::ALL {
        for ext in platform.extensions() {
            // Each its own name: a .zip beside a game of the same name is not shown.
            let rel = format!("Games/{}/empty {ext}.{ext}", platform.dir_name());
            put(root, &rel, b"");
            want.push(format!("Empty {rel} x1"));
        }
    }
    want.sort();
    let mut got = said(root);
    got.sort();
    assert_eq!(got, want);
}

#[test]
fn an_empty_file_a_game_needs_is_seen_too() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/A.cue", &sheet(&["A1.bin", "A2.bin"]));
    let data = put(root, "Games/PS1/A1.bin", b"");
    put(root, "Games/PS1/A2.bin", b"");
    put(root, "Games/PS1/S.m3u", b"S1.cue\nS2.cue\n");
    put(root, "Games/PS1/S1.cue", &sheet(&["S1.bin"]));
    put(root, "Games/PS1/S1.bin", b"data");
    put(root, "Games/PS1/S2.cue", b"");
    put(root, "Games/NEOGEO/mslug.neo", b"neo");
    put(root, "BIOS/neogeo.zip", b"");
    assert_eq!(
        said(root),
        [
            "Empty BIOS/neogeo.zip x1",
            "Empty Games/PS1/A1.bin x1",
            "Empty Games/PS1/A2.bin x1 starts",
            "Empty Games/PS1/S2.cue x1 starts",
        ]
    );
    // An empty stray image takes nothing from a game whose own files are whole.
    fs::write(data, b"data").unwrap();
    put(root, "Games/PS1/A.bin", b"");
    assert!(!said(root).iter().any(|line| line.contains("A.bin") || line.contains("A1.bin")));
}

#[test]
fn a_folder_in_the_place_of_a_file_is_no_file() {
    let card = card();
    let root = card.path();
    fs::create_dir_all(root.join("Games/GBA/Folder.gba")).unwrap();
    fs::create_dir_all(root.join("Games/PS1/Solo.bin")).unwrap();
    put(root, "Games/PS1/Solo.cue", &sheet(&["Solo.bin"]));
    fs::create_dir_all(root.join("BIOS/neogeo.zip")).unwrap();
    put(root, "Games/NEOGEO/mslug.neo", b"neo");
    assert_eq!(
        said(root),
        ["Missing BIOS/neogeo.zip|aes.zip x1", "Missing Games/PS1/Solo.bin x1"]
    );
    assert_eq!(report(root).games, 2);
    // And a file in the place of a console's folder holds no game.
    put(root, "Games/SNES", b"not a folder");
    assert_eq!(report(root).games, 2);
}

#[test]
fn a_card_that_is_not_there_is_not_a_card_without_games() {
    let card = card();
    assert_eq!(report(card.path()).games, 0);
    fs::remove_dir(card.path().join("Games")).unwrap();
    assert_eq!(check(card.path()), CardCheck::Unreadable);
    assert_eq!(check(&card.path().join("gone")), CardCheck::Unreadable);
}

#[test]
fn a_card_taken_away_during_the_check_blames_no_game() {
    let card = card();
    let root = card.path();
    for n in 0..5 {
        put(root, &format!("Games/PS1/{n}.cue"), &sheet(&["gone.bin"]));
    }
    let got = check_card(root, &Visibility::default(), &AtomicBool::new(false), &mut |done, _| {
        if done == 2 {
            fs::rename(root.join("Games"), root.join("away")).unwrap();
        }
    });
    assert_eq!(got, CardCheck::Unreadable);
}

#[test]
fn a_game_deleted_during_the_check_is_not_counted() {
    let card = card();
    let root = card.path();
    for n in 0..5 {
        put(root, &format!("Games/PS1/{n}.cue"), &sheet(&["gone.bin"]));
    }
    let got = check_card(root, &Visibility::default(), &AtomicBool::new(false), &mut |done, _| {
        if done == 2 {
            fs::remove_file(root.join("Games/PS1/4.cue")).unwrap();
        }
    });
    let CardCheck::Done(report) = got else { panic!("{got:?}") };
    assert_eq!((report.games, report.problems[0].games.len()), (4, 4));
}

#[test]
fn it_stops_at_the_next_game_and_says_how_far_it_is() {
    let card = card();
    let root = card.path();
    for n in 0..5 {
        put(root, &format!("Games/GBA/{n}.gba"), b"rom");
    }
    let stop = AtomicBool::new(false);
    let mut heard = Vec::new();
    let mut hear = |done, of| heard.push((done, of));
    let got = check_card(root, &Visibility::default(), &stop, &mut hear);
    assert!(matches!(got, CardCheck::Done(_)));
    assert_eq!(heard, [(1, 5), (2, 5), (3, 5), (4, 5), (5, 5)]);
    let mut last = 0;
    let got = check_card(root, &Visibility::default(), &stop, &mut |done, _| {
        last = done;
        stop.store(done == 2, Ordering::Relaxed);
    });
    assert_eq!((got, last), (CardCheck::Stopped, 2));
    assert_eq!(check_card(root, &Visibility::default(), &stop, &mut |_, _| panic!()), CardCheck::Stopped);
}

#[test]
fn it_looks_at_the_games_the_shelf_shows_and_no_other() {
    let card = card();
    let root = card.path();
    put(root, "Games/PS1/Saga.m3u", b"Saga 1.cue\nSaga 2.cue\n");
    put(root, "Games/PS1/Saga 1.cue", &sheet(&["1.bin"]));
    put(root, "Games/PS1/Saga 2.cue", &sheet(&["2.bin"]));
    put(root, "Games/PS1/Lost.m3u", b"Lost 1.cue\nLost 2.cue\n");
    put(root, "Games/PS1/Lost 2.cue", &sheet(&["l2.bin"]));
    put(root, "Games/PS1/.hidden.cue", b"");
    put(root, "Games/PS1/notes.txt", b"");
    put(root, "Games/SNES/Zelda.sfc", b"rom");
    put(root, "Games/SNES/zelda.zip", b"zip");
    put(root, "Games/SNES/sub/Deep.sfc", b"");
    let shown = scan(root).unwrap();
    assert_eq!((report(root).games, shown.len()), (4, 4));
    // A game the player hid is neither checked nor counted.
    let mut hidden = Visibility::default();
    hidden.set_game(&Recent { platform: Platform::Ps1, stem: "Saga".into() }, true);
    let got = check_card(root, &hidden, &AtomicBool::new(false), &mut |_, _| {});
    let CardCheck::Done(got) = got else { panic!("{got:?}") };
    assert_eq!(got.games, 3);
    assert!(got.problems.iter().all(|p| !p.games.contains(&"Saga".to_string())));
}

#[test]
fn the_games_that_do_not_start_come_first_then_what_most_lack() {
    let card = card();
    let root = card.path();
    put(root, "Games/GBA/Empty.gba", b"");
    put(root, "Games/PS1/A.cue", &sheet(&["A.bin", "A2.bin"]));
    put(root, "Games/PS1/A.bin", b"data");
    put(root, "Games/NES/1.fds", b"disk");
    put(root, "Games/NES/2.fds", b"disk");
    assert_eq!(
        said(root),
        [
            "Missing BIOS/disksys.rom x2",
            "Empty Games/GBA/Empty.gba x1",
            "Missing Games/PS1/A2.bin x1 starts",
        ]
    );
    assert_eq!(report(root).problems[1].fault, Fault::Empty);
}

fn snapshot(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut all = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let meta = entry.metadata().unwrap();
            // Windows settles a folder's own time late: its names say enough.
            let time = match meta.is_dir() {
                true => std::time::UNIX_EPOCH,
                false => meta.modified().unwrap(),
            };
            if meta.is_dir() {
                dirs.push(entry.path());
            }
            all.push((entry.path(), meta.len(), time));
        }
    }
    all.sort();
    all
}

#[test]
fn it_writes_nothing_and_removes_nothing() {
    let card = card();
    let root = card.path();
    romset(root, "kof98");
    put(root, "Games/NEOGEO/mslug.neo", b"neo");
    put(root, "Games/PS1/Game.cue", &sheet(&["gone.bin"]));
    put(root, "Games/PS1/Saga.m3u", b"gone.chd\n");
    put(root, "Games/GBA/Empty.gba", b"");
    let before = snapshot(root);
    assert_eq!(report(root).problems.len(), 4);
    assert_eq!(snapshot(root), before);
}

/// Names the card or a sheet holds are compared, never followed out of the card nor acted on.
#[test]
fn hostile_names_and_sheets_are_only_names() {
    let card = card();
    let root = card.path();
    let long = "x".repeat(5_000);
    let lines = ["../../../etc/passwd", "/etc/passwd", "C:\\Windows\\win.ini", "..", &long, "$(reboot).bin", "a\0b.bin"];
    put(root, "Games/PS1/Evil.cue", &sheet(&lines));
    put(root, "Games/PS1/Evil.m3u", lines.join("\n").as_bytes());
    let mut huge = b"FILE \"huge.bin\" BINARY\n".to_vec();
    huge.resize(3 * 1024 * 1024, b' ');
    put(root, "Games/PS1/Huge.cue", &huge);
    let found = report(root);
    assert_eq!(found.games, 3);
    for problem in &found.problems {
        assert!(say(problem).contains(" Games/PS1/"), "{problem:?}");
    }
}

#[test]
fn a_folder_of_ten_thousand_games_is_soon_read() {
    let card = card();
    let root = card.path();
    let dir = root.join("Games/GBA");
    fs::create_dir_all(&dir).unwrap();
    for n in 0..10_000 {
        fs::write(dir.join(format!("{n}.gba")), b"r").unwrap();
    }
    let began = std::time::Instant::now();
    assert_eq!(report(root).games, 10_000);
    println!("10 000 games: {:?}", began.elapsed());
    // A wide margin: this guards against a cost by pairs, not against a busy machine.
    assert!(began.elapsed().as_secs() < 30);
    let began = std::time::Instant::now();
    let stop = AtomicBool::new(true);
    assert_eq!(check_card(root, &Visibility::default(), &stop, &mut |_, _| {}), CardCheck::Stopped);
    println!("stopped: {:?}", began.elapsed());
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn a_folder_that_does_not_answer_is_the_card_s_fault() {
        let card = card();
        let root = card.path();
        put(root, "Games/PS1/Solo.cue", &sheet(&["sub/Solo.bin"]));
        put(root, "Games/PS1/sub/Solo.bin", b"data");
        assert_eq!(said(root), [""; 0]);
        for shut in ["Games/PS1/sub", "Games/PS1", "Games"] {
            let shut = root.join(shut);
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
            let open_anyway = fs::read_dir(&shut).is_ok();
            let got = check(root);
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!open_anyway, "root reads everything: run this as a user");
            assert_eq!(got, CardCheck::Unreadable, "{shut:?}");
        }
    }

    #[test]
    fn a_link_out_of_the_card_is_not_followed() {
        let card = card();
        let root = card.path();
        let out = tempfile::tempdir().unwrap();
        put(out.path(), "Out.cue", &sheet(&["secret.bin"]));
        put(out.path(), "games/Far.cue", &sheet(&["secret.bin"]));
        fs::create_dir_all(root.join("Games/PS1")).unwrap();
        symlink(out.path().join("Out.cue"), root.join("Games/PS1/Out.cue")).unwrap();
        symlink(out.path().join("games"), root.join("Games/SNES")).unwrap();
        symlink(out.path(), root.join("Games/PS1/sub")).unwrap();
        put(root, "Games/PS1/In.m3u", b"sub/Out.cue\n");
        symlink("loop.cue", root.join("Games/PS1/loop.cue")).unwrap();
        assert_eq!(report(root), CardReport { games: 1, ..CardReport::default() });
        // One that stays on the card is a game like another.
        put(root, "Games/PS1/In.cue", &sheet(&["lost.bin"]));
        symlink("In.cue", root.join("Games/PS1/Same.cue")).unwrap();
        assert_eq!(said(root), ["Missing Games/PS1/lost.bin x2"]);
        // A sheet that names a link to itself lacks that file: the card is not at fault.
        put(root, "Games/PS1/In.cue", &sheet(&["loop.cue"]));
        assert_eq!(said(root), ["Missing Games/PS1/loop.cue x2"]);
    }

    #[test]
    fn a_pipe_does_not_hold_the_check() {
        let card = card();
        let root = card.path();
        put(root, "Games/PS1/A.cue", &sheet(&["pipe.bin"]));
        for name in ["pipe.bin", "B.cue", "C.m3u"] {
            let path = root.join("Games/PS1").join(name);
            let path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
            assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
        }
        assert_eq!(said(root), ["Missing Games/PS1/pipe.bin x1"]);
    }
}
