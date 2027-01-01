//! TIC-80: a cartridge made here goes in from its shelf, keeps its persistent memory on the card,
//! has no states, and comes back out when it closes by itself. What needs TIC-80's own core is
//! skipped without it: `cores/tic80/build.sh WORKDIR x86_64-windows-gnu` (or this computer's
//! target) makes one, for `vendor/` or `SLOT_TIC80`.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{app_playing_in, clocked, tmp_root_with_carts};
use slot::app::Phase;
use slot::audio::StubSink;
use slot::emu::CoreState;
use slot::persist::Snapshot;
use slot::session::Session;
use slot_input::{Action, Btn, RawEvent};
use slot_retro::{ButtonMask, LibretroCore, RetroCore};
use slot_store::{Core, Platform};
use slot_ui::QuickRow;

/// A cartridge of code alone: a chunk's kind and its size, then what it holds. 5 is the code, 17
/// the colours TIC-80 starts with.
fn cart(code: &str) -> Vec<u8> {
    let mut tic = vec![5];
    tic.extend((code.len() as u16).to_le_bytes());
    tic.push(0);
    tic.extend(code.as_bytes());
    tic.extend([17, 0, 0, 0]);
    tic
}

/// Counts its starts in the first number it keeps, and the presses of A in the second. X quits.
const COUNTS: &str = "-- script: lua
pmem(0,pmem(0)+1)
function TIC()
 cls(2)
 if btnp(4) then pmem(1,pmem(1)+1) end
 if btnp(6) then exit() end
end
";

fn core() -> Option<PathBuf> {
    let vendored = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor").join(slot::core::dylib_name(Core::Tic80));
    let path = std::env::var_os("SLOT_TIC80").map_or(vendored, PathBuf::from);
    let here = path.exists();
    if !here {
        eprintln!("no TIC-80 core on this computer, skipping");
    }
    here.then_some(path)
}

fn open(core: &Path, rom: &Path) -> Box<dyn RetroCore> {
    let mut core = slot::core::open_core_for_palette(
        rom.parent().unwrap(),
        Core::Tic80,
        Platform::Tic80,
        "auto",
        false,
        None,
        &[core.to_path_buf()],
    );
    core.load(rom).expect("the cartridge loads");
    core
}

fn numbers(save: &[u8]) -> (u32, u32) {
    let at = |n: usize| u32::from_le_bytes(save[n * 4..n * 4 + 4].try_into().unwrap());
    (at(0), at(1))
}

#[test]
fn a_cartridge_runs_whole_and_plays_its_buttons() {
    let Some(path) = core() else { return };
    let _alone = common::core_lock();
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Counts.tic");
    std::fs::write(&rom, cart(COUNTS)).unwrap();
    let mut core = open(&path, &rom);
    for _ in 0..3 {
        core.run_frame(ButtonMask::default());
    }
    // Without the border: three times as large fills a 720-wide screen.
    let (w, h, black) = slot_retro::hires_latest(&mut 0, |w, h, picture| {
        (w, h, picture.chunks(4).filter(|p| p[..3] == [0, 0, 0]).count())
    })
    .expect("a picture for the video pass");
    assert_eq!((w, h, black), (240, 136, 0));
    assert!(!core.take_audio().is_empty());
    let save = core.save_ram().expect("its persistent memory");
    assert_eq!((save.len(), numbers(&save)), (1024, (1, 0)));
    // Our B is where TIC-80's A is.
    for pad in [ButtonMask::B, 0, ButtonMask::A, 0] {
        core.run_frame(ButtonMask(pad));
    }
    assert_eq!(numbers(&core.save_ram().unwrap()), (1, 1));
}

/// TIC-80 calls its persistent memory a state.
#[test]
fn it_gives_no_state_and_takes_none() {
    let Some(path) = core() else { return };
    let _alone = common::core_lock();
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Counts.tic");
    std::fs::write(&rom, cart(COUNTS)).unwrap();
    let mut own = LibretroCore::open(&path).unwrap();
    own.load(&rom).unwrap();
    own.run_frame(ButtonMask::default());
    let claimed = own.serialize().expect("what it calls a state");
    assert_eq!(claimed, own.save_ram().unwrap(), "TIC-80 has real states now: let it keep them");
    drop(own);

    let mut core = open(&path, &rom);
    core.run_frame(ButtonMask::default());
    let save = core.save_ram();
    assert!(core.serialize().is_err());
    assert!(core.unserialize(&[0; 1024]).is_err());
    assert_eq!(core.save_ram(), save, "the save was replaced");
}

