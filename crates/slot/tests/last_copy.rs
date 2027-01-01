//! slot does not stop on the only copy of a save or of a quick state: whatever asks for it is put
//! off once and says why, and goes on when asked again. With all of them safe, nothing changes.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use common::{app_booting_at, app_playing_in, connect, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot::held_saves::{Job, Resume};
use slot::held_states::QuickState;
use slot::last_copy::AGAIN_MS;
use slot::save_shelter::Place;
use slot::server::Space;
use slot::update::{Kind, Release, UpdateEvent, UpdateJob, UpdateJobs};
use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn};
use slot_power::{Battery, Charge, LedState, Power};
use slot_store::{format_stamp, write_slot_state, Core, KidMode, Platform, SlotState, StateRing};
use slot_ui::{QuickRow, Toast};
use tempfile::TempDir;

/// Asleep for this long, the console goes off.
const TIMEOUT: Duration = Duration::from_secs(300);

/// `SLOT_RUN` is the whole process's.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

struct Console {
    root: PathBuf,
    read_only: Arc<AtomicBool>,
    percent: Arc<AtomicU8>,
}

impl slot_power::Platform for Console {
    fn set_backlight(&mut self, _step: u8) {}
    fn battery(&self) -> Option<Battery> {
        Some(Battery { percent: self.percent.load(Ordering::Relaxed), charge: self.charge() })
    }
    fn charge(&self) -> Charge {
        Charge::Discharging
    }
    fn set_led(&mut self, _state: LedState) {}
    fn poweroff(&mut self) -> ! {
        panic!("never")
    }
    fn restart(&mut self) -> ! {
        panic!("never")
    }
    fn root(&self) -> &Path {
        &self.root
    }
    fn now(&self) -> i64 {
        CLOCK_IS_SET
    }
    fn set_clock(&mut self, _secs: i64) {}
    fn set_rumble(&mut self, _strength: u16) {}
    fn card_read_only(&self) -> bool {
        self.read_only.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Default)]
struct Updates(Arc<Mutex<(Vec<UpdateJob>, Vec<UpdateEvent>)>>);

impl UpdateJobs for Updates {
    fn ask(&mut self, job: UpdateJob) {
        self.0.lock().unwrap().0.push(job);
    }
    fn take(&mut self) -> Option<UpdateEvent> {
        self.0.lock().unwrap().1.pop()
    }
    fn cancel(&mut self) -> bool {
        true
    }
}

impl Updates {
    fn installs(&self) -> usize {
        let asked = &self.0.lock().unwrap().0;
        asked.iter().filter(|j| matches!(j, UpdateJob::Install(_))).count()
    }
}

/// Everything a player asks that stops slot.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    PowerOff,
    Restart,
    Repair,
    Psp,
    Pc,
    Update(Kind),
}

const ALL: [What; 7] = [
    What::PowerOff,
    What::Restart,
    What::Repair,
    What::Psp,
    What::Pc,
    What::Update(Kind::Slot),
    What::Update(Kind::BaseOs),
];

/// What the card does not take.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Save,
    State,
}

const BOTH: [Held; 2] = [Held::Save, Held::State];

