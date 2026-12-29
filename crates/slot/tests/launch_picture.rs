//! What a game going in puts on screen before its own first picture: never the last game's. The
//! cores are stand-ins, so these tests hold what is given to be drawn, not the pixels.
//!
//! Nothing here waits on a clock. Game time is stopped while a core's thread is awaited, and an
//! await gives up after a number of turns.

mod common;

use std::path::Path;
use std::sync::MutexGuard;

use slot::app::Phase;
use slot::save_backup;
use slot::session::Session;
use slot_gfx::Draw;
use slot_input::{Btn, RawEvent};
use slot_store::Platform;
use tempfile::TempDir;

const FRAME_MS: u64 = 16;
/// Turns of a thread's await, a millisecond or more each: far past any load of the machine.
const TURNS: u32 = 120_000;
/// Frames any step of the way in or out fits in.
const FRAMES: u32 = 600;

/// Every console whose games run on a core of slot's own.
fn on_a_core() -> impl Iterator<Item = Platform> {
    Platform::ALL.into_iter().filter(|p| *p != Platform::Port)
}

/// What the launch check asks of a card beside the games: a BIOS, and a port's own files.
const BESIDE: [&str; 9] = [
    "BIOS/aes.zip",
    "BIOS/dc/boot.bin",
    "System/external/port.sh",
    "System/PPSSPP/lib/libSDL2-2.0.so.0",
    "Games/PORTS/blobbyvolley2/blobby.aarch64",
    "Games/PORTS/blobbyvolley2/gptokeyb",
    "Games/PORTS/blobbyvolley2/blobby.gptk",
    "Games/PORTS/blobbyvolley2/libs/libphysfs.so.1",
    "Games/PORTS/blobbyvolley2/gl4es/libGL.so.1",
];

