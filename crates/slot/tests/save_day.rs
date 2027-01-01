//! The save as it was before the first game of the day, kept in the copies of the game: on every
//! console, once a day, only when it changed, and never at the price of the game or of its save.

mod common;

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::Phase;
use slot::audio::StubSink;
use slot::save_backup::daily::{before_play, DayCopy, LIMIT, PLAY};
use slot::save_backup::exclusive;
use slot::save_backup::whole::{self, begin, KEPT, MOST};
use slot::save_choice::{store, Aside, Choice};
use slot::save_restore::list::{give_back, list};
use slot::save_restore::Origin;
use slot::save_shelter::Place;
use slot::session::Session;
use slot::sync::files::{day, day_start};
use slot_input::{Action, Btn};
use slot_store::{scan, write_slot_state, Cart, Platform, SlotState};
use tempfile::TempDir;

const PORT: &str = "Saves/PORTS/blobbyvolley2/a/save.dat";
const SAV: &str = "Saves/GBA/Game.sav";
const DAY: u64 = 86_400;

/// One card is written at a time in the whole process: a test that holds it back would take the
/// time a launch of another test has.
static LAUNCHES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A PSP image that says it is `ULES00001`, and no more.
fn pbp() -> Vec<u8> {
    let mut sfo = b"\0PSF\x01\x01\0\0".to_vec();
    for n in [36u32, 45, 1] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend([0, 0, 4, 2]);
    for n in [10u32, 10, 0] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend(b"DISC_ID\0\0ULES00001\0");
    let mut out = b"\0PBP\0\0\x01\0".to_vec();
    for at in [40, 40 + sfo.len() as u32, 0, 0, 0, 0, 0, 0] {
        out.extend(at.to_le_bytes());
    }
    [out, sfo].concat()
}

/// The game `rom` alone on its card, and its save.
fn card(rom: &str, sav: &str) -> (TempDir, Cart) {
    let d = tmp_root_with_carts(&[]);
    let body = match rom {
        _ if rom.contains("/PSP/") => pbp(),
        _ if rom.contains("/PORTS/") => b"blobbyvolley2\n".to_vec(),
        _ => vec![0; 0x8000],
    };
    put(d.path(), rom, &body);
    put(d.path(), sav, b"day one");
    let cart = scan(d.path()).unwrap().remove(0);
    (d, cart)
}

fn gba() -> (TempDir, Cart) {
    card("Games/GBA/Game.gba", SAV)
}

fn port() -> (TempDir, Cart) {
    card("Games/PORTS/Blobby.port", PORT)
}

fn play(root: &Path, cart: &Cart) {
    before_play(root, cart, Instant::now() + Duration::from_secs(60));
}

/// A busy machine may take all of [`LIMIT`], and the game goes in without its copy, as it must. Only
/// such a launch is made again, three in all: `launch` says whether it has its copy, and its time.
fn has_its_copy(what: &str, launch: impl Fn() -> (bool, Duration)) {
    for _ in 0..3 {
        let (copied, took) = launch();
        if copied {
            return;
        }
        assert!(took >= LIMIT, "{what}: no copy after {took:?}");
    }
    panic!("{what}: no copy, three times");
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// Every file of `Backups`, from the root of the card, with what it holds, in order.
fn kept(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.join("Backups")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => dirs.push(path),
                false => {
                    let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                    out.push((name, std::fs::read(&path).unwrap()));
                }
            }
        }
    }
    out.sort();
    out
}

/// What the copies made before playing hold, in the order of their dates.
fn of_days(root: &Path) -> Vec<String> {
    let ours = |name: &String| name.starts_with(PLAY) || name.contains("-play/");
    let kept = kept(root).into_iter().filter(|(name, _)| ours(name));
    kept.map(|(_, bytes)| String::from_utf8(bytes).unwrap()).collect()
}

/// Gives every copy made before playing the date `at`, by its name, and `written`, by its file.
fn dated(root: &Path, at: u64, written: u64) {
    let day_of = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    for under in [PLAY, whole::WHOLE] {
        for from in std::fs::read_dir(root.join(under)).into_iter().flatten() {
            let from = from.unwrap().path();
            let to = root.join(under).join(day(at));
            if day_of(&from) != day(at) {
                std::fs::rename(&from, &to).unwrap();
            }
            if under == whole::WHOLE {
                for copy in std::fs::read_dir(&to).unwrap() {
                    let copy = copy.unwrap().path();
                    std::fs::rename(copy, to.join(format!("{at}-play"))).unwrap();
                }
            }
        }
    }
    for (name, _) in kept(root) {
        let file = std::fs::File::options().write(true).open(root.join(name)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(written)).unwrap();
    }
}