fn full(_: &Path) -> Space {
    Space { total: 64 << 20, free: 0, largest: None }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

struct Rig {
    a: App,
    d: TempDir,
    run: TempDir,
    updates: Updates,
    read_only: Arc<AtomicBool>,
    percent: Arc<AtomicU8>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

impl Rig {
    /// `room`: the console can keep what the card refuses.
    fn new(what: What, room: bool) -> Rig {
        Rig::with(what, room, SlotState::default())
    }

    fn with(what: What, room: bool, state: SlotState) -> Rig {
        let games: &[&str] = if matches!(what, What::Psp | What::Pc) { &[] } else { &["Emerald"] };
        let d = tmp_root_with_carts(games);
        match what {
            What::Psp => put(d.path(), "Games/PSP/Game.iso", &[0; 0x200]),
            What::Pc => put(d.path(), "Games/PORTS/Blobby.port", b"blobbyvolley2\n"),
            _ => {}
        }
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
        put(d.path(), "Config/wifi.conf", b"network={}\n");
        write_slot_state(d.path(), &SlotState { clock_set: true, ..state }).unwrap();
        let (a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        Rig::dressed(a, d, run, room)
    }

    fn dressed(mut a: App, d: TempDir, run: TempDir, room: bool) -> Rig {
        let (read_only, percent) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU8::new(50)));
        let console = Console {
            root: d.path().into(),
            read_only: read_only.clone(),
            percent: percent.clone(),
        };
        a.set_power(Power::new(Box::new(console), TIMEOUT));
        let place = Place::sound(run.path().join("slot-saves"));
        a.open_shelter(&match room {
            true => place,
            false => Place { space: full, ..place },
        });
        let updates = Updates::default();
        a.set_update_jobs(Box::new(updates.clone()));
        a.set_toast_faces((1..=Toast::all().len()).map(TexId::from_raw).collect());
        Rig { a, d, run, updates, read_only, percent }
    }

    fn pass(&mut self, ms: u64) {
        let now = self.a.now();
        self.a.tick_ms(now + ms);
    }

    fn press(&mut self, btn: Btn) {
        self.a.apply(Action::GbaDown(btn));
        self.a.apply(Action::GbaUp(btn));
    }

    /// The save of a game played before, that the card does not take.
    fn refuse_a_save(&mut self) {
        let saves = self.d.path().join("Saves/GBA");
        let _ = std::fs::remove_dir_all(&saves);
        put(self.d.path(), "Saves/GBA", b"");
        let job = Job {
            root: self.d.path().into(),
            platform: Platform::Gba,
            core: Core::Mgba,
            stem: "Ruby".into(),
            sav: Some(vec![7; 32]),
            resume: Resume::Keep,
            verb: "test",
        };
        assert!(!self.a.held_saves().write(job, self.a.card_writes()).ok, "setup: it landed");
    }

    /// A quick state made before, that the card does not take.
    fn refuse_a_state(&mut self) {
        let _ = std::fs::remove_dir_all(self.d.path().join("States"));
        put(self.d.path(), "States", b"");
        let at = format_stamp(CLOCK_IS_SET);
        let state = QuickState::new(self.ring(), "Ruby", vec![5; 32], vec![6; 8], &at);
        let kept = self.a.held_states().write(state, self.a.held_saves(), self.a.card_writes());
        assert!(kept.is_err() && !self.a.held_states().is_empty(), "setup: it landed");
    }

    fn ring(&self) -> StateRing {
        StateRing::new(self.d.path(), Platform::Gba, Core::Mgba, "Ruby")
    }

    fn refuse(&mut self, held: Held) {
        match held {
            Held::Save => self.refuse_a_save(),
            Held::State => self.refuse_a_state(),
        }
        let (saves, states) = (self.a.held_saves(), self.a.held_states());
        assert_eq!(saves.exposed(), held == Held::Save, "setup");
        assert_eq!(states.is_empty(), held == Held::Save, "setup");
    }

    fn mend(&self, held: Held) {
        let closed = match held {
            Held::Save => "Saves/GBA",
            Held::State => "States",
        };
        std::fs::remove_file(self.d.path().join(closed)).unwrap();
    }

    fn landed(&self, held: Held) -> bool {
        match held {
            Held::Save => {
                std::fs::read(self.d.path().join("Saves/GBA/Ruby.sav")).is_ok_and(|b| b == [7; 32])
            }
            Held::State => {
                let read = self.ring().read(&format_stamp(CLOCK_IS_SET));
                read.is_ok_and(|(state, _)| state == [5; 32])
            }
        }
    }

    /// Still nowhere but in memory.
    fn exposed(&self) -> bool {
        self.a.held_saves().exposed() || !self.a.held_states().is_empty()
    }

    fn open_system_row(&mut self, row: QuickRow) {
        self.a.apply(Action::QuickMenu);
        while self.a.quick_menu() != Some(QuickRow::System) {
            self.press(Btn::Down);
        }
        self.press(Btn::A);
        for _ in 0..QuickRow::SYSTEM.len() {
            if self.a.quick_menu() == Some(row) {
                break;
            }
            self.press(Btn::Down);
        }
        assert_eq!(self.a.quick_menu(), Some(row), "setup");
        self.press(Btn::A);
    }

    /// Up to where the player asks.
    fn ready(&mut self, what: What) {
        match what {
            What::Restart => {
                self.open_system_row(QuickRow::About);
                assert!(matches!(self.a.phase(), Phase::About), "setup");
            }
            What::Repair => {
                self.read_only.store(true, Ordering::Relaxed);
                self.pass(3_000);
                assert!(self.a.repair_offered(), "setup");
            }
            What::Update(kind) => {
                connect(&mut self.a);
                self.open_system_row(QuickRow::CheckUpdates);
                let release = Release {
                    kind,
                    running: "1.0.0".into(),
                    version: "99.0.0".into(),
                    url: "https://example.invalid/new.zip".into(),
                    sha256: [0; 32],
                    size: 1,
                    test: false,
                };
                self.event(UpdateEvent::Available(vec![release]));
            }
            _ => {}
        }
    }

    fn event(&mut self, event: UpdateEvent) {
        self.updates.0.lock().unwrap().1.push(event);
        self.pass(1);
    }

    fn ask(&mut self, what: What) {
        match what {
            What::PowerOff => self.a.apply(Action::PowerHold),
            What::Restart => self.a.apply(Action::Restart),
            What::Repair => self.a.apply(Action::RepairCard),
            _ => self.press(Btn::A),
        }
    }

    /// What was let through, up to where slot stops.
    fn finish(&mut self, what: What) {
        match what {
            What::Repair => self.press(Btn::A),
            What::Psp | What::Pc => self.frames(),
            What::Update(_) => {
                assert_eq!(self.updates.installs(), 1, "{what:?}");
                self.event(UpdateEvent::Staged);
                self.frames();
            }
            _ => {}
        }
    }

    fn frames(&mut self) {
        for _ in 0..400 {
            if self.stops() || self.a.update_text().is_some() {
                break;
            }
            self.a.update(0.025);
        }
    }

    fn stops(&self) -> bool {
        self.a.shutting_down() || self.a.relaunching()
    }

    /// Nothing began.
    fn put_off(&self) -> bool {
        let begun = self.stops()
            || self.a.repair_prompt()
            || self.updates.installs() > 0
            || matches!(self.a.phase(), Phase::Inserting { .. });
        !begun && self.a.toast() == Some(Toast::OnlyCopy)
    }

    fn drawn(&self) -> usize {
        let mut out = Vec::new();
        self.a.draw(&mut out);
        let face = TexId::from_raw(Toast::OnlyCopy.index() + 1);
        out.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == face)).count()
    }
}

