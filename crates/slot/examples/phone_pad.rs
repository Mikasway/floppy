//! The phone's pad without a console: `cargo run -p slot --example phone_pad -- 192.168.1.10 SNES`,
//! then open what it prints. It tells what each frame of a game would get, and when.

use std::time::{Duration, Instant};

use slot::phone_pad::PhonePad;
use slot_store::Platform;

fn main() {
    let mut args = std::env::args().skip(1);
    let ip = args.next().and_then(|ip| ip.parse().ok()).expect("an IPv4 address of this computer");
    let name = args.next().unwrap_or_else(|| "SNES".into());
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == name).expect("a folder of Games");
    let pad = PhonePad::open(ip, &[8032, 0], platform).expect("listening");
    println!("{}", pad.url());
    let (start, mut last) = (Instant::now(), None);
    loop {
        let now = pad.pressed();
        if now != last {
            println!("{:?} {:?}", start.elapsed(), now.map(|m| format!("{:04x}", m.0)));
            last = now;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
