//! Achievements evaluated in the core's own memory (PlayStation).
use super::made_disc::HASH;
use super::*;
use crate::direct::{Live, Order};
use std::sync::atomic::AtomicBool as Flag;

const RAM: usize = 0x20_0000;

/// One frame of `ram`, and the achievements it earned.
fn earned(runtime: &mut runtime::Runtime, ram: &[u8]) -> Vec<u32> {
    runtime.frame_direct(&[(0, ram)]).to_vec()
}

fn runtime(definitions: &[(u32, &str)]) -> runtime::Runtime {
    let mut runtime = runtime::Runtime::new().unwrap();
    for (id, definition) in definitions {
        assert!(runtime.activate(*id, definition), "{definition}");
    }
    runtime
}

fn point(ram: &mut [u8], at: usize, to: u32) {
    ram[at..at + 4].copy_from_slice(&to.to_le_bytes());
}

#[test]
fn a_pointer_is_followed_in_the_frame_it_moves() {
    let mut runtime = runtime(&[(1, "I:0xX001000_0xH000004=5")]);
    let mut ram = vec![0; RAM];
    point(&mut ram, 0x1000, 0x2000);
    ram[0x1f_0004] = 5;
    assert!(earned(&mut runtime, &ram).is_empty());
    point(&mut ram, 0x1000, 0x1f_0000);
    assert_eq!(earned(&mut runtime, &ram), [1]);
}

#[test]
fn a_pointer_out_of_memory_earns_nothing_and_holds_back_only_its_own() {
    let mut runtime = runtime(&[
        // True on a zero that no memory gave.
        (1, "I:0xX001000_0xH000004=0"),
        // Two hits of the same, that must not add up out of memory.
        (2, "I:0xX001000_0xH000004=0.2."),
        // What the last value read must be, not a zero from nowhere.
        (3, "I:0xX001000_d0xH000004=0_I:0xX001000_0xH000004=7"),
        // Sums made of such a value.
        (4, "A:0xH000010_I:0xX001000_0xH000004=1"),
        (5, "0xH000010=1.3."),
        // The same as 3, counted, and waiting for one thing more.
        (
            6,
            "I:0xX001000_d0xH000004=0.1._I:0xX001000_0xH000004=7.1._0xH000011=1_R:0xH000012=1",
        ),
    ]);
    let mut ram = vec![0; RAM];
    point(&mut ram, 0x1000, 0x2000);
    ram[0x2004] = 9;
    // Before its first frame a value is 0 to rcheevos: 6 does not count from there.
    ram[0x12] = 1;
    assert!(earned(&mut runtime, &ram).is_empty());
    assert!(earned(&mut runtime, &ram).is_empty());
    ram[0x12] = 0;
    ram[0x10] = 1;
    // As the PlayStation writes it, just past the 2 MB, and far away.
    for to in [0x8000_2000, 0x1f_ffff, 0xfff0_0000] {
        point(&mut ram, 0x1000, to);
        let got = earned(&mut runtime, &ram);
        assert!(got.iter().all(|id| *id == 5), "{to:#x}: {got:?}");
        assert_eq!(
            got.is_empty(),
            to != 0xfff0_0000,
            "the others go on: {to:#x}"
        );
    }
    point(&mut ram, 0x1000, 0x2000);
    ram[0x2004] = 7;
    for n in 0..3 {
        ram[0x11] = n / 2;
        assert!(
            earned(&mut runtime, &ram).is_empty(),
            "a zero from nowhere was kept"
        );
    }
    // Back in memory, it earns as before.
    ram[0x2004] = 0;
    let mut back = earned(&mut runtime, &ram);
    back.sort();
    assert_eq!(back, [1, 4]);
}

