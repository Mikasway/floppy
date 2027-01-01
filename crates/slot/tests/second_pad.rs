//! Two players on one console: its own buttons and a gamepad plugged into it.
mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::app::{App, Phase};
use slot::audio::{Ring, StubSink};
use slot::emu::{CoreState, EmuHandle, Speed};
use slot::link_net::TcpLink;
use slot::persist::Snapshot;
use slot::preempt::Preempt;
use slot::second_pad::{takes, Pads};
use slot::session::Session;
use slot_input::{Action, Btn, RawEvent};
use slot_retro::{AvInfo, ButtonMask, CoreError, MockCore, RetroCore};
use slot_store::{write_slot_state, Core, Platform, SlotState};
use slot_ui::{QuickRow, QuickValue};

const A: ButtonMask = ButtonMask(ButtonMask::A);
const B: ButtonMask = ButtonMask(ButtonMask::B);
const START: ButtonMask = ButtonMask(ButtonMask::START);

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "never {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

type Log = Arc<Mutex<Vec<(u16, u16)>>>;

/// A machine whose state is all that both players pressed, and that notes each frame.
struct Both {
    mock: MockCore,
    print: u64,
    second: ButtonMask,
    log: Log,
}

impl Both {
    fn new() -> (Both, Log) {
        let log = Log::default();
        (Both { mock: MockCore::new(), print: 1, second: ButtonMask(0), log: log.clone() }, log)
    }
}

impl RetroCore for Both {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.mock.load(rom)
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.run_frame_linked(input, self.second);
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.log.lock().unwrap().push((p1.0, p2.0));
        self.print = self.print.wrapping_mul(1_000_003) ^ (u64::from(p1.0) << 16 | u64::from(p2.0));
        self.mock.run_frame(p1);
    }
    fn set_second_pad(&mut self, pad: Option<ButtonMask>) {
        self.second = pad.unwrap_or_default();
    }
    fn takes_xy(&self) -> bool {
        true
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.mock.video_xrgb8888()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.mock.take_audio()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(self.print.to_le_bytes().to_vec())
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.print = u64::from_le_bytes(data.try_into().map_err(|_| CoreError::State("size".into()))?);
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn av_info(&self) -> AvInfo {
        self.mock.av_info()
    }
}

fn spawn() -> (EmuHandle, Log) {
    let (core, log) = Both::new();
    let emu = EmuHandle::spawn(Box::new(core), "game".into(), Arc::new(Ring::new(4096)), None, None);
    until("ready", || emu.state() == CoreState::Ready);
    (emu, log)
}

/// The next `n` frames.
fn next(log: &Log, n: usize) -> Vec<(u16, u16)> {
    let from = log.lock().unwrap().len();
    until("that far", || log.lock().unwrap().len() >= from + n);
    log.lock().unwrap()[from..from + n].to_vec()
}

#[test]
fn a_frame_played_again_has_what_both_players_press() {
    let play = |frames: &[Pads], ahead: usize| {
        let (mut core, _) = Both::new();
        let mut window = Preempt::default();
        window.set_frames(ahead);
        for (at, pads) in frames.iter().enumerate() {
            window.before_frame(&mut core, *pads, at as u32);
            pads.run(&mut core, at as u32);
        }
        core.print
    };
    let held = |second: ButtonMask| Pads { first: A, second: Some(second) };
    let late = [held(ButtonMask(0)), held(ButtonMask(0)), held(ButtonMask(0)), held(ButtonMask(0)), held(B)];
    let early = [held(ButtonMask(0)), held(ButtonMask(0)), held(B), held(B), held(B)];
    assert_eq!(play(&late, 2), play(&early, 0), "player 2 answered two frames late");
    assert_ne!(play(&late, 0), play(&early, 0), "this proves nothing");
}

#[test]
fn both_players_reach_the_game_and_a_pad_pulled_out_presses_nothing() {
    let (emu, log) = spawn();
    emu.set_input(A);
    emu.set_speed(Speed::Normal);
    assert_eq!(next(&log, 3)[2], (A.0, 0), "no pad");
    emu.set_second_pad(Some(B));
    assert_eq!(next(&log, 3)[2], (A.0, B.0));
    emu.set_second_pad(None);
    assert_eq!(next(&log, 3)[2], (A.0, 0));
}

#[test]
fn going_back_in_time_presses_nothing_for_either_player() {
    let (emu, log) = spawn();
    emu.set_input(A);
    emu.set_second_pad(Some(B));
    emu.set_speed(Speed::Normal);
    until("something to go back to", || log.lock().unwrap().len() > 60);
    emu.set_rewinding(true);
    assert_eq!(next(&log, 8)[3..], [(0, 0); 5]);
    emu.set_rewinding(false);
    assert_eq!(next(&log, 5)[4], (A.0, B.0), "the game goes on with both");
}

