//! A worse network than this machine's own, between two ends that are both on it.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What TCP waits before it sends again what was lost.
const SENT_AGAIN: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Default)]
pub struct Net {
    /// There and back.
    pub trip: Duration,
    /// Up to this much more each way, a new draw for each piece.
    pub jitter: Duration,
    /// Once a second nothing moves for this long, then all of it at once.
    pub hold: Duration,
    /// Pieces lost out of a thousand. They come again later, and what follows waits behind them.
    pub lost: u64,
}

/// The line while it is in use.
#[derive(Clone, Default)]
pub struct Line(Arc<Mutex<(Option<Instant>, Vec<TcpStream>)>>);

impl Line {
    /// Nothing moves either way from now on and for `long`.
    pub fn stop_for(&self, long: Duration) {
        self.0.lock().unwrap().0 = Some(Instant::now() + long);
    }

    pub fn cut(&self) {
        for end in &self.0.lock().unwrap().1 {
            let _ = end.shutdown(Shutdown::Both);
        }
    }

    fn stopped_until(&self) -> Option<Instant> {
        self.0.lock().unwrap().0
    }
}

/// `at` reached through `net`, by one caller.
pub fn through(at: SocketAddrV4, net: Net) -> (SocketAddrV4, Line) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let SocketAddr::V4(here) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let line = Line::default();
    let kept = line.clone();
    std::thread::spawn(move || {
        let (near, _) = listener.accept().unwrap();
        let far = TcpStream::connect(at).unwrap();
        kept.0.lock().unwrap().1 = vec![near.try_clone().unwrap(), far.try_clone().unwrap()];
        let began = Instant::now();
        for (way, (mut from, mut to)) in
            [(near.try_clone().unwrap(), far.try_clone().unwrap()), (far, near)].into_iter().enumerate()
        {
            to.set_nodelay(true).unwrap();
            let (tx, rx) = channel::<(Instant, Vec<u8>)>();
            // The same draws at every run.
            let mut x = 0x9e37_79b9_7f4a_7c15u64 + way as u64;
            let mut draw = move |under: u64| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x.checked_rem(under).unwrap_or(0)
            };
            std::thread::spawn(move || {
                let mut b = [0; 4096];
                while let Ok(n @ 1..) = from.read(&mut b) {
                    let mut due = Instant::now() + net.trip / 2;
                    due += Duration::from_micros(draw(net.jitter.as_micros() as u64));
                    if draw(1000) < net.lost {
                        due += SENT_AGAIN + net.trip;
                    }
                    let into = Duration::from_nanos((due - began).subsec_nanos() as u64);
                    if into < net.hold {
                        due += net.hold - into;
                    }
                    if tx.send((due, b[..n].to_vec())).is_err() {
                        return;
                    }
                }
            });
            let line = kept.clone();
            std::thread::spawn(move || {
                for (due, bytes) in rx {
                    std::thread::sleep(due.saturating_duration_since(Instant::now()));
                    while let Some(until) = line.stopped_until().filter(|u| *u > Instant::now()) {
                        std::thread::sleep(until.saturating_duration_since(Instant::now()));
                    }
                    if to.write_all(&bytes).is_err() {
                        return;
                    }
                }
                let _ = to.shutdown(Shutdown::Both);
            });
        }
    });
    (here, line)
}