fn put(root: &Path, file: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn add_game(root: &Path, platform: Platform, stem: &str) {
    let ext = match platform {
        Platform::Ps1 => "iso",
        p => p.extensions()[0],
    };
    let dir = root.join("Games").join(platform.dir_name());
    std::fs::create_dir_all(&dir).unwrap();
    let rom = match platform.hardware() {
        Platform::Gba => common::gba_rom(),
        Platform::Port => b"blobbyvolley2\n".to_vec(),
        _ => vec![0; 0x8000],
    };
    let game = dir.join(format!("{stem}.{ext}"));
    std::fs::write(&game, rom).unwrap();
    common::ready_dreamcast(root, &game);
}

struct Play {
    session: Session,
    now: u64,
    root: TempDir,
    run: TempDir,
    // Last, so dropped last: `SLOT_RUN` and the save lock belong to the whole process.
    _alone: MutexGuard<'static, ()>,
}

impl Play {
    fn card(games: &[(Platform, &str)]) -> Play {
        let alone = common::core_lock();
        let run = tempfile::tempdir().unwrap();
        std::env::set_var("SLOT_RUN", run.path());
        let root = common::tmp_root_with_carts(&[]);
        BESIDE.iter().for_each(|file| put(root.path(), file));
        for (platform, stem) in games {
            add_game(root.path(), *platform, stem);
        }
        common::clocked(root.path());
        Play {
            session: Session::boot(root.path().to_path_buf()),
            now: 0,
            root,
            run,
            _alone: alone,
        }
    }

    /// One turn, then the rule of this file: a picture is drawn only once the game in the slot
    /// has given one, or it is the plain screen.
    fn turn(&mut self, events: &[RawEvent], ms: u64) {
        self.now += ms;
        self.session.feed(events.iter().copied(), self.now);
        self.session.update(ms as f32 / 1000.0);
        let app = self.session.app();
        let own = self.session.frames_published() > 0;
        assert!(
            own || !app.game_ready(),
            "a game with no picture yet passes for ready: {:?}",
            app.phase()
        );
        assert!(
            !self.draws_game() || app.game_ready() || app.blank_panel().is_some(),
            "a picture is drawn that is not this game's: {:?}",
            app.phase()
        );
    }

    fn step(&mut self) {
        self.turn(&[], FRAME_MS);
    }

    fn tap(&mut self, btn: Btn) {
        self.turn(&[RawEvent::Down(btn)], FRAME_MS);
        self.turn(&[RawEvent::Up(btn)], FRAME_MS);
    }

    fn draws_game(&self) -> bool {
        let mut out = Vec::new();
        self.session.app().draw(&mut out);
        out.iter().any(|d| matches!(d, Draw::Game))
    }

    fn playing(&self) -> bool {
        matches!(self.session.app().phase(), Phase::Playing { .. })
    }

    /// Game time runs.
    fn frames_until(&mut self, what: &str, done: impl Fn(&Play) -> bool) {
        for _ in 0..FRAMES {
            if done(self) {
                return;
            }
            self.step();
        }
        panic!("never came: {what}, {:?}", self.session.app().phase());
    }

    /// Game time stands still while the core's thread works.
    fn await_core(&mut self, what: &str, done: impl Fn(&Play) -> bool) {
        for _ in 0..TURNS {
            if done(self) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.turn(&[], 0);
        }
        panic!("never came: {what}, {:?}", self.session.app().phase());
    }

    fn select(&mut self, platform: Platform, stem: &str) {
        for _ in 0..12 {
            for _ in 0..3 {
                let at = self.session.app().selected_cart();
                if at.is_some_and(|c| c.platform == platform && c.stem == stem) {
                    return;
                }
                self.tap(Btn::Right);
                (0..60).for_each(|_| self.step());
            }
            self.tap(Btn::R1);
            (0..60).for_each(|_| self.step());
        }
        panic!("{platform:?} {stem} is not on the shelves");
    }

    /// Puts the game in and plays it to its first picture. Its core opens only once the screen
    /// has come on, so the wait for a picture always happens.
    fn play(&mut self, platform: Platform, stem: &str) {
        self.select(platform, stem);
        let launches = self.session.launches();
        self.session.app_mut().finish_writes();
        let held = save_backup::exclusive();
        self.tap(Btn::A);
        assert!(!self.session.game_visible(), "{platform:?} {stem}: a picture at once");
        self.frames_until("the plain screen", |p| {
            p.session.app().blank_panel().is_some() && p.draws_game()
        });
        for _ in 0..30 {
            self.step();
            assert!(self.session.app().blank_panel().is_some(), "{platform:?} {stem}");
            assert!(self.session.frame().is_none(), "{platform:?} {stem}: a picture from no core");
        }
        drop(held);
        self.await_core("the core", |p| !p.session.core_settling());
        self.frames_until("the game", Play::playing);
        self.await_core("the first picture", |p| p.session.app().game_ready());
        assert_eq!(self.session.launches(), launches + 1, "{platform:?} {stem}: not a core of its own");
        assert!(self.session.app().blank_panel().is_none());
        self.frames_until("the game on screen", Play::draws_game);
    }

    fn eject(&mut self) {
        self.turn(&[RawEvent::Down(Btn::Menu)], FRAME_MS);
        self.frames_until("the shelf", |p| matches!(p.session.app().phase(), Phase::Shelf));
        self.turn(&[RawEvent::Up(Btn::Menu)], FRAME_MS);
        self.nothing_to_draw();
    }

    fn nothing_to_draw(&self) {
        assert!(!self.session.has_core(), "a core is kept");
        assert!(self.session.frame().is_none());
        assert!(!self.session.app().game_ready());
        assert!(!self.session.game_visible());
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

#[test]
fn a_second_game_never_starts_on_the_first_ones_picture_on_any_console() {
    let mut seen = 0;
    for platform in on_a_core() {
        let mut p = Play::card(&[(platform, "Aaa"), (platform, "Bbb")]);
        p.play(platform, "Aaa");
        p.eject();
        p.play(platform, "Bbb");
        seen += 1;
    }
    assert_eq!(seen, Platform::ALL.len() - 1);
}

#[test]
fn a_picture_does_not_cross_from_one_family_to_another() {
    let mut p = Play::card(&[
        (Platform::Gba, "Aaa"),
        (Platform::Gba, "Ccc"),
        (Platform::Snes, "Bbb"),
    ]);
    p.play(Platform::Gba, "Aaa");
    assert!(!p.session.app().wants_hires());
    p.eject();
    p.play(Platform::Snes, "Bbb");
    assert!(p.session.app().wants_hires());
    p.eject();
    p.play(Platform::Gba, "Ccc");
    assert!(!p.session.app().wants_hires());
}

/// PPSSPP and the ports draw for themselves: slot opens no core and has no picture for them.
#[test]
fn a_game_played_outside_slot_leaves_it_nothing_to_draw() {
    for platform in [Platform::Psp, Platform::Port] {
        let mut p = Play::card(&[(Platform::Gba, "Aaa"), (platform, "Bbb")]);
        put(p.root.path(), "System/PPSSPP/PPSSPPSDL");
        put(p.root.path(), "System/external/psp.sh");
        // The pads as BaseOS lists them: a port is not started without.
        put(p.run.path(), "udev/baseos-udevd.lock");
        let pad = p.run.path().join("udev/data/c13:65");
        std::fs::create_dir_all(pad.parent().unwrap()).unwrap();
        std::fs::write(pad, "I:1\nE:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\n").unwrap();
        p.play(Platform::Gba, "Aaa");
        p.eject();
        p.select(platform, "Bbb");
        let launches = p.session.launches();
        p.tap(Btn::A);
        assert!(p.session.app().hands_over(), "{platform:?}");
        p.nothing_to_draw();
        let mut frames = 0;
        while !p.session.app().relaunching() {
            p.step();
            assert!(!p.session.has_core(), "{platform:?}: a core opened");
            assert!(p.session.frame().is_none() && !p.session.app().game_ready());
            frames += 1;
            assert!(frames < FRAMES, "{platform:?} never left");
        }
        assert!(p.run.path().join("slot-external").is_file());
        assert_eq!(p.session.launches(), launches, "{platform:?}");
    }
}
