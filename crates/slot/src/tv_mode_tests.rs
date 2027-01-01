use super::*;
use slot_gfx::tv::Window;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard};

const SP: (u32, u32) = (720, 480);

/// The sound's route is the process's: one test at a time.
static ALONE: Mutex<()> = Mutex::new(());

/// A console with its cable, kept when slot starts again.
#[derive(Clone, Default)]
struct Fake(Rc<Console>);

#[derive(Default)]
struct Console {
    cable: Cell<bool>,
    tv: Cell<bool>,
    deaf: Cell<bool>,
    lit: Cell<bool>,
    writes: Cell<u32>,
    at: RefCell<Option<Window>>,
}

impl Output for Fake {
    fn plugged(&self) -> bool {
        self.0.cable.get()
    }
    fn on_tv(&self) -> bool {
        self.0.tv.get()
    }
    fn route(&mut self, tv: bool) {
        self.0.writes.set(self.0.writes.get() + 1);
        self.0.lit.set(false);
        self.0.tv.set(tv && !self.0.deaf.get());
    }
    fn place(&mut self, _: (u32, u32), at: Window) -> bool {
        self.0.at.replace(Some(at));
        true
    }
    fn light(&mut self) {
        self.0.lit.set(true);
    }
    fn wait(&mut self, _: Duration) {}
}

struct Bench {
    console: Fake,
    dir: tempfile::TempDir,
    now: Instant,
    _alone: MutexGuard<'static, ()>,
}

impl Bench {
    fn new(cable: bool) -> Bench {
        let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let console = Fake::default();
        console.0.cable.set(cable);
        console.0.lit.set(true);
        Bench { console, dir: tempfile::tempdir().unwrap(), now: Instant::now(), _alone: alone }
    }

    fn start(&self) -> TvMode<Fake> {
        TvMode::start(self.console.clone(), SP, self.dir.path().join(NOTE), || {})
    }

    /// Two looks later.
    fn plug(&mut self, tv: &mut TvMode<Fake>, cable: bool, may_go: bool) -> bool {
        self.console.0.cable.set(cable);
        let mut moved = false;
        for _ in 0..2 {
            self.now += LOOK;
            moved |= tv.poll(self.now, may_go);
        }
        moved
    }

    fn note(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.path().join(NOTE)).ok()
    }

    fn on_the_console(&self) {
        let c = &self.console.0;
        assert!(!c.tv.get() && c.lit.get() && !sound::on(), "the console is black or mute");
        assert_eq!(*c.at.borrow(), Some(Window { x: 0, y: 0, w: 720, h: 480 }));
    }
}

#[test]
fn without_a_cable_nothing_is_ever_written() {
    let mut b = Bench::new(false);
    let mut tv = b.start();
    for _ in 0..20 {
        b.now += LOOK;
        assert!(!tv.poll(b.now, true));
    }
    tv.leave();
    assert!(!tv.on() && !tv.asking() && !sound::on());
    assert_eq!((b.console.0.writes.get(), b.note()), (0, None));
    assert_eq!(*b.console.0.at.borrow(), None);
}

#[test]
fn plugged_in_it_goes_to_the_tv_and_pulled_out_it_comes_back() {
    let mut b = Bench::new(false);
    let mut tv = b.start();
    assert!(b.plug(&mut tv, true, true));
    assert!(tv.on() && tv.asking() && sound::on());
    tv.answer(true);
    assert!(tv.on() && !tv.asking());
    assert!(b.plug(&mut tv, false, false), "a pulled cable waits for nothing");
    b.on_the_console();
    assert_eq!(b.note(), None);
}

#[test]
fn a_bounce_of_the_plug_is_no_cable() {
    let mut b = Bench::new(false);
    let mut tv = b.start();
    for cable in [true, false, true, false] {
        b.console.0.cable.set(cable);
        b.now += LOOK;
        assert!(!tv.poll(b.now, true));
    }
    assert_eq!(b.console.0.writes.get(), 0);
}