#[test]
fn what_stops_slot_is_put_off_once_and_goes_on_the_second_time() {
    let _alone = alone();
    for (what, held) in ALL.into_iter().flat_map(|w| BOTH.map(|h| (w, h))) {
        let mut r = Rig::new(what, false);
        r.ready(what);
        r.refuse(held);
        r.ask(what);
        assert!(r.put_off(), "{what:?}, {held:?}: {:?}", r.a.toast());
        r.pass(200);
        assert_eq!(r.drawn(), 1, "{what:?}, {held:?}: not said on its screen, or twice");
        // Too late to be the second time.
        r.pass(AGAIN_MS);
        r.ask(what);
        assert!(r.put_off(), "{what:?}, {held:?}, late: {:?}", r.a.toast());
        r.pass(AGAIN_MS - 100);
        r.ask(what);
        assert_eq!(r.a.toast(), None, "{what:?}, {held:?}");
        r.finish(what);
        assert!(r.stops(), "{what:?}, {held:?}: the player cannot go on: {:?}", r.a.phase());
        assert!(r.exposed(), "setup: it was safe");
    }
}

#[test]
fn a_save_kept_by_the_console_changes_nothing() {
    let _alone = alone();
    for what in ALL {
        let mut r = Rig::new(what, true);
        r.ready(what);
        r.refuse_a_save();
        assert!(!r.a.held_saves().is_empty() && !r.a.held_saves().exposed(), "setup");
        r.ask(what);
        r.finish(what);
        assert!(r.stops() && r.a.toast() != Some(Toast::OnlyCopy), "{what:?}");
    }
}

#[test]
fn with_nothing_in_memory_nothing_waits() {
    let _alone = alone();
    for what in ALL {
        let mut r = Rig::new(what, false);
        r.ready(what);
        assert!(!r.exposed(), "setup");
        r.ask(what);
        assert_ne!(r.a.toast(), Some(Toast::OnlyCopy), "{what:?}");
        r.finish(what);
        assert!(r.stops() && r.a.toast() != Some(Toast::OnlyCopy), "{what:?}");
    }
}

