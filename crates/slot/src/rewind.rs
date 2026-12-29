use std::collections::VecDeque;

pub const REWIND_BYTES: usize = 20 * 1024 * 1024;

pub struct Rewind {
    budget: usize,
    cur: Option<Vec<u8>>,
    deltas: VecDeque<Vec<u8>>,
    bytes: usize,
}

impl Rewind {
    pub fn new(budget_bytes: usize) -> Self {
        Rewind {
            budget: budget_bytes,
            cur: None,
            deltas: VecDeque::new(),
            bytes: 0,
        }
    }

    pub fn push(&mut self, state: &[u8]) {
        self.take(state.to_vec());
    }

    /// `push` without a copy: the tape keeps this very state, and works in the one before it.
    pub fn take(&mut self, state: Vec<u8>) {
        let Some(mut delta) = self.cur.replace(state) else {
            return;
        };
        let state = self.cur.as_deref().unwrap_or_default();
        if delta.len() != state.len() {
            self.deltas.clear();
            self.bytes = 0;
            return;
        }
        for (d, s) in delta.iter_mut().zip(state) {
            *d ^= s;
        }
        let entry = lz4_flex::compress(&delta);
        self.bytes += entry.len();
        self.deltas.push_back(entry);
        while self.bytes > self.budget {
            match self.deltas.pop_front() {
                Some(oldest) => self.bytes -= oldest.len(),
                None => break,
            }
        }
    }

    pub fn pop(&mut self) -> Option<Vec<u8>> {
        let cur = self.cur.take()?;
        let Some(entry) = self.deltas.pop_back() else {
            return Some(cur);
        };
        self.bytes -= entry.len();
        let mut prev = vec![0u8; cur.len()];
        match lz4_flex::decompress_into(&entry, &mut prev) {
            Ok(_) => {
                for (p, c) in prev.iter_mut().zip(&cur) {
                    *p ^= c;
                }
                self.cur = Some(prev);
            }
            Err(e) => {
                eprintln!("slot: rewind: {e}");
                self.deltas.clear();
                self.bytes = 0;
            }
        }
        Some(cur)
    }

    pub fn clear(&mut self) {
        self.cur = None;
        self.deltas.clear();
        self.bytes = 0;
    }

    pub fn bytes_used(&self) -> usize {
        self.bytes
    }

    pub fn depth(&self) -> usize {
        self.deltas.len() + usize::from(self.cur.is_some())
    }

    pub fn fill(&self) -> u8 {
        if self.budget == 0 {
            return 0;
        }
        (self.bytes * 100 / self.budget).min(100) as u8
    }
}

pub struct RewindThread {
    tx: std::sync::mpsc::SyncSender<Msg>,
    fill: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

enum Msg {
    Push(Vec<u8>),
    Pop(std::sync::mpsc::SyncSender<Option<Vec<u8>>>),
    Clear,
}

impl RewindThread {
    pub fn spawn(budget_bytes: usize) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Msg>(4);
        let fill = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let published = fill.clone();
        std::thread::Builder::new()
            .name("slot-rewind".into())
            .spawn(move || {
                let mut rewind = Rewind::new(budget_bytes);
                while let Ok(msg) = rx.recv() {
                    match msg {
                        Msg::Push(state) => {
                            rewind.take(state);
                            published.store(rewind.fill(), std::sync::atomic::Ordering::Relaxed);
                        }
                        Msg::Pop(reply) => {
                            let out = rewind.pop();
                            published.store(rewind.fill(), std::sync::atomic::Ordering::Relaxed);
                            let _ = reply.send(out);
                        }
                        Msg::Clear => {
                            rewind.clear();
                            published.store(0, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
            })
            .expect("rewind thread");
        RewindThread { tx, fill }
    }

    pub fn push(&self, state: Vec<u8>) {
        let _ = self.tx.send(Msg::Push(state));
    }

    /// `push` for the game's own thread, which never waits: while the tape is behind, this state
    /// is left out and the next one is further from the last. False when it was.
    pub fn offer(&self, state: Vec<u8>) -> bool {
        self.tx.try_send(Msg::Push(state)).is_ok()
    }

    pub fn pop(&self) -> Option<Vec<u8>> {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        if self.tx.send(Msg::Pop(tx)).is_err() {
            return None;
        }
        rx.recv().ok().flatten()
    }

    /// Forgets every state, those still on their way to the tape too.
    pub fn clear(&self) {
        let _ = self.tx.send(Msg::Clear);
        self.fill.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn fill(&self) -> u8 {
        self.fill.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cleared_tape_holds_nothing_and_takes_new_states() {
        let mut tape = Rewind::new(1024);
        for i in 0..4u8 {
            tape.push(&[i; 64]);
        }
        assert!(tape.depth() > 0 && tape.bytes_used() > 0);
        tape.clear();
        assert_eq!((tape.depth(), tape.bytes_used(), tape.fill()), (0, 0, 0));
        assert_eq!(tape.pop(), None, "a state from before came back");
        tape.push(&[9; 64]);
        assert_eq!(tape.pop(), Some(vec![9; 64]));
    }

    #[test]
    fn a_tape_that_is_behind_leaves_states_out_instead_of_holding_the_game() {
        // No thread takes anything out: the queue fills and stays full.
        let (tx, rx) = std::sync::mpsc::sync_channel(4);
        let tape = RewindThread { tx, fill: Default::default() };
        let kept: Vec<bool> = (0..6u8).map(|i| tape.offer(vec![i; 64])).collect();
        assert_eq!(kept, [true, true, true, true, false, false]);
        assert!(matches!(rx.recv(), Ok(Msg::Push(s)) if s == [0; 64]));
        assert!(tape.offer(vec![6; 64]), "room again, and it was refused");
    }
}