#[test]
fn a_tv_nobody_sees_is_left_alone_until_its_cable_moves() {
    let mut b = Bench::new(false);
    let mut tv = b.start();
    b.plug(&mut tv, true, true);
    tv.answer(false);
    b.on_the_console();
    assert!(!b.plug(&mut tv, true, true));
    let tv = b.start();
    assert!(!tv.on() && !tv.asking(), "asked again after a restart");
    let mut tv = b.start();
    assert!(!b.plug(&mut tv, false, true), "the picture was here already");
    assert!(b.plug(&mut tv, true, true) && tv.asking());
}

#[test]
fn a_tv_the_driver_cannot_reach_changes_nothing() {
    let mut b = Bench::new(false);
    b.console.0.deaf.set(true);
    let mut tv = b.start();
    b.plug(&mut tv, true, true);
    assert!(!tv.on() && !tv.asking());
    b.on_the_console();
}

#[test]
fn a_hang_on_a_black_tv_ends_on_the_console() {
    let b = Bench::new(true);
    let tv = b.start();
    assert!(tv.on() && tv.asking());
    // Killed there, and started again.
    drop(tv);
    let tv = b.start();
    assert!(!tv.on() && !tv.asking());
    b.on_the_console();
}

#[test]
fn a_kept_tv_gets_the_picture_again_after_another_program_with_no_question() {
    let b = Bench::new(true);
    let mut tv = b.start();
    tv.answer(true);
    tv.leave();
    b.on_the_console();
    let tv = b.start();
    assert!(tv.on() && !tv.asking() && sound::on());
    drop(tv);
    // The cable went while slot was away.
    b.console.0.cable.set(false);
    b.start();
    b.on_the_console();
}

#[test]
fn a_link_or_a_closed_lid_holds_the_way_to_the_tv_back() {
    let mut b = Bench::new(false);
    let mut tv = b.start();
    assert!(!b.plug(&mut tv, true, false) && !tv.on());
    b.now += LOOK;
    assert!(tv.poll(b.now, true) && tv.on(), "it goes once it may");
}

/// The files of the RG34XX SP, as read on it with no cable.
#[test]
fn the_console_is_read_and_written_as_its_driver_wants() {
    let d = tempfile::tempdir().unwrap();
    let at = |file: &str| d.path().join(file);
    for (file, body) in [
        ("sys/kernel/debug/dispdbg/command", ""),
        ("sys/class/extcon/hdmi/state", "HDMI=0\n"),
        ("sys/class/graphics/fb0/modes", "U:720x480p-59\n"),
        ("sys/class/disp/disp/attr/sys", "screen 0:\n\tlcd output\tbacklight(255)\n"),
        ("dev/disp", ""),
    ] {
        std::fs::create_dir_all(at(file).parent().unwrap()).unwrap();
        std::fs::write(at(file), body).unwrap();
    }
    let mut disp = Disp { sys: at("sys"), dev: at("dev") };
    assert!(disp.switchable() && !disp.plugged() && !disp.on_tv());
    assert_eq!(disp.panel(), Some(SP));
    std::fs::write(at("sys/class/extcon/hdmi/state"), "HDMI=1\n").unwrap();
    std::fs::write(at("sys/class/disp/disp/attr/sys"), "\thdmi output\tmode(10)\n").unwrap();
    assert!(disp.plugged() && disp.on_tv());

    let said = |file: &str| std::fs::read_to_string(at(file)).unwrap();
    let dbg = |file: &str| said(&format!("sys/kernel/debug/dispdbg/{file}"));
    disp.route(true);
    assert_eq!(said("sys/class/graphics/fb0/blank"), "4");
    assert_eq!([dbg("name"), dbg("command"), dbg("start")], ["disp0", "switch", "1"]);
    assert_eq!(dbg("param"), "4 10 0 0 0x4 0x101 0 0 0 8");
    disp.route(false);
    assert_eq!(dbg("param"), "1 0");
    disp.light();
    assert_eq!(said("sys/class/graphics/fb0/blank"), "0");
    std::fs::remove_file(at("dev/disp")).unwrap();
    assert!(!disp.switchable());
}