#[test]
fn a_pad_has_no_part_in_a_link_between_two_consoles() {
    let port = common::free_port();
    let host = std::thread::spawn(move || TcpLink::host("127.0.0.1", port).unwrap());
    let cancel = slot::link_net::Cancel::new();
    let join = TcpLink::join_until("127.0.0.1", port, Duration::from_secs(30), &cancel).unwrap();
    let ((one, log), (two, _)) = (spawn(), spawn());
    one.begin_shared(0, Box::new(host.join().unwrap()));
    two.begin_shared(1, Box::new(join));
    one.set_input(A);
    one.set_second_pad(Some(START));
    two.set_input(B);
    for side in [&one, &two] {
        side.set_speed(Speed::Normal);
    }
    until("linked", || one.linked_frames() > 60);
    let log = log.lock().unwrap();
    assert!(log.contains(&(A.0, B.0)));
    assert!(log.iter().all(|(_, second)| second & START.0 == 0), "the pad pressed for the other console");
}

fn put(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn card(rom: &str, platform: Platform) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), rom, &[1; 0x8000]);
    put(d.path(), "BIOS/neogeo.zip", &[1; 0x200]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let state = SlotState {
        clock_set: true,
        language_picked: true,
        cart: Some("Slug".into()),
        cart_platform: Some(platform),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    d
}

fn nes() -> (App, tempfile::TempDir) {
    let d = card("Games/NES/Slug.nes", Platform::Nes);
    let mut a = App::boot(d.path());
    a.set_snapshot(common::StubSnapshot::boxed());
    a.on_core_ready();
    a.set_core(Core::Fceumm);
    a.set_platform(Platform::Nes);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    (a, d)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn to_player_one(a: &mut App) {
    a.apply(Action::QuickMenu);
    common::reach(a, QuickRow::More, |a| a.in_game_menu(), |a| press(a, Btn::Down));
    press(a, Btn::A);
    common::reach(a, QuickRow::PlayerOne, |a| a.in_game_menu(), |a| press(a, Btn::Down));
}

#[test]
fn the_menu_swaps_the_players_only_while_a_pad_is_there() {
    let (mut a, _d) = nes();
    let offered = |a: &App| !a.in_game_hidden().contains(&QuickRow::PlayerOne);
    assert!(!offered(&a), "no pad, no row");
    a.set_second_pad(true);
    assert!(offered(&a) && !a.pad_is_first());
    to_player_one(&mut a);
    assert_eq!(a.quick_value(QuickRow::PlayerOne), Some(QuickValue::ControlConsole));
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::PlayerOne), Some(QuickValue::Controller));
    assert!(a.pad_is_first());
    // Pulled out under the cursor: the console plays again, and the cursor steps off the row.
    a.set_second_pad(false);
    a.update(1.0 / 60.0);
    assert!(!a.pad_is_first() && !offered(&a));
    assert!(a.in_game_menu().is_some_and(|row| row != QuickRow::PlayerOne));
    a.set_second_pad(true);
    assert!(a.pad_is_first(), "a loose cable undid the choice");
    a.begin_link(0);
    assert!(!a.pad_is_first() && !offered(&a), "a pad in a link");
    a.end_link();
    a.core_closed();
    assert!(!a.pad_is_first(), "the choice outlived its game");
}

#[test]
fn only_home_consoles_with_a_second_port_take_a_pad() {
    for (core, platform) in [
        (Core::Fceumm, Platform::Nes),
        (Core::Nestopia, Platform::Nes),
        (Core::Snes9x, Platform::Snes),
        (Core::Snes9x2005, Platform::Snes),
        (Core::GenesisPlusGx, Platform::Md),
        (Core::GenesisPlusGx, Platform::Sms),
        (Core::Geolith, Platform::NeoGeo),
        (Core::Pcsx, Platform::Ps1),
        (Core::Tic80, Platform::Tic80),
    ] {
        assert!(takes(core, platform), "{platform:?}");
    }
    for (core, platform) in [
        (Core::GenesisPlusGx, Platform::Gg),
        (Core::Mgba, Platform::Gba),
        (Core::Gambatte, Platform::Gb),
        (Core::Nodosumi, Platform::Dc),
        (Core::Ppsspp, Platform::Psp),
    ] {
        assert!(!takes(core, platform), "{platform:?}");
    }
}

/// The whole way on a real core file, whose save keeps what each port pressed.
#[test]
fn a_pad_plugged_in_during_a_game_plays_the_second_port_then_the_first() {
    let _alone = common::core_lock();
    plays_both_ports("Games/NES/Slug.nes", Platform::Nes, Core::Fceumm);
    // Its core is behind the one that keeps its saves off the card.
    plays_both_ports("Games/NEOGEO/Slug.neo", Platform::NeoGeo, Core::Geolith);
}