#[test]
fn a_game_in_each_language_starts() {
    let Some(path) = core() else { return };
    let _alone = common::core_lock();
    let d = tempfile::tempdir().unwrap();
    for (name, code) in [
        ("moon", "-- script: moon\nexport TIC=->\n pmem 0,7\n"),
        ("yue", "-- script: yue\nglobal TIC = ->\n  pmem 0, 7\n"),
        ("fennel", ";; script: fennel\n(fn _G.TIC [] (pmem 0 7))\n"),
        ("js", "// script: js\nfunction TIC(){pmem(0,7)}\n"),
        ("squirrel", "// script: squirrel\nfunction TIC(){pmem(0,7)}\n"),
        ("wren", "// script: wren\nclass Game is TIC{\n construct new(){}\n TIC(){TIC.pmem(0,7)}\n}\n"),
        ("scheme", ";; script: scheme\n(define (TIC) (t80::pmem 0 7))\n"),
        ("python", "# script: python\ndef TIC():\n pmem(0,7)\n"),
        ("gravity", "// script: gravity\nfunc TIC()\n{\n\tpmem(0,7)\n}\n"),
        ("miniscript", "// script: miniscript\nTIC=function\n    tic80.pmem 0, 7\nend function\n"),
    ] {
        let rom = d.path().join(format!("{name}.tic"));
        std::fs::write(&rom, cart(code)).unwrap();
        let mut core = open(&path, &rom);
        for _ in 0..3 {
            core.run_frame(ButtonMask::default());
        }
        assert!(!core.closed_itself(), "{name}: it stopped");
        assert_eq!(numbers(&core.save_ram().unwrap()).0, 7, "{name}");
    }
}

fn until(s: &mut Session, now: &mut u64, what: &str, mut done: impl FnMut(&mut Session) -> bool) {
    let limit = Instant::now() + Duration::from_secs(20);
    loop {
        *now += 16;
        s.feed(std::iter::empty(), *now);
        s.update(1.0 / 60.0);
        if done(s) {
            return;
        }
        assert!(Instant::now() < limit, "never {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// From the shelf with the real core: played, closed from a menu of its own, played again.
#[test]
fn a_game_keeps_its_memory_on_the_card_and_closes_by_itself() {
    let Some(path) = core() else { return };
    let _alone = common::core_lock();
    let d = tmp_root_with_carts(&[]);
    clocked(d.path());
    let put = |to: &str, bytes: &[u8]| {
        let to = d.path().join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
    };
    put("Games/TIC80/Counts.tic", &cart(COUNTS));
    put(&format!("System/{}", slot::core::dylib_name(Core::Tic80)), &std::fs::read(path).unwrap());
    let sav = d.path().join("Saves/TIC80/Counts.sav");
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    let mut now = 0;
    for start in 1..=2 {
        until(&mut s, &mut now, "on the shelf", |s| matches!(s.app().phase(), Phase::Shelf));
        until(&mut s, &mut now, "in play", |s| {
            if matches!(s.app().phase(), Phase::Shelf) {
                s.app_mut().apply(Action::Insert);
            }
            matches!(s.app().phase(), Phase::Playing { .. })
                && s.emu().map(|e| e.state()) == Some(CoreState::Ready)
        });
        until(&mut s, &mut now, "counted", |s| {
            s.emu().and_then(|e| e.snapshot().save_ram()).is_some_and(|save| numbers(&save).0 == start)
        });
        // Our Y is TIC-80's X.
        now += 16;
        s.feed([RawEvent::Down(Btn::Y)], now);
        until(&mut s, &mut now, "back on the shelf", |s| matches!(s.app().phase(), Phase::Shelf));
        now += 16;
        s.feed([RawEvent::Up(Btn::Y)], now);
        until(&mut s, &mut now, "saved", |_| {
            std::fs::read(&sav).is_ok_and(|save| numbers(&save).0 == start)
        });
    }
    assert!(!d.path().join("States/TIC80/tic80/Counts/resume.state").exists());
}

#[test]
fn its_menu_is_the_others_without_states() {
    let d = tmp_root_with_carts(&[]);
    let game = d.path().join("Games/TIC80/Jeu.tic");
    std::fs::create_dir_all(game.parent().unwrap()).unwrap();
    std::fs::write(&game, cart(COUNTS)).unwrap();
    let mut a = app_playing_in(d.path(), "Jeu");
    a.set_core(Core::Tic80);
    assert_eq!(a.playing_platform(), Platform::Tic80);
    a.apply(Action::QuickMenu);
    assert_eq!(QuickRow::Resume.shown(&a.in_game_hidden()), QuickRow::PLAY);
    for row in [QuickRow::Save, QuickRow::Load, QuickRow::States] {
        assert!(a.in_game_off().contains(&row), "{row:?} is lit");
    }
    assert!(!a.may_rewind() && !a.records_rewind());
}
