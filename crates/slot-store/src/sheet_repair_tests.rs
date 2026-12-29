use super::*;
use tempfile::TempDir;

/// "é" as an "e" and its mark, then in one character.
const APART: &str = "Poke\u{301}mon";
const JOINED: &str = "Pok\u{e9}mon";

fn card(files: &[(&str, &[u8])]) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Games/PS1")).unwrap();
    for (name, bytes) in files {
        std::fs::write(at(&d, name), bytes).unwrap();
    }
    d
}

fn at(d: &TempDir, name: &str) -> PathBuf {
    d.path().join("Games/PS1").join(name)
}

fn missing(sheet: &str, file: &str) -> Blocker {
    let (sheet, file, folder) = (sheet.to_string(), file.to_string(), "Games/PS1/".to_string());
    match sheet.ends_with(".m3u") {
        true => Blocker::M3uDisc { m3u: sheet, disc: file, folder },
        false => Blocker::CueFile { cue: sheet, file, track: Some(1), folder },
    }
}

fn keep(d: &TempDir) -> impl Fn(&Path) -> io::Result<()> {
    let to = d.path().join("kept");
    move |from| std::fs::copy(from, &to).map(|_| ())
}

fn cue(name: &str) -> Vec<u8> {
    format!("FILE \"{name}\" BINARY\r\n  TRACK 01 MODE2/2352\r\n").into_bytes()
}

/// A sheet that names the accent in two characters, the file having it in one.
fn mendable() -> (TempDir, SheetRepair) {
    let d = card(&[("Game.cue", &cue(&format!("{APART}.bin"))), (&format!("{JOINED}.bin"), b"data")]);
    let plan = plan_repair(d.path(), &missing("Game.cue", &format!("{APART}.bin"))).expect("no plan");
    (d, plan)
}

#[test]
fn only_the_name_changes_and_the_original_is_kept() {
    let (d, file) = (JOINED, format!("{JOINED}.bin"));
    // A byte order mark, a title in Latin-1, both kinds of line ends and no last one.
    let sheet = |name: &str| {
        let mut bytes = b"\xef\xbb\xbfFILE \"".to_vec();
        bytes.extend(name.as_bytes());
        bytes.extend(b".bin\"  BINARY \r\n\tTRACK 01 MODE2/2352\nREM Pok\xe9mon\r\rFILE \"There.bin\" BINARY");
        bytes
    };
    let card = card(&[("Game.cue", &sheet(APART)), (&file, b"data"), ("There.bin", b"more")]);
    let plan = plan_repair(card.path(), &missing("Game.cue", &format!("{APART}.bin"))).unwrap();
    assert_eq!(plan.lines, [LineRepair { number: 1, before: format!("{APART}.bin"), after: file.clone() }]);
    assert_eq!(std::fs::read(at(&card, "Game.cue")).unwrap(), sheet(APART), "the plan wrote");

    assert_eq!(repair(card.path(), &plan, keep(&card)), RepairEnd::Done);
    assert_eq!(std::fs::read(at(&card, "Game.cue")).unwrap(), sheet(d));
    assert_eq!(std::fs::read(card.path().join("kept")).unwrap(), sheet(APART));
    assert_eq!(std::fs::read(at(&card, &file)).unwrap(), b"data");
    assert_eq!(std::fs::read_dir(at(&card, "")).unwrap().count(), 3, "a file came or went");
    assert_eq!(plan_repair(card.path(), &missing("Game.cue", &format!("{APART}.bin"))), None);
}

#[test]
fn a_playlist_keeps_its_comments_and_labels() {
    let list = format!("#EXTM3U\r\n{APART} (Disc 1).chd|{APART}\r\n\r\n# {APART}\r\nOther.chd\r\n");
    let d = card(&[
        ("Game.m3u", list.as_bytes()),
        (&format!("{JOINED} (Disc 1).chd"), b"one"),
        ("Other.chd", b"two"),
    ]);
    let plan = plan_repair(d.path(), &missing("Game.m3u", &format!("{APART} (Disc 1).chd"))).unwrap();
    assert_eq!(plan.lines.iter().map(|l| l.number).collect::<Vec<_>>(), [2]);
    assert_eq!(repair(d.path(), &plan, keep(&d)), RepairEnd::Done);
    let want = list.replacen(APART, JOINED, 1);
    assert_eq!(std::fs::read(at(&d, "Game.m3u")).unwrap(), want.as_bytes());
}