#[test]
fn every_console_keeps_the_save_from_before_the_first_game_of_the_day() {
    let mut seen = vec![Platform::Gbav];
    for (rom, sav) in [
        ("Games/GBA/Game.gba", SAV),
        ("Games/GB/Game.gb", "Saves/GB/Game.sav"),
        ("Games/GBC/Game.gbc", "Saves/GBC/Game.sav"),
        ("Games/NES/Game.nes", "Saves/NES/Game.sav"),
        ("Games/SNES/Game.sfc", "Saves/SNES/Game.srm"),
        ("Games/MD/Game.md", "Saves/MD/Game.sav"),
        ("Games/SMS/Game.sms", "Saves/SMS/Game.sav"),
        ("Games/GG/Game.gg", "Saves/GG/Game.sav"),
        ("Games/PS1/Game.chd", "Saves/PS1/Game.sav"),
        ("Games/PSP/Game.pbp", "Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN"),
        ("Games/NEOGEO/mslug.neo", "Saves/NEOGEO/mslug.nv"),
        ("Games/TIC80/Game.tic", "Saves/TIC80/Game.sav"),
        ("Games/PORTS/Blobby.port", PORT),
        #[cfg(feature = "nds")]
        ("Games/NDS/Game.nds", "Saves/NDS/Game.sav"),
    ] {
        let (d, cart) = card(rom, sav);
        seen.push(cart.platform);
        play(d.path(), &cart);
        assert_eq!(of_days(d.path()), ["day one"], "{rom}");
        for later in ["played", "played on"] {
            put(d.path(), sav, later.as_bytes());
            play(d.path(), &cart);
            assert_eq!(of_days(d.path()), ["day one"], "{rom}: once a day");
        }
        let listed = list(d.path(), &cart).copies;
        assert_eq!(listed.iter().map(|c| c.origin).collect::<Vec<_>>(), [Origin::Play], "{rom}");
        give_back(d.path(), &cart, &listed[0].id).unwrap();
        assert_eq!(std::fs::read(d.path().join(sav)).unwrap(), b"day one", "{rom}");
    }
    let left: Vec<Platform> = Platform::ALL.into_iter().filter(|p| !seen.contains(p)).collect();
    assert!(left.is_empty() || !cfg!(feature = "nds"), "{left:?}");
}

#[test]
fn another_day_has_its_copy_only_when_the_save_changed() {
    for ((d, cart), sav) in [(gba(), SAV), (port(), PORT)] {
        play(d.path(), &cart);
        dated(d.path(), now() - DAY, now() - DAY);
        let before = kept(d.path());
        play(d.path(), &cart);
        assert_eq!(kept(d.path()), before, "{sav}: written for nothing");
        put(d.path(), sav, b"day two");
        play(d.path(), &cart);
        assert_eq!(of_days(d.path()), ["day one", "day two"], "{sav}");
    }
}

/// Whatever it was made for, the last copy is one.
#[test]
fn a_save_kept_already_is_not_kept_again() {
    let (d, cart) = gba();
    put(d.path(), &format!("Backups/sync/{}/{SAV}", day(now())), b"day one");
    let before = kept(d.path());
    play(d.path(), &cart);
    assert_eq!(kept(d.path()), before);
    put(d.path(), SAV, b"changed since");
    play(d.path(), &cart);
    assert_eq!(of_days(d.path()), ["changed since"]);

    let (d, cart) = port();
    begin(d.path(), whole::SYNC, "bbbb0002", "Saves/PORTS/blobbyvolley2").unwrap();
    whole::end(d.path(), "bbbb0002");
    let before = kept(d.path());
    assert_eq!(before.len(), 1);
    play(d.path(), &cart);
    assert_eq!(kept(d.path()), before);
    put(d.path(), PORT, b"changed since");
    play(d.path(), &cart);
    assert_eq!(of_days(d.path()), ["changed since"], "the one of a sync is not the one of the day");
}