/// The card gets a last try before anything is said.
#[test]
fn a_card_that_works_again_lets_everything_through() {
    let _alone = alone();
    for (what, held) in ALL.into_iter().flat_map(|w| BOTH.map(|h| (w, h))) {
        let mut r = Rig::new(what, false);
        r.ready(what);
        r.refuse(held);
        r.mend(held);
        r.ask(what);
        r.finish(what);
        assert!(r.stops() && r.landed(held), "{what:?}, {held:?}");
        assert_ne!(r.a.toast(), Some(Toast::OnlyCopy), "{what:?}, {held:?}");
    }
}

/// The last try may get a quick state through and not the save: what is said stays the save.
#[test]
fn a_state_that_lands_does_not_hide_why_slot_did_not_stop() {
    let _alone = alone();
    let mut r = Rig::new(What::PowerOff, false);
    r.refuse_a_save();
    r.refuse_a_state();
    r.mend(Held::State);
    r.ask(What::PowerOff);
    assert!(r.a.held_states().is_empty() && r.a.held_saves().exposed(), "setup");
    assert!(r.put_off(), "{:?}", r.a.toast());
    r.pass(200);
    assert_eq!(r.a.toast(), Some(Toast::OnlyCopy), "nothing says that the save is lost next time");
}

/// Nothing is left to lose: that is what is said, not that slot would lose it.
#[test]
fn once_the_state_has_landed_it_is_said_over_why_slot_did_not_stop() {
    let _alone = alone();
    let mut r = Rig::new(What::PowerOff, false);
    r.refuse_a_state();
    r.ask(What::PowerOff);
    assert!(r.put_off(), "{:?}", r.a.toast());
    r.mend(Held::State);
    r.a.held_states().retry(r.a.held_saves(), r.a.card_writes());
    r.pass(200);
    assert!(r.landed(Held::State) && !r.exposed(), "setup");
    assert_eq!(r.a.toast(), Some(Toast::StateSaved));
}

/// The save of the game being played counts, from its last moment.
#[test]
fn the_game_being_played_is_not_lost_to_the_power_button_nor_to_a_repair() {
    let _alone = alone();
    for what in [What::PowerOff, What::Repair] {
        let (d, run) = (tmp_root_with_carts(&["Emerald"]), tempfile::tempdir().unwrap());
        let a = app_playing_in(d.path(), "Emerald");
        let mut r = Rig::dressed(a, d, run, false);
        r.ready(what);
        for dir in ["Saves", "States"] {
            let _ = std::fs::remove_dir_all(r.d.path().join(dir));
            put(r.d.path(), dir, b"");
        }
        assert!(r.a.held_saves().is_empty(), "setup: {what:?}: written before it was asked");
        r.ask(what);
        assert!(r.put_off(), "{what:?}: {:?}", r.a.toast());
        r.ask(what);
        r.finish(what);
        assert!(r.stops(), "{what:?}");
    }
}

/// Nobody looks at a console asleep: it does not go off till the card takes the save.
#[test]
fn asleep_it_sleeps_on_and_goes_off_once_the_card_has_the_save() {
    let _alone = alone();
    for held in BOTH {
        let mut r = Rig::new(What::PowerOff, false);
        r.refuse(held);
        r.a.apply(Action::LidClose);
        let timeout = TIMEOUT.as_millis() as u64;
        for _ in 0..3 {
            r.pass(timeout + 1_000);
            r.a.finish_writes();
            assert!(matches!(r.a.phase(), Phase::Doze { .. }) && !r.stops(), "{:?}", r.a.phase());
            assert_eq!(r.a.toast(), None, "said to nobody");
        }
        r.mend(held);
        for _ in 0..3 {
            r.pass(11_000);
            r.a.finish_writes();
        }
        assert!(r.landed(held) && r.stops());
    }
}

#[test]
fn an_empty_battery_does_not_wait() {
    let _alone = alone();
    for (asleep, held) in [false, true].into_iter().flat_map(|a| BOTH.map(|h| (a, h))) {
        let mut r = Rig::new(What::PowerOff, false);
        r.refuse(held);
        if asleep {
            r.a.apply(Action::LidClose);
        }
        r.percent.store(5, Ordering::Relaxed);
        r.pass(60_000);
        assert!(r.a.powering_off(), "asleep {asleep}, {held:?}");
    }
}

