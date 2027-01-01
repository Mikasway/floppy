//! A phone as player 2's pad, on a page of its own browser. It has its own small server, up only
//! while the option is on: the one of Gamebit, which opens the card, is never up during a game.

mod door;
mod seat;
mod serve;
mod wire;

use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use slot_retro::ButtonMask;
use slot_store::Platform;

use crate::server::{generate_pin, shown_address};
use door::Door;
use serve::Shared;

pub struct PhonePad {
    shared: Arc<Shared>,
    address: String,
    code: String,
}

/// The name of the buttons the page draws.
fn layout(platform: Platform) -> &'static str {
    match platform {
        Platform::Nes => "nes",
        Platform::Sms => "sms",
        Platform::Md => "md",
        Platform::NeoGeo => "neogeo",
        Platform::Ps1 => "ps1",
        _ => "snes",
    }
}

impl PhonePad {
    /// Listens at `ip` only, on the first of `ports` that is free, with a new code.
    pub fn open(ip: Ipv4Addr, ports: &[u16], platform: Platform) -> io::Result<PhonePad> {
        let mut found = Err(io::ErrorKind::AddrInUse.into());
        for port in ports {
            found = TcpListener::bind((ip, *port));
            if found.is_ok() {
                break;
            }
        }
        let listener = found?;
        listener.set_nonblocking(true)?;
        let address = shown_address(&ip.to_string(), listener.local_addr()?.port());
        let code = generate_pin();
        let shared = Arc::new(Shared::new(Door::new(address.clone(), code.clone()), layout(platform)));
        let one = shared.clone();
        std::thread::Builder::new()
            .name("slot-phones".into())
            .spawn(move || serve::accept(listener, one))?;
        Ok(PhonePad { shared, address, code })
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    /// For the QR code. What follows # stays in the phone.
    pub fn url(&self) -> String {
        format!("http://{}/#{}", self.address, self.code)
    }

    /// What the phone presses, once a frame: `None` without a phone.
    pub fn pressed(&self) -> Option<ButtonMask> {
        self.shared.door.seat.pressed(self.shared.now()).map(ButtonMask)
    }

    pub fn connected(&self) -> bool {
        self.shared.door.seat.taken(self.shared.now())
    }

    /// Someone was turned away after too many wrong codes.
    pub fn locked(&self) -> bool {
        self.shared.locked.load(Ordering::SeqCst)
    }
}

/// Nothing is waited for: the threads see it within a tenth of a second.
impl Drop for PhonePad {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}