/// The last copy is the last by its date, wherever it is: a save that came back to an older one is
/// not kept already.
#[test]
fn an_older_copy_of_the_same_save_is_not_the_last() {
    for (old, new) in [("web", "sync"), ("sync", "web")] {
        let (d, cart) = gba();
        for (origin, date, bytes) in [(old, "2026-01-01", "day one"), (new, "2026-01-02", "another")] {
            let copy = format!("Backups/{origin}/{date}/{SAV}");
            put(d.path(), &copy, bytes.as_bytes());
            let file = std::fs::File::options().write(true).open(d.path().join(copy)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(day_start(date).unwrap())).unwrap();
        }
        play(d.path(), &cart);
        assert_eq!(of_days(d.path()), ["day one"], "{old} then {new}");
    }
}

/// Nor is a state a copy of the save.
#[test]
fn a_newer_copy_of_a_state_changes_nothing() {
    let (d, cart) = gba();
    let old = format!("Backups/sync/2026-01-01/{SAV}");
    put(d.path(), &old, b"day one");
    let file = std::fs::File::options().write(true).open(d.path().join(&old)).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(day_start("2026-01-01").unwrap())).unwrap();
    put(d.path(), &format!("Backups/web/{}/States/GBA/mgba/Game/resume.state", day(now())), b"state");
    let before = kept(d.path());
    play(d.path(), &cart);
    assert_eq!(kept(d.path()), before);
}