#[test]
fn a_child_is_told_too() {
    let _alone = alone();
    for held in BOTH {
        let state = SlotState { kid_mode: KidMode::OneShelf, ..SlotState::default() };
        let mut r = Rig::with(What::PowerOff, false, state);
        r.refuse(held);
        r.ask(What::PowerOff);
        assert!(r.put_off(), "{:?}", r.a.toast());
        r.ask(What::PowerOff);
        assert!(r.stops());
    }
}

/// Refused on the way in: the game comes back out, and no other core plays it.
#[test]
fn a_save_refused_while_a_game_goes_in_brings_it_back() {
    let _alone = alone();
    for (what, held) in [What::Psp, What::Pc].into_iter().flat_map(|w| BOTH.map(|h| (w, h))) {
        let mut r = Rig::new(what, false);
        r.ask(what);
        assert!(matches!(r.a.phase(), Phase::Inserting { .. }), "setup: {what:?}, {held:?}");
        r.refuse(held);
        for _ in 0..400 {
            r.a.update(0.025);
            assert!(!r.stops() && !matches!(r.a.phase(), Phase::Playing { .. }), "{what:?}, {held:?}");
            if matches!(r.a.phase(), Phase::Shelf) {
                break;
            }
        }
        assert!(r.put_off(), "{what:?}, {held:?}: {:?}", r.a.toast());
        assert!(!r.run.path().join("slot-external").exists(), "{what:?}, {held:?}: handed over");
        // It was said: asked again, it goes.
        r.ask(what);
        r.finish(what);
        assert!(r.stops(), "{what:?}, {held:?}: {:?}", r.a.phase());
    }
}

/// A full card has two reasons to put the game off: one second time answers both.
#[test]
fn a_full_card_does_not_put_a_game_off_twice() {
    let _alone = alone();
    for (what, held) in [What::Psp, What::Pc].into_iter().flat_map(|w| BOTH.map(|h| (w, h))) {
        let mut r = Rig::new(what, false);
        r.a.outside_saves_mut().set_free(|_| Some(0));
        r.refuse(held);
        r.ask(what);
        assert!(r.put_off() && !r.a.launch_notice_shown(), "{what:?}, {held:?}: {:?}", r.a.toast());
        r.ask(what);
        assert!(!r.a.launch_notice_shown(), "{what:?}, {held:?}: put off for the other reason");
        assert_eq!(r.a.toast(), None, "{what:?}, {held:?}: still said once it goes");
        r.finish(what);
        assert!(r.stops(), "{what:?}, {held:?}: {:?}", r.a.phase());
    }
}

/// It is on the card already, and goes in at the next start.
#[test]
fn a_save_refused_during_an_update_keeps_slot_running() {
    let _alone = alone();
    for (kind, held) in [Kind::Slot, Kind::BaseOs].into_iter().flat_map(|k| BOTH.map(|h| (k, h))) {
        let what = What::Update(kind);
        let mut r = Rig::new(what, false);
        r.ready(what);
        r.ask(what);
        assert_eq!(r.updates.installs(), 1, "setup");
        r.refuse(held);
        r.event(UpdateEvent::Staged);
        for _ in 0..400 {
            r.a.update(0.025);
            if r.a.toast() == Some(Toast::OnlyCopy) {
                break;
            }
        }
        assert_eq!(r.a.toast(), Some(Toast::OnlyCopy), "{kind:?}, {held:?}");
        assert!(!r.stops() && !r.a.update_shown(), "{kind:?}, {held:?}: stuck on the update");
    }
}

#[test]
fn a_save_refused_behind_the_question_stops_the_repair() {
    let _alone = alone();
    for held in BOTH {
        let mut r = Rig::new(What::Repair, false);
        r.ready(What::Repair);
        r.ask(What::Repair);
        assert!(r.a.repair_prompt(), "setup");
        r.refuse(held);
        r.press(Btn::A);
        assert!(r.put_off(), "{:?}", r.a.toast());
        r.ask(What::Repair);
        r.finish(What::Repair);
        assert!(r.stops());
    }
}
