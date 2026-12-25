//! What a card cannot be made to do in a folder: fail to answer, lose a file while it is read,
//! or hold fifty thousand games.

use super::*;

use std::io::{Read, Seek};

const SHEET: &[u8] = b"FILE \"Solo.bin\" BINARY\nFILE \"Solo 2.bin\" BINARY\n";
const SMALL: Limits = Limits {
    entries: 5,
    problems: 3,
    names: 2,
    all_names: 3,
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Stat,
    List,
    Open,
    Read,
    /// Reading anywhere but at the beginning.
    Middle,
    Real,
}

/// A file that opens and does not read, but for its beginning when the system remembers it.
struct Dying {
    file: File,
    beginning: bool,
}

impl Read for Dying {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.beginning && self.file.stream_position()? == 0 {
            return self.file.read(into);
        }
        Err(io::Error::from_raw_os_error(5))
    }
}

impl Seek for Dying {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

type Answer = Result<CardReport, End>;

/// Checks a card where the questions `error` speaks for get that error.
fn ask(
    root: &Path,
    limits: &Limits,
    stop: &AtomicBool,
    error: &dyn Fn(Ask, &Path) -> Option<ErrorKind>,
) -> Answer {
    // No kind stands for the card's own failure: Other is made into it.
    let fails = |ask, path: &Path| match error(ask, path) {
        Some(ErrorKind::Other) => Err(io::Error::from_raw_os_error(5)),
        Some(kind) => Err(kind.into()),
        None => Ok(()),
    };
    let stat = |path: &Path| fails(Ask::Stat, path).and_then(|()| std::fs::metadata(path));
    let list = |path: &Path| fails(Ask::List, path).and_then(|()| std::fs::read_dir(path));
    let real = |path: &Path| fails(Ask::Real, path).and_then(|()| path.canonicalize());
    let open = |path: &Path| -> io::Result<Box<dyn Source>> {
        fails(Ask::Open, path)?;
        let file = File::open(path)?;
        let beginning = error(Ask::Read, path).is_none();
        if beginning && error(Ask::Middle, path).is_none() {
            return Ok(Box::new(file));
        }
        Ok(Box::new(Dying { file, beginning }))
    };
    let reads = Reads {
        stat: &stat,
        list: &list,
        open: &open,
        real: &real,
    };
    match check_with(
        &reads,
        limits,
        root,
        &Visibility::default(),
        stop,
        &mut |_, _| {},
    )? {
        CardCheck::Done(report) => Ok(report),
        other => panic!("{other:?}"),
    }
}

fn broken(root: &Path, error: &dyn Fn(Ask, &Path) -> bool) -> Answer {
    ask(root, &LIMITS, &AtomicBool::new(false), &|ask, path| {
        error(ask, path).then_some(ErrorKind::Other)
    })
}

fn limited(root: &Path) -> CardReport {
    ask(root, &SMALL, &AtomicBool::new(false), &|_, _| None).unwrap()
}

fn is_unreadable(answer: Answer) -> bool {
    matches!(answer, Err(End::Unreadable))
}

fn card(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let card = tempfile::tempdir().unwrap();
    std::fs::create_dir(card.path().join("Games")).unwrap();
    for (file, bytes) in files {
        let path = card.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    card
}

fn romset() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for file in ["201-p1.p1", "201-c1.c1"] {
        zip.start_file(file, zip::write::SimpleFileOptions::default())
            .unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn chd() -> Vec<u8> {
    let mut chd = b"MComprHD\0\0\0\x7c\0\0\0\x05".to_vec();
    chd.resize(124, 0);
    chd
}

/// "Unreadable games/ps1/solo.cue x1", with "starts" when the games do.
fn told(answer: Answer) -> Vec<String> {
    let line = |p: &Problem| {
        let starts = if p.starts { " starts" } else { "" };
        format!("{:?} {} x{}{starts}", p.fault, key_of(&p.blocker), p.count)
    };
    let mut told: Vec<String> = answer.unwrap().problems.iter().map(line).collect();
    told.sort();
    told
}

#[test]
fn a_card_that_does_not_answer_is_never_a_missing_file() {
    let card = card(&[
        ("Games/PS1/Solo.cue", SHEET),
        ("Games/PS1/Saga.m3u", b"Solo.cue\nDisc 2.chd\n"),
        ("Games/NEOGEO/mslug.neo", b"neo"),
        ("Games/NES/Zelda.fds", b"disk"),
        ("BIOS/fbneo/readme.txt", b""),
    ]);
    let root = card.path();
    assert_eq!(broken(root, &|_, _| false).unwrap().problems.len(), 5);
    // The folders, the games, and every place where a file is looked for.
    for name in [
        "Games",
        "PS1",
        "NEOGEO",
        "Saga.m3u",
        "mslug.neo",
        "Solo.cue",
        "Solo.bin",
        "Solo 2.bin",
        "Solo.img",
        "Disc 2.chd",
        "BIOS/neogeo.zip",
        "aes.zip",
        "disksys.rom",
    ] {
        let fails = |ask, path: &Path| matches!(ask, Ask::Stat | Ask::List) && path.ends_with(name);
        assert!(is_unreadable(broken(root, &fails)), "{name}");
    }
    for name in ["PS1", "Solo.cue"] {
        let fails = |ask, path: &Path| ask == Ask::Real && path.ends_with(name);
        assert!(is_unreadable(broken(root, &fails)), "{name}");
    }
}

/// Every kind of file a check reads, damaged alone, then on a card that reads nothing.
#[test]
fn a_damaged_file_is_told_and_a_dead_card_blames_no_game() {
    let (set, disc) = (romset(), chd());
    let kinds: [(&str, &[u8]); 7] = [
        ("Games/NEOGEO/kof98.zip", &set),
        ("Games/PS1/A.cue", b"FILE \"A.bin\" BINARY\n"),
        ("Games/PS1/B.chd", &disc),
        ("Games/PS1/C.m3u", b"D.chd\n"),
        ("Games/PORTS/E.port", b"blobbyvolley2\n"),
        ("Games/PS1/D.chd", &disc),
        ("Games/PS1/A.bin", b"data"),
    ];
    let mut files = kinds.to_vec();
    files.push(("Games/GBA/Good.gba", b"rom"));
    let whole = card(&files);
    for (file, _) in &kinds[..6] {
        for how in [Ask::Open, Ask::Read] {
            let one = |ask, path: &Path| ask == how && path.ends_with(file);
            let line = format!("Unreadable {} x1", file.to_lowercase());
            let said = told(broken(whole.path(), &one));
            assert!(said.contains(&line), "{how:?} {file}: {said:?}");
            let unreadable = said
                .iter()
                .filter(|line| line.starts_with("Unreadable"))
                .count();
            assert_eq!(unreadable, 1, "{how:?} {file}: {said:?}");
            assert!(
                is_unreadable(broken(whole.path(), &|ask, _| ask == how)),
                "{how:?}"
            );
        }
    }
}

/// With one game of each kind on the card, nothing else can tell: no game is blamed.
#[test]
fn a_damaged_file_with_nothing_beside_it_blames_no_game() {
    let set = romset();
    for (file, bytes) in [
        ("Games/NEOGEO/a.zip", &set[..]),
        ("Games/PS1/a.cue", SHEET),
        ("Games/PS1/a.m3u", b"b.cue"),
    ] {
        // An empty game reads without the card, and an .m3u may be remembered: neither tells.
        let card = card(&[
            (file, bytes),
            ("Games/GBA/empty.gba", b""),
            ("Games/PS1/z.m3u", b"y.cue"),
        ]);
        let one = |ask, path: &Path| ask == Ask::Read && path.ends_with(file);
        assert!(is_unreadable(broken(card.path(), &one)), "{file}");
    }
}

#[test]
fn a_few_damaged_files_side_by_side_are_not_a_dead_card() {
    let bytes = SHEET;
    let card = card(&[
        ("Games/PS1/1.cue", bytes),
        ("Games/PS1/2.cue", bytes),
        ("Games/PS1/3.cue", bytes),
        ("Games/PS1/4.cue", bytes),
        ("Games/PS1/5.cue", bytes),
        ("Games/PS1/Solo.bin", b"data"),
        ("Games/PS1/Solo 2.bin", b"data"),
    ]);
    let damaged = |up_to: &'static str| {
        move |ask, path: &Path| {
            ask == Ask::Read
                && path.extension().is_some_and(|e| e == "cue")
                && path.file_stem().unwrap() <= std::ffi::OsStr::new(up_to)
        }
    };
    let lines = ["1", "2", "3"].map(|n| format!("Unreadable games/ps1/{n}.cue x1"));
    assert_eq!(told(broken(card.path(), &damaged("3"))), lines);
    // The first and the three games that could have spoken for the card.
    assert!(is_unreadable(broken(card.path(), &damaged("4"))));
}

/// What the system remembers of a card is no proof that it still reads: not the files read
/// before, not the beginning of the others.
#[test]
fn a_card_that_dies_half_way_blames_no_game() {
    let card = card(&[
        ("Games/PS1/1.cue", SHEET),
        ("Games/PS1/2.cue", SHEET),
        ("Games/PS1/3.cue", SHEET),
        ("Games/PS1/Solo.bin", b"data"),
        ("Games/PS1/Solo 2.bin", b"data"),
        ("Games/SNES/Last.sfc", b"rom"),
    ]);
    let dies = |ask, path: &Path| match ask {
        Ask::Read => path.ends_with("3.cue"),
        Ask::Middle => path.ends_with("Last.sfc"),
        _ => false,
    };
    assert!(is_unreadable(broken(card.path(), &dies)));
    // The game itself, asked for again before it is blamed.
    let asked = Cell::new(0);
    let dies = |ask, path: &Path| {
        ask == Ask::Stat && path.ends_with("a.cue") && asked.replace(asked.get() + 1) == 1
    };
    let alone = self::card(&[("Games/PS1/a.cue", SHEET)]);
    assert!(is_unreadable(broken(alone.path(), &dies)));
}

/// A playlist that did not read hid no disc: that is told, even if it reads the next time.
#[test]
fn a_playlist_that_fails_once_is_told() {
    let card = card(&[
        ("Games/PS1/A.m3u", b"1.chd\n"),
        ("Games/PS1/1.chd", &chd()),
        ("Games/GBA/Good.gba", b"rom"),
    ]);
    let asked = Cell::new(0);
    let once = |ask, path: &Path| {
        ask == Ask::Open && path.ends_with("A.m3u") && asked.replace(asked.get() + 1) == 0
    };
    assert_eq!(
        told(broken(card.path(), &once)),
        ["Unreadable games/ps1/a.m3u x1"]
    );
    assert_eq!(asked.get(), 1, "a damaged file is asked for once");
}

/// Each failure can take seconds: a dead card is not asked about every file it holds.
#[test]
fn a_dead_card_is_soon_left() {
    let names: Vec<_> = (0..20)
        .flat_map(|n| [format!("Games/PS1/{n}.m3u"), format!("Games/PS1/{n}.cue")])
        .collect();
    let card = card(
        &names
            .iter()
            .map(|name| (name.as_str(), SHEET))
            .collect::<Vec<_>>(),
    );
    let opened = Cell::new(0);
    let dead = |ask, _: &Path| {
        opened.set(opened.get() + usize::from(ask == Ask::Open));
        ask == Ask::Open
    };
    assert!(is_unreadable(broken(card.path(), &dead)));
    assert_eq!(opened.get(), 1 + WITNESSES);
}

#[test]
fn a_card_gone_after_its_folder_was_seen_is_not_an_empty_one() {
    let card = card(&[("Games/GBA/A.gba", b"rom")]);
    let asked = Cell::new(0);
    let gone = |ask: Ask, _: &Path| {
        (ask == Ask::List && asked.replace(asked.get() + 1) >= 1).then_some(ErrorKind::NotFound)
    };
    let never = AtomicBool::new(false);
    assert!(is_unreadable(ask(card.path(), &LIMITS, &never, &gone)));
}

fn many(kind: &str, n: usize, bytes: &[u8]) -> tempfile::TempDir {
    let names: Vec<_> = (0..n)
        .map(|i| {
            format!(
                "Games/{}/{i}.{kind}",
                if kind == "gba" { "GBA" } else { "PS1" }
            )
        })
        .collect();
    card(
        &names
            .iter()
            .map(|name| (name.as_str(), bytes))
            .collect::<Vec<_>>(),
    )
}

#[test]
fn each_limit_holds_and_says_so() {
    let checked = |kind, n, bytes| {
        let report = limited(many(kind, n, bytes).path());
        let named: Vec<_> = report
            .problems
            .iter()
            .map(|p| (p.games.len(), p.count))
            .collect();
        (report.games, named, report.capped)
    };
    // Entries of a folder.
    assert_eq!(checked("gba", 5, b"rom"), (5, vec![], false));
    assert_eq!(checked("gba", 6, b"rom"), (5, vec![], true));
    // Problems.
    assert_eq!(checked("gba", 3, b""), (3, vec![(1, 1); 3], false));
    assert_eq!(checked("gba", 4, b""), (4, vec![(1, 1); 3], true));
    // The names one problem keeps: the count stays whole.
    let one = b"FILE \"gone.bin\" BINARY\n";
    assert_eq!(checked("cue", 2, one), (2, vec![(2, 2)], false));
    assert_eq!(checked("cue", 3, one), (3, vec![(2, 3)], true));
    // The names all of them keep, past the first of each.
    let three = b"FILE \"a.bin\" BINARY\nFILE \"b.bin\" BINARY\nFILE \"c.bin\" BINARY\n";
    assert_eq!(checked("cue", 2, three), (2, vec![(2, 2); 3], false));
    let wide = Limits { names: 5, ..SMALL };
    let report = ask(
        many("cue", 3, three).path(),
        &wide,
        &AtomicBool::new(false),
        &|_, _| None,
    )
    .unwrap();
    let kept: usize = report.problems.iter().map(|p| p.games.len()).sum();
    assert!(report.capped && kept == 6 && report.problems.iter().all(|p| p.count == 3));
    const { assert!(LIMITS.entries <= 50_000 && LIMITS.problems <= 10_000) };
    const { assert!(LIMITS.names <= 500 && LIMITS.all_names <= 20_000) };
}

#[test]
fn a_game_is_left_as_soon_as_the_check_is_stopped_or_the_card_fails() {
    let sheet: String = (0..99)
        .map(|n| format!("FILE \"{n}.bin\" BINARY\n"))
        .collect();
    let card = card(&[
        ("Games/PS1/A.cue", sheet.as_bytes()),
        ("Games/PS1/B.chd", b"x"),
    ]);
    let stop = AtomicBool::new(false);
    for dies in [false, true] {
        stop.store(false, Ordering::Relaxed);
        let after = Cell::new(0);
        let answer = ask(card.path(), &LIMITS, &stop, &|ask, path| {
            if after.get() > 0 {
                after.set(after.get() + 1);
            }
            if ask == Ask::Stat && path.ends_with("10.bin") {
                after.set(1);
                stop.store(!dies, Ordering::Relaxed);
                return dies.then_some(ErrorKind::Other);
            }
            None
        });
        assert_eq!(is_unreadable(answer), dies);
        assert_eq!(after.get(), 1, "nothing more is asked");
    }
}

/// Opening and following a link too: a playlist of slow discs does not hold the player.
#[test]
fn a_playlist_is_left_as_soon_as_the_check_is_stopped() {
    let card = card(&[
        ("Games/PS1/A.m3u", b"1.cue\n2.cue\n"),
        ("Games/PS1/1.cue", SHEET),
        ("Games/PS1/2.cue", SHEET),
    ]);
    for stop_at in [Ask::Stat, Ask::Real, Ask::Read] {
        let stop = AtomicBool::new(false);
        let answer = ask(card.path(), &LIMITS, &stop, &|ask, path| {
            assert!(
                ask == Ask::Middle || !stop.load(Ordering::Relaxed),
                "{ask:?} {path:?} after the stop"
            );
            if ask == stop_at && path.ends_with("1.cue") {
                stop.store(true, Ordering::Relaxed);
            }
            None
        });
        assert!(matches!(answer, Err(End::Stopped)));
    }
}

#[test]
fn no_file_is_asked_for_twice_for_one_game() {
    let card = card(&[
        ("Games/PS1/A.cue", SHEET),
        ("Games/PS1/Solo 2.bin", b"data"),
    ]);
    let asked = RefCell::new(Vec::new());
    broken(card.path(), &|ask, path| {
        if ask == Ask::Stat && !path.ends_with("A.cue") {
            asked.borrow_mut().push(path.to_path_buf());
        }
        false
    })
    .unwrap();
    let once: HashSet<_> = asked.borrow().iter().cloned().collect();
    assert_eq!(asked.borrow().len(), once.len(), "{:?}", asked.borrow());
}

/// What was seen for one game is not taken for granted for the next.
#[test]
fn each_game_asks_for_its_bios_afresh() {
    let card = card(&[("Games/NES/A.fds", b"disk"), ("Games/NES/B.fds", b"disk")]);
    let asked = Cell::new(0);
    let back = |ask, path: &Path| {
        if ask == Ask::Stat && path.ends_with("disksys.rom") {
            asked.set(asked.get() + 1);
        }
        false
    };
    broken(card.path(), &back).unwrap();
    assert_eq!(asked.get(), 2);
}

/// A game with nothing against it is read once.
#[test]
fn a_whole_game_is_read_once() {
    let card = card(&[
        ("Games/PS1/A.cue", SHEET),
        ("Games/PS1/Solo.bin", b"1"),
        ("Games/PS1/Solo 2.bin", b"2"),
    ]);
    let opened = Cell::new(0);
    broken(card.path(), &|ask, _| {
        opened.set(opened.get() + usize::from(ask == Ask::Open));
        false
    })
    .unwrap();
    assert_eq!(opened.get(), 1);
}
