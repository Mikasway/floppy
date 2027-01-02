//! What a card cannot be made to do in a folder: fail to answer, lose a file while it is read,
//! or hold fifty thousand games.

use super::*;

use super::witness::WITNESSES;
use std::io::{Read, Seek};

const SHEET: &[u8] = b"FILE \"Solo.bin\" BINARY\nFILE \"Solo 2.bin\" BINARY\n";
const SMALL: Limits = Limits {
    entries: 5,
    problems: 3,
    names: 2,
    all_names: 3,
    files: 3,
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Stat,
    List,
    /// The first entry of a folder: NotFound for a folder that lists nothing.
    Entry,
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
    moved: bool,
}

impl Read for Dying {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.beginning && !self.moved {
            return self.file.read(into);
        }
        Err(io::Error::from_raw_os_error(5))
    }
}

impl Seek for Dying {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = self.file.seek(to)?;
        self.moved = at > 0;
        Ok(at)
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
    let list = |path: &Path| -> io::Result<Entries> {
        fails(Ask::List, path)?;
        let entries = std::fs::read_dir(path)?;
        Ok(match fails(Ask::Entry, path) {
            Ok(()) => Box::new(entries),
            Err(e) if e.kind() == ErrorKind::NotFound => Box::new(std::iter::empty()),
            Err(e) => Box::new(std::iter::once(Err(e))),
        })
    };
    let real = |path: &Path| fails(Ask::Real, path).and_then(|()| path.canonicalize());
    let open = |path: &Path| -> io::Result<Box<dyn Source>> {
        fails(Ask::Open, path)?;
        let file = File::open(path)?;
        let beginning = error(Ask::Read, path).is_none();
        if beginning && error(Ask::Middle, path).is_none() {
            return Ok(Box::new(file));
        }
        Ok(Box::new(Dying { file, beginning, moved: false }))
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
        Ask::Middle => true,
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

/// A playlist can name a disc sixty thousand letters long: its name is not kept for the next one.
#[test]
fn the_playlists_of_a_console_are_remembered_one_at_a_time() {
    let card = many("m3u", 5, b"gone.chd\n");
    let reads = Reads {
        stat: &|path| std::fs::metadata(path),
        list: &|path| Ok(Box::new(std::fs::read_dir(path)?)),
        open: &|path| Ok(Box::new(File::open(path)?)),
        real: &|path| path.canonicalize(),
    };
    let asked = Asked {
        reads: &reads,
        stop: &AtomicBool::new(false),
        root: card.path(),
        real: card.path().canonicalize().unwrap(),
        silent: Cell::default(),
        seen: RefCell::default(),
        served: Files::new(LIMITS.files),
        broken: Files::new(LIMITS.files),
        doubt: Cell::default(),
    };
    let mut games = Vec::new();
    let shown = Visibility::default();
    games_of(&asked, LIMITS.entries, card.path(), Platform::Ps1, &shown, &mut games).unwrap();
    assert_eq!(games.len(), 5);
    // The last playlist and the disc it names.
    assert_eq!(asked.seen.borrow().len(), 2);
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

/// Cards of whole games where one file is damaged, and that file.
fn cards_with_one_damaged_file() -> Vec<(tempfile::TempDir, String)> {
    let disc = chd();
    let set = romset();
    let mut cards = Vec::new();
    // The first, the last, and one between: what was read before must not matter.
    for damaged in [0, 14, 29] {
        let names: Vec<_> = (0..30).map(|n| format!("Games/PS1/{n:02}")).collect();
        let discs: Vec<_> = names.iter().map(|name| format!("{name}.chd")).collect();
        let files: Vec<_> = discs.iter().map(|name| (name.as_str(), &disc[..])).collect();
        cards.push((card(&files), discs[damaged].clone()));

        let sheets: Vec<_> = names
            .iter()
            .enumerate()
            .flat_map(|(n, name)| {
                let sheet = format!("FILE \"{n:02} (Track 1).bin\" BINARY\n").into_bytes();
                [
                    (format!("{name}.cue"), sheet),
                    (format!("{name} (Track 1).bin"), b"data".to_vec()),
                ]
            })
            .collect();
        let files: Vec<_> = sheets.iter().map(|(name, bytes)| (name.as_str(), &bytes[..])).collect();
        cards.push((card(&files), sheets[2 * damaged].0.clone()));
    }
    // Nothing but playlists on the shelf.
    for damaged in ["A1.chd", "A2.chd", "B1.chd", "B2.chd"] {
        let files: [(&str, &[u8]); 6] = [
            ("Games/PS1/A.m3u", b"A1.chd\nA2.chd\n"),
            ("Games/PS1/B.m3u", b"B1.chd\nB2.chd\n"),
            ("Games/PS1/A1.chd", &disc),
            ("Games/PS1/A2.chd", &disc),
            ("Games/PS1/B1.chd", &disc),
            ("Games/PS1/B2.chd", &disc),
        ];
        cards.push((card(&files), format!("Games/PS1/{damaged}")));
    }
    for damaged in ["1.cue", "2.cue"] {
        let files: [(&str, &[u8]); 5] = [
            ("Games/PS1/A.m3u", b"1.cue\n2.cue\n"),
            ("Games/PS1/1.cue", b"FILE \"1.bin\" BINARY\n"),
            ("Games/PS1/2.cue", b"FILE \"2.bin\" BINARY\n"),
            ("Games/PS1/1.bin", b"data"),
            ("Games/PS1/2.bin", b"data"),
        ];
        cards.push((card(&files), format!("Games/PS1/{damaged}")));
    }
    for damaged in ["A", "B"] {
        let files = [("Games/NEOGEO/A.zip", &set[..]), ("Games/NEOGEO/B.zip", &set[..])];
        cards.push((card(&files), format!("Games/NEOGEO/{damaged}.zip")));
    }
    // The image of a damaged sheet, and the files of a PC game.
    cards.push((
        card(&[("Games/PS1/A.cue", SHEET), ("Games/PS1/A.bin", b"data")]),
        "Games/PS1/A.cue".into(),
    ));
    cards.push((
        card(&[
            ("Games/PS1/A.chd", &disc),
            ("Games/PORTS/B.port", b"blobbyvolley2\n"),
            ("System/external/port.sh", b"#!/bin/sh"),
        ]),
        "Games/PS1/A.chd".into(),
    ));
    cards
}

/// Whatever was read before it, and wherever it comes in the list.
#[test]
fn one_damaged_file_never_condemns_the_card() {
    for (card, file) in cards_with_one_damaged_file() {
        let line = format!("Unreadable {} ", file.to_lowercase());
        for how in [Ask::Open, Ask::Read] {
            let one = |ask, path: &Path| ask == how && path.ends_with(&file);
            let answer = broken(card.path(), &one);
            assert!(answer.is_ok(), "{how:?} {file}: the card reads");
            let said = told(answer);
            let unreadable: Vec<_> = said.iter().filter(|l| l.starts_with("Unreadable")).collect();
            assert!(
                matches!(unreadable[..], [only] if only.starts_with(&line)),
                "{how:?} {file}: {said:?}"
            );
            // The same card once it is dead: what the system remembers is the beginning of files.
            let dead = |ask, path: &Path| ask == Ask::Middle || one(ask, path);
            assert!(is_unreadable(broken(card.path(), &dead)), "{how:?} {file}");
        }
    }
}

/// The games of one console are listed first: when none of them reads, the others are still asked.
#[test]
fn a_console_that_does_not_read_does_not_condemn_the_others() {
    let disc = chd();
    let card = card(&[
        ("Games/PS1/A.m3u", b"Disc 1.chd\nDisc 2.chd\n"),
        ("Games/PS1/Disc 1.chd", &disc),
        ("Games/PS1/Disc 2.chd", &disc),
        ("Games/GBA/Good.gba", b"rom"),
        ("Games/SNES/Good.sfc", b"rom"),
    ]);
    for how in [Ask::Open, Ask::Read] {
        let damaged = |ask, path: &Path| ask == how && path.parent().unwrap().ends_with("PS1");
        let answer = broken(card.path(), &damaged);
        assert!(answer.is_ok(), "{how:?}: the card reads");
        let lines = ["a.m3u", "disc 1.chd", "disc 2.chd"];
        let mut said = told(answer);
        said.sort();
        assert_eq!(said, lines.map(|file| format!("Unreadable games/ps1/{file} x1")), "{how:?}");
        // The same card once it is dead.
        let dead = |ask, path: &Path| ask == Ask::Middle || damaged(ask, path);
        assert!(is_unreadable(broken(card.path(), &dead)), "{how:?}");
    }
}

/// A .port is read whole, so the system may remember all of it: the files of its game speak.
#[test]
fn a_pc_game_already_read_does_not_speak_for_the_card() {
    let card = card(&[
        ("Games/PORTS/A.port", b"blobbyvolley2\n"),
        ("Games/PORTS/B.port", b"blobbyvolley2\n"),
        ("System/external/port.sh", b"#!/bin/sh"),
    ]);
    let opened = Cell::new(0);
    let one = |ask, path: &Path| {
        opened.set(opened.get() + usize::from(ask == Ask::Open && path.ends_with("port.sh")));
        ask == Ask::Read && path.ends_with("B.port")
    };
    let said = told(broken(card.path(), &one));
    assert!(said.contains(&"Unreadable games/ports/b.port x1".into()), "{said:?}");
    assert_eq!(opened.get(), 1);
    // Dead, but for the sheet it remembers.
    let dead = |ask, path: &Path| ask == Ask::Read && !path.ends_with("A.port");
    assert!(is_unreadable(broken(card.path(), &dead)));
}

/// The system may remember what it has just read: the same place proves nothing the next time.
#[test]
fn a_file_speaks_for_the_card_once() {
    let disc = chd();
    let alive = card(&[
        ("Games/PS1/1.chd", &disc),
        ("Games/PS1/2.pbp", b"data"),
        ("Games/PS1/3.chd", &disc),
    ]);
    let dead = Cell::new(false);
    let dies = |ask, path: &Path| {
        if ask == Ask::Open && path.ends_with("2.pbp") {
            dead.set(true);
        }
        let first = path.ends_with("1.chd");
        ask == Ask::Read && (first || (dead.get() && !path.ends_with("2.pbp")))
    };
    assert!(is_unreadable(broken(alive.path(), &dies)));
    // Nor does a sheet read whole for the game before.
    let read = card(&[
        ("Games/PS1/A.m3u", b"gone.chd\nZ.cue\n"),
        ("Games/PS1/M.chd", &disc),
        ("Games/PS1/Z.cue", b"FILE \"gone.bin\" BINARY\n"),
    ]);
    let one = |ask, path: &Path| ask == Ask::Read && path.ends_with("M.chd");
    assert!(is_unreadable(broken(read.path(), &one)));
}

#[test]
fn a_file_deleted_as_it_is_opened_is_not_a_dead_card() {
    let card = card(&[("Games/PS1/A.chd", &chd())]);
    let gone = Cell::new(false);
    let answer = ask(card.path(), &LIMITS, &AtomicBool::new(false), &|ask, path| {
        if ask == Ask::Open {
            gone.set(true);
        }
        (gone.get() && path.ends_with("A.chd")).then_some(ErrorKind::NotFound)
    });
    let report = answer.unwrap();
    assert!(gone.get());
    assert_eq!((report.games, report.problems.len()), (0, 0));
}

/// A stop raised while others are asked to speak for the card is a stop, whatever they say.
#[test]
fn a_stop_is_heard_while_the_card_is_in_doubt() {
    let disc = chd();
    let card = card(&[
        ("Games/PS1/1.chd", &disc),
        ("Games/PS1/2.pbp", b""),
        ("Games/PS1/3.pbp", b"data"),
        ("Games/PS1/4.pbp", b"data"),
        ("Games/PS1/5.pbp", b"data"),
        ("Games/PS1/6.pbp", b"data"),
    ]);
    let listed = Cell::new(false);
    // An empty file says nothing: the next one would be asked. The third that fails would end it.
    for last in ["2.pbp", "3.pbp", "5.pbp"] {
        let stop = AtomicBool::new(false);
        let answer = ask(card.path(), &LIMITS, &stop, &|ask, path| {
            assert!(
                matches!(ask, Ask::Read | Ask::Middle) || !stop.load(Ordering::Relaxed),
                "{ask:?} {path:?} after the stop"
            );
            if ask == Ask::Open && path.ends_with(last) {
                stop.store(true, Ordering::Relaxed);
            }
            (ask == Ask::Read && !path.ends_with("2.pbp")).then_some(ErrorKind::Other)
        });
        assert!(matches!(answer, Err(End::Stopped)), "{last}");
    }
    // While the last playlist is asked for its discs, too.
    let card = self::card(&[
        ("Games/PS1/M.chd", &disc),
        ("Games/PS1/Z.m3u", b"gone.chd\n"),
    ]);
    let stop = AtomicBool::new(false);
    let answer = ask(card.path(), &LIMITS, &stop, &|ask, path| {
        if ask == Ask::Open && path.ends_with("M.chd") {
            return Some(ErrorKind::Other);
        }
        if ask == Ask::Stat && path.ends_with("gone.chd") && listed.replace(true) {
            stop.store(true, Ordering::Relaxed);
        }
        None
    });
    assert!(matches!(answer, Err(End::Stopped)));
}

/// A folder can open from memory: one of its entries has to come too.
#[test]
fn a_games_folder_that_lists_nothing_any_more_is_a_dead_card() {
    let card = card(&[("Games/GBA/A.gba", b"rom")]);
    let never = AtomicBool::new(false);
    for error in [ErrorKind::Other, ErrorKind::NotFound] {
        let asked = Cell::new(0);
        let dies = |ask: Ask, path: &Path| {
            let games = ask == Ask::Entry && path.ends_with("Games");
            (games && asked.replace(asked.get() + 1) >= 1).then_some(error)
        };
        assert!(is_unreadable(ask(card.path(), &LIMITS, &never, &dies)), "{error:?}");
        assert_eq!(asked.get(), 2);
    }
    let first = |ask, path: &Path| ask == Ask::Entry && path.ends_with("Games");
    assert!(is_unreadable(broken(card.path(), &first)));
    let empty = self::card(&[]);
    assert_eq!(broken(empty.path(), &|_, _| false).unwrap(), CardReport::default());
}

/// The card can say that a file is not there because it does not read any more.
#[test]
fn nothing_is_missing_from_a_card_that_does_not_read() {
    let missing = ["Missing games/ps1/gone.bin x1 starts"];
    let sheet: &[u8] = b"FILE \"A.bin\" BINARY\nFILE \"gone.bin\" BINARY\n";
    let files = [("Games/PS1/A.cue", sheet), ("Games/PS1/A.bin", b"data")];
    // A game never opened, then the image of the one that lacks a file.
    for more in [Some(("Games/GBA/B.gba", &b"rom"[..])), None] {
        let card = card(&files.into_iter().chain(more).collect::<Vec<_>>());
        assert_eq!(told(broken(card.path(), &|_, _| false)), missing);
        assert!(is_unreadable(broken(card.path(), &|ask, _| ask == Ask::Middle)));
    }
    // With nothing else to read, the sheet that did read is believed.
    let alone = card(&[("Games/PS1/A.cue", b"FILE \"gone.bin\" BINARY\n")]);
    assert_eq!(told(broken(alone.path(), &|_, _| false)), ["Missing games/ps1/gone.bin x1"]);
}

/// Playlists alone say nothing of the card: each is read a few times, not once for each other.
#[test]
fn a_damaged_playlist_does_not_have_the_others_read_over_and_over() {
    const MANY: usize = 10_000;
    let names: Vec<_> = (0..MANY).map(|n| format!("Games/PS1/{n:05}.m3u")).collect();
    let mut files: Vec<(&str, &[u8])> = names.iter().map(|n| (&n[..], &b"gone.chd\n"[..])).collect();
    files.push(("Games/SNES/Good.sfc", b"rom"));
    let card = card(&files);
    // Counted, not timed: how long a question takes is the machine's affair.
    let (asked, opened) = (Cell::new(0), Cell::new(0));
    let said = told(broken(card.path(), &|ask, path| {
        asked.set(asked.get() + 1);
        opened.set(opened.get() + usize::from(ask == Ask::Open));
        // At once: read over and over, they would take hours.
        assert!(opened.get() <= 5 * MANY + 10);
        assert!(asked.get() <= 22 * MANY + 100);
        ask == Ask::Read && path.ends_with("00000.m3u")
    }));
    println!("10 000 playlists: {} questions, {} opened", asked.get(), opened.get());
    assert_eq!(said, ["Missing games/ps1/gone.chd x9999", "Unreadable games/ps1/00000.m3u x1"]);
}

/// A name is one file however it is written, and only so many are kept.
#[test]
fn the_files_remembered_are_bounded_and_say_so() {
    let files = Files::new(2);
    assert!(files.add(Path::new("PS1/A.cue")) && !files.add(Path::new("ps1/a.CUE")));
    assert!(files.has(Path::new("PS1/a.cue")) && !files.has(Path::new("PS1/B.cue")));
    assert!(files.add(Path::new("PS1/B.cue")) && !files.add(Path::new("PS1/B.cue")));
    assert!(!files.cut.get());
    assert!(files.add(Path::new("PS1/C.cue")) && files.add(Path::new("PS1/C.cue")));
    assert!(files.cut.get() && !files.has(Path::new("PS1/C.cue")));

    let wide = Limits { files: 3, ..LIMITS };
    let never = AtomicBool::new(false);
    let capped = |files: &[(&str, &[u8])]| {
        let card = card(files);
        let damaged = |ask, path: &Path| {
            let disc = path.extension().is_some_and(|e| e == "chd");
            (ask == Ask::Read && disc).then_some(ErrorKind::Other)
        };
        ask(card.path(), &wide, &never, &damaged).unwrap().capped
    };
    // Those that did not read.
    let bytes = chd();
    let discs = ["1", "2", "3", "4"].map(|n| format!("Games/PS1/{n}.chd"));
    for n in [3, 4] {
        let list = "1.chd\n2.chd\n3.chd\n4.chd\n";
        let mut files: Vec<(&str, &[u8])> =
            discs[..n].iter().map(|disc| (&disc[..], &bytes[..])).collect();
        files.push(("Games/PS1/A.m3u", &list.as_bytes()[..6 * n]));
        files.push(("Games/GBA/Good.gba", b"rom"));
        assert_eq!(capped(&files), n == 4, "{n} damaged discs");
    }
    // Those read whole.
    let sheets = ["1", "2", "3", "4"].map(|n| format!("Games/PS1/{n}.cue"));
    for n in [3, 4] {
        let mut files: Vec<(&str, &[u8])> =
            sheets[..n].iter().map(|cue| (&cue[..], &b"FILE \"A.bin\" BINARY\n"[..])).collect();
        files.push(("Games/PS1/A.bin", b"data"));
        assert_eq!(capped(&files), n == 4, "{n} sheets");
    }
    const { assert!(LIMITS.files <= 50_000) };
}

/// Each question to a card in trouble can take seconds.
#[test]
fn no_more_is_asked_of_a_card_in_doubt_than_it_takes() {
    let disc = chd();
    let asked = |files: &[(&str, &[u8])], what: Ask, fails: &dyn Fn(Ask, &Path) -> bool| {
        let card = card(files);
        let asked = RefCell::new(Vec::new());
        let answer = broken(card.path(), &|ask, path| {
            if ask == what {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                asked.borrow_mut().push(name);
            }
            fails(ask, path)
        });
        (is_unreadable(answer), asked.into_inner())
    };
    let times = |asked: &[String], end: &str| asked.iter().filter(|n| n.ends_with(end)).count();

    // A game never opened comes before those that were, and a damaged file is opened once.
    let files: [(&str, &[u8]); 3] = [
        ("Games/PS1/1.chd", &disc),
        ("Games/PS1/2.chd", &disc),
        ("Games/PS1/3.pbp", b"data"),
    ];
    let (dead, opened) =
        asked(&files, Ask::Open, &|ask, path| ask == Ask::Read && path.ends_with("2.chd"));
    assert!(!dead);
    assert_eq!(opened, ["1.chd", "2.chd", "3.pbp"]);
    // Alone, too.
    let (dead, opened) = asked(&files[1..2], Ask::Open, &|ask, _| ask == Ask::Read);
    assert!(dead);
    assert_eq!(opened, ["2.chd"]);

    // Playlists that fail one after the other.
    let names: Vec<_> = (0..9).map(|n| format!("Games/PS1/{n}.m3u")).collect();
    let lists: Vec<_> = names.iter().map(|name| (&name[..], &b"gone.chd\n"[..])).collect();
    let (dead, opened) = asked(&lists, Ask::Open, &|ask, _| ask == Ask::Open);
    assert!(dead);
    assert_eq!(opened.len(), 1 + WITNESSES);

    // Sheets that fail within one playlist: neither its other files nor the next playlist is opened.
    let files: [(&str, &[u8]); 9] = [
        ("Games/PS1/M.chd", &disc),
        ("Games/PS1/P.m3u", b"1.cue\n2.cue\n3.cue\n4.cue\n5.cue\n6.chd\n"),
        ("Games/PS1/1.cue", SHEET),
        ("Games/PS1/2.cue", SHEET),
        ("Games/PS1/3.cue", SHEET),
        ("Games/PS1/4.cue", SHEET),
        ("Games/PS1/5.cue", SHEET),
        ("Games/PS1/6.chd", &disc),
        ("Games/PS1/Z.m3u", b"gone.chd\n"),
    ];
    let (dead, opened) = asked(&files, Ask::Open, &|ask, path| {
        ask == Ask::Open && path.extension().is_some_and(|e| e != "m3u")
    });
    assert!(dead);
    assert_eq!(times(&opened, ".cue"), WITNESSES);
    assert_eq!(times(&opened, "6.chd"), 0);
    assert_eq!(times(&opened, "Z.m3u"), 1, "for the shelf");

    // Of the discs a playlist names, one is read: the others are not even opened.
    let files: [(&str, &[u8]); 5] = [
        ("Games/PS1/M.chd", &disc),
        ("Games/PS1/P.m3u", b"1.chd\n2.chd\n3.chd\n"),
        ("Games/PS1/1.chd", &disc),
        ("Games/PS1/2.chd", &disc),
        ("Games/PS1/3.chd", &disc),
    ];
    let (dead, opened) =
        asked(&files, Ask::Open, &|ask, path| ask == Ask::Read && path.ends_with("M.chd"));
    assert!(!dead);
    assert_eq!(times(&opened, ".chd"), 1 + 1 + 3, "{opened:?}");

    // Two damaged discs, one after the other: the playlist that spoke for the card is not read
    // again to find the second witness.
    let files: [(&str, &[u8]); 7] = [
        ("Games/PS1/A.m3u", b"1.chd\n2.chd\n"),
        ("Games/PS1/1.chd", &disc),
        ("Games/PS1/2.chd", &disc),
        ("Games/PS1/Y.m3u", b"y1.chd\n"),
        ("Games/PS1/y1.chd", &disc),
        ("Games/PS1/Z.m3u", b"z1.chd\n"),
        ("Games/PS1/z1.chd", &disc),
    ];
    let (dead, opened) = asked(&files, Ask::Open, &|ask, path| {
        ask == Ask::Read && (path.ends_with("y1.chd") || path.ends_with("z1.chd"))
    });
    assert!(!dead);
    assert_eq!(times(&opened, "A.m3u"), 3, "shelf, check, witness: {opened:?}");

    // What a playlist names is remembered no longer than the playlist is looked at: for each of
    // the two, for the shelf then for the check.
    let files: [(&str, &[u8]); 3] = [
        ("Games/PS1/M.chd", &disc),
        ("Games/PS1/P.m3u", b"gone.chd\n"),
        ("Games/PS1/Q.m3u", b"gone.chd\n"),
    ];
    let (dead, seen) =
        asked(&files, Ask::Stat, &|ask, path| ask == Ask::Read && path.ends_with("M.chd"));
    assert!(dead);
    assert_eq!(times(&seen, "gone.chd"), 2 + 2);
}

/// Taken away once its games are listed: the first that is gone is enough to know.
#[test]
fn a_card_taken_away_is_soon_left() {
    let card = card(&[
        ("Games/GBA/A.gba", b"rom"),
        ("Games/GBA/B.gba", b"rom"),
        ("Games/GBA/C.gba", b"rom"),
    ]);
    let looked = Cell::new(0);
    let gone = |ask: Ask, path: &Path| {
        if ask == Ask::Stat {
            looked.set(looked.get() + 1);
        }
        let away = ask == Ask::Stat || (looked.get() > 0 && path.ends_with("Games"));
        away.then_some(ErrorKind::NotFound)
    };
    assert!(is_unreadable(ask(card.path(), &LIMITS, &AtomicBool::new(false), &gone)));
    assert_eq!(looked.get(), 1);
}