/// The frames without memory are not seen: what was counted before them goes on after them.
#[test]
fn a_pointer_lost_for_a_moment_costs_nothing() {
    let mut runtime = runtime(&[
        (1, "I:0xX001000_0xH000004=100"),
        (2, "I:0xX001000_0xH000004=1.3."),
    ]);
    let mut ram = vec![0; RAM];
    let mut frame = |to: u32, value: u8| {
        point(&mut ram, 0x1000, to);
        ram[0x2004] = value;
        earned(&mut runtime, &ram)
    };
    for (to, value) in [(0x2000, 5), (0x2000, 1), (0x2000, 1), (0xfff0_0000, 1)] {
        assert!(frame(to, value).is_empty());
    }
    assert_eq!(frame(0x2000, 100), [1], "true from the first frame back");
    assert_eq!(frame(0x2000, 1), [2], "two hits before, one after");
}

/// A reset seen in the frame a pointer is lost is not undone with that frame.
#[test]
fn a_reset_read_in_memory_counts_while_a_pointer_is_lost() {
    let hits = "I:0xX001000_0xH000004=1.3.";
    let mut runtime = runtime(&[
        (1, &format!("{hits}_R:0xH000020=1")),
        (2, &format!("Z:0xH000020=1_{hits}")),
        // The count is in a group left aside, the reset in the main one.
        (3, &format!("R:0xH000020=1S{hits}S0xH000021=1")),
        // The first hit of two does not reset, nor does a reset the pointer decides.
        (4, &format!("{hits}_R:0xH000020=1.2.")),
        (5, &format!("Z:0xH000020=1.2._{hits}")),
        (6, &format!("{hits}_N:0xH000020=1_R:0xH000021=1")),
        (7, &format!("{hits}_I:0xX001000_R:0xH000005=0")),
    ]);
    let mut ram = vec![0; RAM];
    let mut frame = |to: u32, dead: u8| {
        point(&mut ram, 0x1000, to);
        (ram[0x2004], ram[0x2005], ram[0x20]) = (1, 1, dead);
        let mut ids = earned(&mut runtime, &ram);
        ids.sort();
        ids
    };
    assert!(frame(0x2000, 0).is_empty());
    assert!(frame(0x2000, 0).is_empty());
    assert!(frame(0xfff0_0000, 1).is_empty());
    assert_eq!(frame(0x2000, 0), [4, 5, 6, 7]);
    assert!(frame(0x2000, 0).is_empty());
    assert_eq!(frame(0x2000, 0), [1, 2, 3]);
}

#[test]
fn an_unreadable_group_stops_only_itself_unless_it_could_reset() {
    let other = "0xH000020=1S0xH000021=1.2.S";
    let mut runtime = runtime(&[
        (1, &format!("{other}I:0xX001000_0xH000004=0")),
        (2, &format!("{other}I:0xX001000_R:0xH000004=1")),
        // Paused, it is not looked at.
        (
            3,
            &format!("{other}P:0xH000020=1_I:0xX001000_R:0xH000004=1"),
        ),
        (4, "0xH000020=1SI:0xX001000_0xH000004=0"),
    ]);
    let mut ram = vec![0; RAM];
    point(&mut ram, 0x1000, 0xfff0_0000);
    assert!(earned(&mut runtime, &ram).is_empty());
    ram[0x20] = 1;
    assert!(earned(&mut runtime, &ram).is_empty());
    ram[0x21] = 1;
    assert!(earned(&mut runtime, &ram).is_empty());
    let mut got = earned(&mut runtime, &ram);
    got.sort();
    assert_eq!(got, [1, 3]);
}