/// The save of two days ago is back: its copy takes the date of today, and is the one of today.
#[test]
fn a_copy_dated_again_is_the_one_of_the_day() {
    let (d, cart) = port();
    for (n, word) in [(3, "a"), (2, "b")] {
        let at = now() - n * DAY;
        let copy = format!("{}/{}/{at}-play/{PORT}", whole::WHOLE, day(at));
        put(d.path(), &copy, word.as_bytes());
        let file = std::fs::File::options().write(true).open(d.path().join(copy)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    }
    for word in ["a", "c"] {
        put(d.path(), PORT, word.as_bytes());
        play(d.path(), &cart);
        assert_eq!(of_days(d.path()), ["b", "a"], "{word}");
    }
}

/// A clock that went back: one copy for the day it says, dated after the others, and no more.
#[test]
fn a_clock_that_went_back_gives_one_copy_a_day() {
    let ahead = day_start("2090-01-01").unwrap();
    for ((d, cart), sav) in [(gba(), SAV), (port(), PORT)] {
        play(d.path(), &cart);
        // Made on another day, when the clock was ahead.
        dated(d.path(), ahead, ahead);
        for word in ["now", "later"] {
            put(d.path(), sav, word.as_bytes());
            play(d.path(), &cart);
            assert_eq!(of_days(d.path()), ["day one", "now"], "{sav}: {word}");
        }
        assert!(kept(d.path()).iter().all(|(name, _)| name.contains("/2090-01-01/")), "{sav}");
        // The newest is the one just made: it is the last to go.
        let first = &list(d.path(), &cart).copies[0];
        let sound = std::fs::read(d.path().join(match first.id.starts_with("Backups/") {
            true => format!("{}/{sav}", first.id),
            false => format!("Backups/{}", first.id),
        }));
        assert_eq!(sound.unwrap(), b"now", "{sav}");
    }
}

#[test]
fn a_game_never_saved_has_no_copy() {
    for sav in [None, Some(&b""[..]), Some(&[0xff; 1024])] {
        let (d, cart) = gba();
        match sav {
            None => std::fs::remove_file(d.path().join(SAV)).unwrap(),
            Some(bytes) => put(d.path(), SAV, bytes),
        }
        play(d.path(), &cart);
        assert!(!d.path().join("Backups").exists(), "{:?}", sav.map(<[u8]>::len));
    }
    for sav in [None, Some(b"")] {
        let (d, cart) = port();
        match sav {
            None => std::fs::remove_file(d.path().join(PORT)).unwrap(),
            Some(bytes) => put(d.path(), PORT, bytes),
        }
        play(d.path(), &cart);
        assert!(!d.path().join("Backups").exists(), "{sav:?}");
    }
}

#[test]
fn a_save_too_big_is_left_alone() {
    for ((d, cart), sav) in [(gba(), SAV), (port(), PORT)] {
        let file = std::fs::File::create(d.path().join(sav)).unwrap();
        file.set_len(MOST + 1).unwrap();
        play(d.path(), &cart);
        assert!(!d.path().join("Backups").exists(), "{sav}");
        assert_eq!(file.metadata().unwrap().len(), MOST + 1, "{sav}");
    }
}

/// What a sync or a save put back left half way is no save: the one from before is kept already.
#[test]
fn half_a_save_is_not_kept() {
    let game = "Saves/PORTS/blobbyvolley2";
    let (d, cart) = port();
    begin(d.path(), whole::SYNC, "bbbb0002", game).unwrap();
    put(d.path(), PORT, b"half of theirs");
    let before = kept(d.path());
    play(d.path(), &cart);
    assert_eq!(kept(d.path()), before);

    let (d, cart) = port();
    begin(d.path(), whole::SYNC, "bbbb0002", game).unwrap();
    whole::end(d.path(), "bbbb0002");
    let copy = kept(d.path()).remove(0).0;
    let files = vec![Aside { path: PORT.into(), copy }];
    let choice = Choice { game: game.into(), from: "0000".into(), files, back: true, ..Choice::default() };
    store::save(d.path(), &[choice]).unwrap();
    put(d.path(), PORT, b"half put back");
    let before = kept(d.path());
    play(d.path(), &cart);
    assert_eq!(kept(d.path()), before);
}

/// The copies of ten days for one file, of five for several. One of another origin stays, unless
/// the save is several files and nothing waits for it.
#[test]
fn old_days_go_and_what_is_waited_for_stays() {
    let (d, cart) = gba();
    for n in 0..12 {
        put(d.path(), &format!("Backups/sync/2026-01-{:02}/{SAV}", n + 1), format!("sync {n}").as_bytes());
        put(d.path(), &format!("{PLAY}/2026-02-{:02}/{SAV}", n + 1), format!("day {n:02}").as_bytes());
        let file = d.path().join(format!("{PLAY}/2026-02-{:02}/{SAV}", n + 1));
        let long_ago = UNIX_EPOCH + Duration::from_secs(day_start("2026-02-01").unwrap());
        std::fs::File::options().write(true).open(file).unwrap().set_modified(long_ago).unwrap();
    }
    play(d.path(), &cart);
    let days = of_days(d.path());
    assert_eq!((days.len(), days[0].as_str(), days[9].as_str()), (10, "day 03", "day one"));
    assert_eq!(kept(d.path()).len(), 22, "a copy made before a sync went");

    for waited in [true, false] {
        let (d, cart) = port();
        let at = day_start("2026-01-01").unwrap();
        for n in 0..6 {
            let at = at + n * DAY;
            let origin = if n == 0 { "sync" } else { "play" };
            let copy = format!("{}/{}/{at}-{origin}/{PORT}", whole::WHOLE, day(at));
            put(d.path(), &copy, format!("day {n}").as_bytes());
            let file = std::fs::File::options().write(true).open(d.path().join(&copy)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
            if n == 0 && waited {
                let files = vec![Aside { path: PORT.into(), copy }];
                let game = "Saves/PORTS/blobbyvolley2".into();
                let choice = Choice { game, from: "bbbb0002".into(), files, ..Choice::default() };
                store::save(d.path(), &[choice]).unwrap();
            }
        }
        play(d.path(), &cart);
        let left = kept(d.path());
        assert_eq!(left.iter().any(|(name, _)| name.contains("-sync/")), waited);
        assert_eq!(left.len(), KEPT + usize::from(waited));
    }
}

/// Out of time, there is no copy and nothing left of one, the save as it was.
#[test]
fn out_of_time_nothing_is_kept_nor_lost() {
    for ((d, cart), sav) in [(gba(), SAV), (port(), PORT)] {
        before_play(d.path(), &cart, Instant::now());
        assert!(!d.path().join("Backups").exists(), "{sav}");
        assert_eq!(std::fs::read(d.path().join(sav)).unwrap(), b"day one");
        play(d.path(), &cart);
        assert_eq!(of_days(d.path()), ["day one"], "{sav}: the next launch does it");
    }
}

/// Another write holds the card for as long as it likes: the game goes on.
#[test]
fn a_launch_never_waits_longer_than_said() {
    let _alone = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner());
    let (d, cart) = gba();
    let busy = exclusive();
    let began = Instant::now();
    DayCopy::start(d.path(), &cart, Ok(())).unwrap().wait();
    let waited = began.elapsed();
    assert!(waited >= LIMIT && waited < LIMIT + Duration::from_secs(1), "{waited:?}");
    drop(busy);
    drop(exclusive());
    assert!(!d.path().join("Backups").exists());
}

/// It is asked on the thread that draws: a game with one file has nothing to wait for there.
#[test]
fn a_game_that_starts_does_not_wait_for_a_write() {
    let _alone = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner());
    let (d, cart) = gba();
    let _busy = exclusive();
    let (done, over) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        whole::played(d.path(), &cart);
        let _ = done.send(());
    });
    over.recv_timeout(Duration::from_secs(10)).expect("it waits");
}