#[test]
fn other_capitals_are_mended() {
    let d = card(&[("Game.cue", &cue("GAME.BIN")), ("Game.bin", b"data")]);
    if at(&d, "GAME.BIN").exists() {
        return eprintln!("skipped: this folder takes both spellings for the same file");
    }
    let plan = plan_repair(d.path(), &missing("Game.cue", "GAME.BIN")).unwrap();
    assert_eq!(repair(d.path(), &plan, keep(&d)), RepairEnd::Done);
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), cue("Game.bin"));
}

#[test]
fn only_capitals_and_the_way_accents_are_written_make_the_same_name() {
    for (a, b) in [("GAME (Track 1).BIN", "Game (track 1).bin"), (APART, JOINED), ("POKE\u{301}MON", JOINED)] {
        assert_eq!(key(a), key(b));
    }
    for other in ["Pokemon", "Pok\u{e8}mon", "Pok\u{e9}mon ", "Pok\u{e9}-mon"] {
        assert_ne!(key(JOINED), key(other), "{other:?}");
    }
}

#[test]
fn any_doubt_leaves_the_sheet_alone() {
    // An accent in two marks can be written three ways: the sheet's, and two on the card.
    let [first, second, third] = ["\u{1ed9}.bin", "o\u{323}\u{302}.bin", "\u{1ecd}\u{302}.bin"];
    let none = |files: &[(&str, &[u8])], file: &str| {
        let d = card(files);
        assert_eq!(plan_repair(d.path(), &missing("Game.cue", file)), None, "{file:?}");
    };
    none(&[("Game.cue", &cue(first)), (second, b"a"), (third, b"b")], first);
    none(&[("Game.cue", &cue("Gone.bin")), ("Gone (1).bin", b"a")], "Gone.bin");
    // Out of the game's folder, or in another.
    let joined = format!("{JOINED}.bin");
    for way in ["../", "sub/", "/", "C:\\rip\\", "..\\PS1\\"] {
        let written = format!("{way}{APART}.bin");
        none(&[("Game.cue", &cue(&written)), (&joined, b"a")], &format!("{APART}.bin"));
    }
    // The file is named by another line already.
    let both = [cue(&format!("{APART}.bin")), cue(&joined)].concat();
    none(&[("Game.cue", &both), (&joined, b"a")], &format!("{APART}.bin"));
    // Both ways in one name, then the other way round: no words tell them apart.
    let mixed = ["\u{e9}e\u{301}.bin", "e\u{301}\u{e9}.bin"];
    none(&[("Game.cue", &cue(mixed[0])), (mixed[1], b"a")], mixed[0]);
    // Of what is mended, nothing is what the row is about.
    none(&[("Game.cue", &cue(&format!("{APART}.bin"))), (&joined, b"a")], "Else.bin");
}

/// The list is in the console's folder, and another of the same name beside the disc.
#[test]
fn a_list_of_the_same_name_deeper_is_not_taken_for_it() {
    let file = format!("{APART}.chd");
    let d = card(&[("Game.m3u", format!("sub/{file}\n").as_bytes())]);
    std::fs::create_dir(at(&d, "sub")).unwrap();
    std::fs::write(at(&d, "sub/Game.m3u"), format!("{file}\n")).unwrap();
    std::fs::write(at(&d, &format!("sub/{JOINED}.chd")), b"data").unwrap();
    let blocker = Blocker::M3uDisc { m3u: "Game.m3u".into(), disc: file, folder: "Games/PS1/sub/".into() };
    assert_eq!(plan_repair(d.path(), &blocker), None);
}

#[test]
fn a_sheet_that_does_not_read_has_no_plan() {
    let file = format!("{APART}.bin");
    let d = card(&[(&format!("{JOINED}.bin"), b"data")]);
    assert_eq!(plan_repair(d.path(), &missing("Game.cue", &file)), None, "no sheet");
    std::fs::create_dir(at(&d, "Game.cue")).unwrap();
    assert_eq!(plan_repair(d.path(), &missing("Game.cue", &file)), None, "a folder");
    std::fs::remove_dir(at(&d, "Game.cue")).unwrap();
    let mut long = cue(&file);
    long.resize(MAX_SHEET_BYTES as usize + 1, b'\n');
    std::fs::write(at(&d, "Game.cue"), long).unwrap();
    assert_eq!(plan_repair(d.path(), &missing("Game.cue", &file)), None, "too long");
    assert_eq!(plan_repair(d.path(), &Blocker::Unreadable { file, folder: "Games/PS1/".into() }), None);
}