#[test]
fn an_address_out_of_memory_never_earns() {
    let mut runtime = runtime(&[
        (1, "0xH200000=0"),
        (2, "0xX1ffffe=0"),
        (3, "I:0xX200000_0xH000000=0"),
        (4, "0xH000000=1"),
    ]);
    let mut ram = vec![0; RAM];
    for _ in 0..3 {
        assert!(earned(&mut runtime, &ram).is_empty());
    }
    ram[0] = 1;
    assert_eq!(earned(&mut runtime, &ram), [4]);
    // The scratchpad follows the RAM when the core gives it.
    let mut runtime = self::runtime(&[(1, "0xH200010=3")]);
    let mut pad = vec![0; 0x400];
    let at = RAM as u32;
    assert!(runtime.frame_direct(&[(0, &ram), (at, &pad)]).is_empty());
    pad[0x10] = 3;
    assert_eq!(runtime.frame_direct(&[(0, &ram), (at, &pad)]), [1]);
}

fn told(from: &mpsc::Receiver<Control>) -> (Vec<u32>, usize) {
    let (mut ids, mut blind) = (Vec::new(), 0);
    for control in from.try_iter() {
        match control {
            Control::Earned {
                ids: more,
                generation: 1,
                ..
            } => ids.extend(more),
            Control::Blind(1) => blind += 1,
            _ => {}
        }
    }
    (ids, blind)
}

#[test]
fn a_lost_memory_or_a_loaded_state_starts_the_counts_again() {
    let (tell, from) = mpsc::channel();
    let (orders, mut live) = Live::new(1);
    let hits = "0xH000000=1.3.";
    assert!(orders
        .send(Order::Follow(Box::new(runtime(&[(7, hits), (8, hits)]))))
        .is_ok());
    let (idle, on) = (vec![0; RAM], vec![1; RAM]);
    let mut frame = |ram: &[u8], timeline| live.frame(&[(0, ram)], timeline, &tell);
    frame(&idle, 0);
    frame(&on, 0);
    frame(&on, 0);
    frame(&on, 1);
    frame(&on, 1);
    frame(&[], 1);
    frame(&[], 1);
    frame(&idle, 1);
    frame(&on, 1);
    frame(&on, 1);
    assert_eq!(told(&from), (vec![], 1), "said once, and nothing earned");
    // One the server says is unlocked is let go, and a new one joins without a reset.
    orders.send(Order::Forget(vec![8])).ok();
    orders
        .send(Order::Follow(Box::new(runtime(&[(9, "0xH000001=2")]))))
        .ok();
    frame(&on, 1);
    assert_eq!(told(&from), (vec![7], 0));
    let mut two = on.clone();
    two[1] = 2;
    for _ in 0..3 {
        frame(&two, 1);
    }
    assert_eq!(told(&from), (vec![9], 0), "once");
}

/// A PlayStation core whose RAM the buttons write, and whose disc can be changed.
struct Ps1 {
    ram: Vec<u8>,
    disc: u32,
    memory: Arc<Flag>,
}

