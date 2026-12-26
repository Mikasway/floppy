use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use slot_store::{write_slot_state, SlotState};

use crate::card_log::CardWrites;
use crate::held_saves::HeldSaves;

#[derive(Default)]
struct Queue {
    next: Option<(PathBuf, SlotState)>,
    busy: bool,
    closed: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

pub struct StateWriter {
    shared: Shared,
    threaded: bool,
    failing: Arc<CardWrites>,
    card: Arc<HeldSaves>,
}

impl StateWriter {
    /// For a card nothing is known of.
    pub fn spawn() -> Self {
        Self::spawn_for(Arc::default())
    }

    /// Writes nothing while the card in is not the one `card` knows.
    pub fn spawn_for(card: Arc<HeldSaves>) -> Self {
        let shared: Shared = Arc::default();
        let failing: Arc<CardWrites> = Arc::default();
        let worker = shared.clone();
        let flag = failing.clone();
        let held = card.clone();
        let threaded = thread::Builder::new()
            .name("slot-state".into())
            .spawn(move || work(&worker, &held, &flag))
            .is_ok();
        StateWriter {
            shared,
            threaded,
            failing,
            card,
        }
    }

    pub fn save(&self, root: &Path, state: &SlotState) {
        if !self.threaded {
            return write(root, state, &self.card, &self.failing);
        }
        let (lock, wake) = &*self.shared;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        q.next = Some((root.to_path_buf(), state.clone()));
        wake.notify_all();
    }

    pub fn card_writes(&self) -> Arc<CardWrites> {
        self.failing.clone()
    }

    pub fn flush(&self) {
        let (lock, wake) = &*self.shared;
        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
        while q.next.is_some() || q.busy {
            q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for StateWriter {
    fn drop(&mut self) {
        self.flush();
        let (lock, wake) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        wake.notify_all();
    }
}

fn work(shared: &Shared, card: &HeldSaves, failing: &CardWrites) {
    let (lock, wake) = &**shared;
    loop {
        let (root, state) = {
            let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = q.next.take() {
                    q.busy = true;
                    break job;
                }
                if q.closed {
                    return;
                }
                q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        write(&root, &state, card, failing);
        lock.lock().unwrap_or_else(|e| e.into_inner()).busy = false;
        wake.notify_all();
    }
}

fn write(root: &Path, state: &SlotState, card: &HeldSaves, failing: &CardWrites) {
    let written = card.card_in().and_then(|()| write_slot_state(root, state));
    if let Err(e) = &written {
        eprintln!("slot: slot.state: {e}");
    }
    failing.wrote("slot.state", &written);
    if written.is_ok() {
        failing.let_go_once();
    }
}