#[test]
fn a_sheet_changed_since_the_preview_is_not_written() {
    let (d, plan) = mendable();
    let other = [cue(&format!("{APART}.bin")), b"REM mine\n".to_vec()].concat();
    std::fs::write(at(&d, "Game.cue"), &other).unwrap();
    let end = repair(d.path(), &plan, |_| panic!("copied for nothing"));
    assert_eq!(end, RepairEnd::Changed);
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), other);

    // While it was being copied.
    let (d, plan) = mendable();
    let sheet = at(&d, "Game.cue");
    let end = repair(d.path(), &plan, |_| std::fs::write(&sheet, &other));
    assert_eq!(end, RepairEnd::Changed);
    assert_eq!(std::fs::read(&sheet).unwrap(), other);

    // While the new one was being written.
    let (d, plan) = mendable();
    let sheet = at(&d, "Game.cue");
    let end = repair_by(d.path(), &plan, keep(&d), |path, bytes, still| {
        atomic_write_if(path, bytes, || {
            std::fs::write(&sheet, &other)?;
            still()
        })
    });
    assert_eq!(end, RepairEnd::Changed);
    assert_eq!(std::fs::read(&sheet).unwrap(), other);
    assert_eq!(std::fs::read_dir(at(&d, "")).unwrap().count(), 2, "a file is left beside it");

    // The file it was to name is gone.
    let (d, plan) = mendable();
    std::fs::remove_file(at(&d, &format!("{JOINED}.bin"))).unwrap();
    assert_eq!(repair(d.path(), &plan, keep(&d)), RepairEnd::Changed);
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), plan.original);
}

#[test]
fn a_full_card_keeps_the_sheet_as_it_was() {
    let full = || io::Error::from(ErrorKind::StorageFull);
    let (d, plan) = mendable();
    assert_eq!(repair(d.path(), &plan, |_| Err(full())), RepairEnd::NoCopy);
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), plan.original);
    // Room for the copy, none for the new sheet.
    let end = repair_by(d.path(), &plan, keep(&d), |_, _, _| Err(full()));
    assert_eq!(end, RepairEnd::NotWritten);
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), plan.original);
    assert_eq!(std::fs::read(d.path().join("kept")).unwrap(), plan.original);
}

#[test]
fn power_lost_between_the_copy_and_the_write_leaves_a_sheet_to_mend_again() {
    let (d, plan) = mendable();
    let cut = std::panic::catch_unwind(|| {
        repair_by(d.path(), &plan, keep(&d), |path, bytes, _| {
            // Half of the new sheet is in the file beside it.
            std::fs::write(path.with_file_name(".Game.cue.1.0.tmp"), &bytes[..5])?;
            panic!("the power is cut")
        })
    });
    assert!(cut.is_err());
    assert_eq!(std::fs::read(at(&d, "Game.cue")).unwrap(), plan.original);
    assert_eq!(std::fs::read(d.path().join("kept")).unwrap(), plan.original);
    let again = plan_repair(d.path(), &missing("Game.cue", &format!("{APART}.bin"))).unwrap();
    assert_eq!(again, plan);
    assert_eq!(repair(d.path(), &again, keep(&d)), RepairEnd::Done);
}

#[test]
fn a_line_says_what_differs() {
    let line = |before: &str, after: &str| LineRepair {
        number: 1,
        before: before.into(),
        after: after.into(),
    };
    let accents = line(APART, JOINED);
    assert_eq!((accents.accents(), accents.letters()), (Some([false, true]), vec![]));
    let capitals = line("game.BIN", "Game.bin");
    let letters = vec![['g', 'G'], ['B', 'b'], ['I', 'i'], ['N', 'n']];
    assert_eq!((capitals.accents(), capitals.letters()), (None, letters));
}