impl RetroCore for Ps1 {
    fn load(&mut self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.ram[0x1f_fff0] = u8::from(input.0 != 0);
    }
    fn discs(&self) -> Option<(u32, u32)> {
        Some((self.disc, 2))
    }
    fn set_disc(&mut self, at: u32) -> bool {
        self.disc = at;
        true
    }
    fn video_xrgb8888(&self) -> &[u8] {
        &[]
    }
    fn take_audio(&mut self) -> Vec<i16> {
        vec![]
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(vec![])
    }
    fn unserialize(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn av_info(&self) -> AvInfo {
        AvInfo {
            fps: 60.0,
            sample_rate: 44100.0,
        }
    }
    fn achievement_regions(&self, console: u32) -> [(u32, &[u8]); 2] {
        assert_eq!(console, 12);
        let there = self.memory.load(Ordering::Relaxed);
        [(0, if there { &self.ram } else { &[] }), (RAM as u32, &[])]
    }
}

#[test]
fn a_playstation_game_earns_once_across_a_disc_change_and_shows_like_any_other() {
    let root = configured();
    let games = root.path().join("Games/PS1");
    std::fs::create_dir_all(&games).unwrap();
    let list = games.join("Made.m3u");
    std::fs::write(&list, "Made (Disc 1).chd\nMade (Disc 2).chd\n").unwrap();
    let chd = include_bytes!("fixtures/made.chd");
    std::fs::write(games.join("Made (Disc 1).chd"), chd).unwrap();
    let store = Store::open(root.path(), "Player").unwrap();
    let auth = Auth {
        username: "Player".into(),
        token: "fixture-token".into(),
    };
    storage::write(&store.dir.join("auth.json"), &auth).unwrap();
    let mut game = game();
    game.console = 12;
    game.presence = "Display:\nHeld @Number(0xH1ffff0)\n".into();
    // Three frames held, the disc changed between them; measured, so its count is shown.
    game.achievements = vec![achievement("M:0xH1ffff0=1.3.")];
    let cached = (game, std::collections::BTreeSet::<u32>::new());
    storage::write(&store.dir.join(format!("{HASH}.json")), &cached).unwrap();

    let service = started(root.path().into(), Offline);
    let core = Ps1 {
        ram: vec![0; RAM],
        disc: 0,
        memory: Arc::new(Flag::new(true)),
    };
    let mut core = service.wrap(Box::new(core), 12, Some(list.clone()));
    core.load(&list).unwrap();
    let mut said = Vec::new();
    wait_for(|| {
        said.extend(service.take_notice());
        said.iter()
            .any(|n| n.detail.contains("0 of 1 achievements"))
    });
    let mut run = |buttons| {
        core.run_frame(ButtonMask(buttons));
        std::thread::sleep(Duration::from_millis(110));
    };
    run(0);
    run(0);
    run(1);
    let mut shown = None;
    wait_for(|| {
        shown = service.take_indicators().or(shown.take());
        shown.as_ref().is_some_and(|s| s.progress.is_some())
    });
    assert_eq!(shown.unwrap().progress.unwrap().text, "1/3");
    run(1);
    assert!(core.set_disc(1));
    assert_eq!(core.discs(), Some((1, 2)));
    for _ in 0..4 {
        core.run_frame(ButtonMask(1));
    }
    // Ejected at once: what was earned is recorded before the game ends.
    drop(core);
    let mut kinds = Vec::new();
    wait_for(|| {
        kinds.extend(service.take_notice().map(|n| n.kind));
        kinds.contains(&NoticeKind::Completed)
    });
    std::thread::sleep(Duration::from_millis(50));
    kinds.extend(std::iter::from_fn(|| service.take_notice()).map(|n| n.kind));
    assert_eq!(
        kinds.iter().filter(|k| **k == NoticeKind::Earned).count(),
        1
    );
    let saved = Store::open(root.path(), "Player").unwrap();
    assert_eq!(saved.unlocks[&7].hash, HASH);
    let sheet = service.sheet(&list).unwrap();
    assert_eq!(
        sheet.progress(),
        Progress {
            unlocked: 1,
            total: 1
        }
    );
}

/// What a frame costs the emulator's thread: `cargo test --release -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, not a check"]
fn the_cost_of_a_frame() {
    let mut runtime = runtime::Runtime::new().unwrap();
    // 200 achievements of 20 conditions, half of them through pointers.
    for id in 0..200u32 {
        let conditions: Vec<String> = (0..20u32)
            .map(|n| {
                let at = 0x1_0000 + id * 512 + n * 8;
                match n % 2 {
                    0 => format!("0xH{at:06x}=255"),
                    _ => format!("I:0xX{at:06x}_0xH000{n:03x}!=d0xX{at:06x}"),
                }
            })
            .collect();
        assert!(runtime.activate(id + 1, &conditions.join("_")));
    }
    let ram = vec![0u8; RAM];
    let mut times: Vec<Duration> = (0..2000)
        .map(|_| {
            let start = Instant::now();
            runtime.frame_direct(&[(0, &ram)]);
            start.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "median {:?}, 99% {:?}, worst {:?}",
        times[1000], times[1980], times[1999]
    );
}