/// What a console that went off in the middle left goes at the start.
#[test]
fn half_a_copy_goes_at_the_start() {
    let (d, _) = gba();
    let half = format!("{PLAY}/2026-12-24/Saves/GBA/.Game.sav.1.0.tmp");
    put(d.path(), &half, b"day");
    slot::root::sweep_temps(d.path());
    assert!(!d.path().join(half).exists());
}

/// PPSSPP and the ports write over their saves as soon as slot is gone. Another card, put in since
/// slot started, is left as it is.
#[test]
fn a_game_played_outside_has_its_copy_before_it_goes() {
    let _alone = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner());
    let psp = ("Games/PSP/Game.pbp", "Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN");
    let blobby = ("Games/PORTS/Blobby.port", PORT);
    let launch = |(rom, sav): (&str, &str), ours: bool| {
        let (d, _) = card(rom, sav);
        for path in [
            "System/PPSSPP/PPSSPPSDL",
            "System/PPSSPP/lib/libSDL2-2.0.so.0",
            "System/external/psp.sh",
            "System/external/port.sh",
            "Games/PORTS/blobbyvolley2/blobby.aarch64",
            "Games/PORTS/blobbyvolley2/gptokeyb",
            "Games/PORTS/blobbyvolley2/blobby.gptk",
            "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
            "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
        ] {
            put(d.path(), path, b"#");
        }
        // The pad, as BaseOS says it is there.
        let run = tempfile::tempdir().unwrap();
        put(run.path(), "udev/baseos-udevd.lock", b"");
        put(run.path(), "udev/data/c13:65", b"I:1\nE:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\n");
        std::env::set_var("SLOT_RUN", run.path());
        write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
        put(d.path(), "Config/card-id.txt", &[b'a'; 32]);
        let mut a = app_booting_at(d.path(), CLOCK_IS_SET).0;
        a.open_shelter(&Place::sound(run.path().join("slot-saves")));
        if !ours {
            put(d.path(), "Config/card-id.txt", &[b'b'; 32]);
        }
        let began = Instant::now();
        a.apply(Action::GbaDown(Btn::A));
        a.apply(Action::GbaUp(Btn::A));
        for _ in 0..240 {
            a.update(1.0 / 60.0);
            if a.relaunching() {
                break;
            }
        }
        assert!(a.relaunching(), "{rom}: {:?}", a.phase());
        let took = began.elapsed();
        std::env::remove_var("SLOT_RUN");
        (of_days(d.path()), took)
    };
    for game in [psp, blobby] {
        has_its_copy(game.0, || {
            let (copies, took) = launch(game, true);
            (copies == ["day one"], took)
        });
        assert!(launch(game, false).0.is_empty(), "{}: on another card", game.0);
    }
}

/// Neo Geo and DS cores write their saves by themselves, from the moment they have the game.
#[test]
fn a_game_played_here_has_its_copy_before_the_core_has_it() {
    let _alone = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner());
    has_its_copy(SAV, || {
        let (d, _) = gba();
        // Long to copy: only a core that waits has it kept.
        let big = vec![7; 4 << 20];
        put(d.path(), SAV, &big);
        write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
        let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
        let began = Instant::now();
        s.app_mut().apply(Action::GbaDown(Btn::A));
        s.app_mut().apply(Action::GbaUp(Btn::A));
        let end = Instant::now() + Duration::from_secs(20);
        while s.emu().is_none() {
            assert!(Instant::now() < end, "no core: {:?}", s.app().phase());
            std::thread::sleep(Duration::from_millis(2));
            s.update(1.0 / 60.0);
        }
        let took = began.elapsed();
        assert!(matches!(s.app().phase(), Phase::Inserting { .. } | Phase::Playing { .. }));
        (kept(d.path()).iter().any(|(name, bytes)| name.starts_with(PLAY) && *bytes == big), took)
    });
}
