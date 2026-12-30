//! Phone as Gamepad, in the pause menu: the home Wi-Fi back up under the game, then the page's
//! address and code on the screen. It ends with the game.

use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;

use slot_gfx::Draw;
use slot_input::{Action, Btn, Millis};
use slot_retro::ButtonMask;
use slot_store::Platform;
use slot_ui::{PairSlot, QuickRow};

use super::{App, PairView, Phase};
use crate::link_net::HOST_BOUND;
use crate::phone_pad::PhonePad;
use crate::server::PORTS;

pub type OpenPhone = dyn Fn(Ipv4Addr, Platform) -> io::Result<PhonePad> + Send + Sync;

pub(super) struct PhoneMenu {
    on: Option<On>,
    /// The page with the address is over the menu.
    shown: bool,
    failed: bool,
    /// A real gamepad is plugged in: it plays, not the phone.
    beaten: bool,
    open: Arc<OpenPhone>,
}

struct On {
    since: Millis,
    pad: Option<(Ipv4Addr, PhonePad)>,
}

impl Default for PhoneMenu {
    fn default() -> PhoneMenu {
        PhoneMenu {
            on: None,
            shown: false,
            failed: false,
            beaten: false,
            open: Arc::new(|ip, platform| PhonePad::open(ip, &PORTS, platform)),
        }
    }
}

impl App {
    pub fn set_phone_open(&mut self, open: Arc<OpenPhone>) {
        self.phone.open = open;
    }

    pub fn phone_pad(&self) -> Option<&PhonePad> {
        self.phone.on.as_ref()?.pad.as_ref().map(|(_, pad)| pad)
    }

    pub fn phone_is_on(&self) -> bool {
        self.phone.on.is_some()
    }

    pub fn phone_page_shown(&self) -> bool {
        self.phone.shown
    }

    /// Whether the game in play has a place for a phone.
    pub(super) fn takes_phone(&self) -> bool {
        self.seated_cart().is_some()
            && !matches!(self.phase, Phase::Inserting { .. } | Phase::Ejecting { .. })
            && !self.link_active()
            && self.game_menu.is_none()
            && !self.shutting_down()
            && crate::second_pad::takes(self.core, self.playing_platform())
    }

    /// The Wi-Fi a game shuts stays up for the phone, but not with the lid closed.
    pub(super) fn phone_needs_wifi(&self) -> bool {
        self.phone.on.is_some() && !matches!(self.phase, Phase::Doze { .. })
    }

    /// Once a frame: what the phone presses, which counts for nothing beside a real gamepad.
    pub fn phone_presses(&mut self, gamepad: bool) -> Option<ButtonMask> {
        self.phone.beaten = gamepad;
        self.phone_pad()?.pressed()
    }

    pub(super) fn open_phone_page(&mut self) {
        self.phone.shown = true;
        self.phone.failed = false;
        if self.phone.on.is_none() {
            self.phone.on = Some(On { since: self.now(), pad: None });
        }
    }

    pub(super) fn phone_off(&mut self) {
        self.phone.on = None;
    }

    pub(super) fn phone_input(&mut self, action: Action) {
        match action {
            Action::QuickMenu => self.in_game_menu = None,
            Action::GbaDown(Btn::A) if self.phone.failed => return self.open_phone_page(),
            Action::GbaDown(Btn::A) => self.phone_off(),
            Action::GbaDown(Btn::B) => {}
            _ => return,
        }
        self.phone.shown = false;
    }

    pub(super) fn phone_tick(&mut self) {
        if self.in_game_menu != Some(QuickRow::PhonePad) {
            self.phone.shown = false;
        }
        if self.phone.on.is_some() && !self.takes_phone() {
            self.phone_off();
        }
        let Some(on) = &self.phone.on else {
            return;
        };
        // Held for this, and settled: right after a game went in it still looks up as it goes down.
        let settled = self.wifi_held && self.wifi.as_ref().is_some_and(|(w, _, _)| !w.busy());
        let ip = self.wifi().status.ip.as_deref().and_then(|ip| ip.parse().ok());
        let (true, Some(ip)) = (settled && self.wifi_up(), ip) else {
            let late = self.now().saturating_sub(on.since) >= HOST_BOUND.as_millis() as Millis;
            // Once it has been up, a Wi-Fi that drops is waited for.
            if on.pad.is_none() && (late || self.wifi_is_off() || !self.has_saved()) {
                self.phone_failed();
            }
            return;
        };
        if on.pad.as_ref().is_some_and(|(at, _)| *at == ip) {
            return;
        }
        match (self.phone.open)(ip, self.playing_platform()) {
            Ok(pad) => {
                if let Some(on) = &mut self.phone.on {
                    on.pad = Some((ip, pad));
                }
            }
            Err(e) => {
                eprintln!("slot: phone: could not listen: {e}");
                self.phone_failed();
            }
        }
    }

    fn phone_failed(&mut self) {
        self.phone_off();
        self.phone.failed = true;
    }

    pub(super) fn phone_view(&self) -> Option<PairView> {
        use PairSlot::*;
        if !self.phone.shown {
            return None;
        }
        let words = |lines: &[(PairSlot, &str)]| lines.iter().map(|(s, t)| (*s, t.to_string())).collect();
        let Some(pad) = self.phone_pad() else {
            let lines: &[_] = match self.phone.failed {
                true => &[(Scan, "Connect to your"), (Phone, "Wi-Fi first")],
                false => &[(Scan, "Connecting")],
            };
            return Some(PairView { url: None, lines: words(lines) });
        };
        let status = match () {
            _ if self.phone.beaten => "Controller plays",
            _ if pad.connected() => "Phone connected",
            _ if pad.locked() => "Too many tries",
            _ => "Waiting",
        };
        Some(PairView {
            url: Some(pad.url()),
            lines: words(&[
                (Scan, "Scan or open"),
                (Phone, pad.address()),
                (Enter, "Then enter"),
                (Code, pad.code()),
                (Status, status),
            ]),
        })
    }

    pub(super) fn draw_phone_legends(&self, back: (slot_ui::TexId, u32), y: f32, out: &mut Vec<Draw>) {
        self.draw_side_legend(back, false, y, out);
        if let Some(net) = &self.net_legends {
            let right = if self.phone.failed { net.retry } else { net.turn_off };
            self.draw_side_legend(right[self.light() as usize], true, y, out);
        }
    }
}
