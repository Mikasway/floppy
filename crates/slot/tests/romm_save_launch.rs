//! A game that starts while a save is being put on the card reads it whole.

mod common;

use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use slot::app::Phase;
use slot::session::Session;
use slot_input::{Btn, Millis, RawEvent};
use slot_store::{write_slot_state, SlotState};

struct Console(Session, Millis);

impl Console {
    fn boot(root: &Path) -> Console {
        let state = SlotState {
            clock_set: true,
            ..SlotState::default()
        };
        write_slot_state(root, &state).unwrap();
        Console(Session::boot(root.to_path_buf()), 0)
    }

    fn step(&mut self, events: Option<RawEvent>) {
        self.1 += 16;
        self.0.feed(events, self.1);
        self.0.update(1.0 / 60.0);
    }

    /// Whether the game's core came within `wait`.
    fn starts(&mut self, wait: Duration) -> bool {
        let began = Instant::now();
        while began.elapsed() < wait && self.0.emu().is_none() {
            self.step(None);
            std::thread::sleep(Duration::from_millis(2));
        }
        self.0.emu().is_some()
    }
}

#[test]
fn a_game_waits_for_the_save_being_written() {
    let d = common::tmp_root_with_real_carts(&["Emerald"]);
    let mut c = Console::boot(d.path());
    assert!(
        matches!(c.0.app().phase(), Phase::Shelf),
        "{:?}",
        c.0.app().phase()
    );

    let (held, is_held) = channel();
    let (let_go, may_go) = channel::<()>();
    let writer = std::thread::spawn(move || {
        let _one = slot::save_backup::exclusive();
        held.send(()).unwrap();
        // Never past this, were the whole console to wait for it.
        let _ = may_go.recv_timeout(Duration::from_secs(20));
    });
    is_held.recv().unwrap();
    c.step(Some(RawEvent::Down(Btn::A)));
    c.step(Some(RawEvent::Up(Btn::A)));
    assert!(
        !c.starts(Duration::from_secs(4)),
        "it read its save meanwhile"
    );
    assert!(matches!(c.0.app().phase(), Phase::Inserting { .. }));
    let_go.send(()).unwrap();
    writer.join().unwrap();
    assert!(c.starts(Duration::from_secs(20)), "it never started");
}