fn plays_both_ports(rom: &str, platform: Platform, core: Core) {
    let d = card(rom, platform);
    let core = format!("System/{}", slot::core::dylib_name(core));
    put(d.path(), &core, &std::fs::read(common::duo_core("pad")).unwrap());
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    let mut now = 0;
    let mut step = |s: &mut Session, events: &[RawEvent]| {
        now += 16;
        s.feed(events.iter().copied(), now);
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    };
    let ports = |s: &Session| -> (u8, u8) {
        let save = s.emu().and_then(|e| e.snapshot().save_ram()).unwrap();
        (save[0], save[1])
    };
    until("in play", || {
        step(&mut s, &[]);
        matches!(s.app().phase(), Phase::Playing { .. })
            && s.emu().map(EmuHandle::state) == Some(CoreState::Ready)
    });
    assert_eq!(ports(&s), (0, 0));

    // L is no button of a NES: it goes no further.
    s.set_second_pad(Some(ButtonMask(ButtonMask::START | ButtonMask::L)));
    until("the second port pressed", || {
        step(&mut s, &[]);
        ports(&s) == (0, START.0 as u8)
    });

    s.set_second_pad(Some(ButtonMask::default()));
    s.app_mut().set_second_pad(true);
    to_player_one(s.app_mut());
    press(s.app_mut(), Btn::Right);
    s.app_mut().apply(Action::QuickMenu);
    s.set_second_pad(Some(ButtonMask(ButtonMask::UP)));
    step(&mut s, &[RawEvent::Down(Btn::B)]);
    let swapped = (ButtonMask::UP as u8, (START.0 | ButtonMask::B) as u8);
    until("swapped", || {
        step(&mut s, &[]);
        ports(&s) == swapped
    });

    // Pulled out: the console is player 1 again.
    s.set_second_pad(None);
    until("the console first", || {
        step(&mut s, &[]);
        ports(&s).0 == (ButtonMask::UP | ButtonMask::B) as u8
    });
    assert_eq!(s.pad_sent(), ButtonMask::B);
}

#[test]
fn on_a_tv_the_gamepad_is_player_one_until_the_menu_says_otherwise() {
    let (mut a, _d) = nes();
    a.set_second_pad(true);
    a.set_tv(true);
    a.set_tv_pad(true);
    assert!(a.pad_is_first());
    to_player_one(&mut a);
    assert_eq!(a.quick_value(QuickRow::PlayerOne), Some(QuickValue::Controller));
    press(&mut a, Btn::Right);
    assert!(!a.pad_is_first());
    press(&mut a, Btn::Right);
    // Back on the console, which is player 1 again. A phone never was on the TV.
    a.set_tv(false);
    a.set_tv_pad(false);
    assert!(a.second_pad_plays() && !a.pad_is_first());
}

/// One session on the shelf of two games, and what the gamepad does to it.
#[test]
fn on_a_tv_the_gamepad_goes_through_the_shelf_too() {
    let d = common::tmp_root_with_carts(&["Emerald", "Wario"]);
    common::clocked(d.path());
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    let mut now = 0;
    // A press is short: held, it would go round the two games and back.
    let mut step = |s: &mut Session, pad: Option<ButtonMask>| {
        for _ in 0..if pad.is_some_and(|p| p.0 != 0) { 2 } else { 60 } {
            now += 16;
            s.set_second_pad(pad);
            s.feed([], now);
            s.update(1.0 / 60.0);
        }
    };
    let at = |s: &Session| s.app().selected_stem().map(str::to_string);
    step(&mut s, Some(ButtonMask::default()));
    assert!(matches!(s.app().phase(), Phase::Shelf), "{:?}", s.app().phase());
    let first = at(&s);
    step(&mut s, Some(ButtonMask(ButtonMask::RIGHT)));
    step(&mut s, Some(ButtonMask::default()));
    assert_eq!(at(&s), first, "off a TV the gamepad only plays");
    s.app_mut().set_tv(true);
    step(&mut s, Some(ButtonMask(ButtonMask::RIGHT)));
    step(&mut s, None);
    assert_ne!(at(&s), first);
}

/// A real core file whose save keeps what each port pressed.
#[test]
fn on_a_tv_each_plays_its_own_port_and_neither_the_others() {
    let _alone = common::core_lock();
    let d = card("Games/NES/Slug.nes", Platform::Nes);
    let core = format!("System/{}", slot::core::dylib_name(Core::Fceumm));
    put(d.path(), &core, &std::fs::read(common::duo_core("pad")).unwrap());
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    s.app_mut().set_tv(true);
    let mut now = 0;
    let mut step = |s: &mut Session, pad: ButtonMask, events: &[RawEvent]| {
        now += 16;
        s.set_second_pad(Some(pad));
        s.feed(events.iter().copied(), now);
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    };
    let ports = |s: &Session| -> (u8, u8) {
        let save = s.emu().and_then(|e| e.snapshot().save_ram()).unwrap();
        (save[0], save[1])
    };
    let none = ButtonMask::default();
    until("in play", || {
        step(&mut s, none, &[]);
        matches!(s.app().phase(), Phase::Playing { .. })
            && s.emu().map(EmuHandle::state) == Some(CoreState::Ready)
    });
    step(&mut s, none, &[RawEvent::Down(Btn::B)]);
    until("the gamepad on the first port, the console on the second", || {
        step(&mut s, ButtonMask(ButtonMask::START), &[]);
        ports(&s) == (START.0 as u8, B.0 as u8)
    });
    // Its middle button opens the menu, where the gamepad is the console's buttons.
    step(&mut s, ButtonMask(slot::second_pad::GUIDE), &[]);
    until("the menu", || {
        step(&mut s, none, &[]);
        s.app().in_game_menu().is_some()
    });
}
