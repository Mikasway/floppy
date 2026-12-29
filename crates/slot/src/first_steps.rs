//! What a new card is told once its clock is set: join a Wi-Fi network, then open the page that
//! adds games. Each is one question over the shelf, B passes it, and neither is kept on the card:
//! the clock is set for the first time only once, so they never come back.

use slot_input::{Action, Btn};
use slot_ui::{message_detail_face, message_title_face, prompt_legends, TexId, UndoFace};

use super::{mystery::DEAF_MS, App, Phase};
use crate::networks::NetRow;
use crate::prompt_faces::prompt_faces;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FirstStep {
    /// Up over the shelf, and still on while the player is in the networks' screens.
    Wifi,
    Games,
}

/// The faces of [`FirstStep::Wifi`], then those of [`FirstStep::Games`].
pub fn first_step_faces() -> [Vec<UndoFace>; 2] {
    let wifi = vec![
        message_title_face("Connect to Wi-Fi?"),
        message_detail_face("To send games from your phone."),
        message_detail_face("No router? Use your phone's hotspot."),
    ];
    let games = vec![
        message_title_face("Add your games?"),
        message_detail_face("Scan a code with your phone."),
        message_detail_face("It must be on the same Wi-Fi."),
    ];
    [
        prompt_faces(wifi, |ink| prompt_legends(ink, "Not now", "Connect")),
        prompt_faces(games, |ink| prompt_legends(ink, "Not now", "Show Code")),
    ]
}

impl App {
    pub fn set_first_step_faces(&mut self, faces: [Vec<(TexId, u32, u32)>; 2]) {
        self.first_step_faces = faces;
    }

    /// The question over the shelf, if there is one.
    pub fn first_step(&self) -> Option<FirstStep> {
        self.first_step.filter(|_| matches!(self.phase, Phase::Shelf))
    }

    /// The clock was just set for the first time.
    pub(super) fn begin_first_steps(&mut self) {
        // Without Wi-Fi the wall itself says where to copy games.
        let no_wifi = self.wifi.is_none() || !self.has_wifi_hardware() || self.state.wifi_off;
        if no_wifi || !matches!(self.phase, Phase::Shelf) {
            return;
        }
        self.first_step = Some(match self.has_saved() {
            true => FirstStep::Games,
            false => FirstStep::Wifi,
        });
    }

    pub(super) fn first_step_input(&mut self, step: FirstStep, action: Action) {
        // It came up by itself: what was pressed before it can be read is no answer.
        if self.now() < self.first_step_deaf {
            return;
        }
        match (action, step) {
            (Action::GbaDown(Btn::B), _) => self.first_step = None,
            (Action::GbaDown(Btn::A), FirstStep::Wifi) => {
                self.open_networks();
                self.pick_network(NetRow::Scan);
            }
            (Action::GbaDown(Btn::A), FirstStep::Games) => {
                // Not connected: to the networks, and back here once it is.
                if self.wifi_up() {
                    self.first_step = None;
                    self.open_server();
                } else {
                    self.first_step = Some(FirstStep::Wifi);
                    self.open_networks();
                }
            }
            _ => {}
        }
    }

    /// B in the networks' lists goes back to the question they were opened from.
    pub(super) fn back_to_first_step(&mut self) -> bool {
        let back = self.first_step.is_some();
        if back {
            self.phase = Phase::Shelf;
        }
        back
    }

    /// Connected: on to the games.
    pub(super) fn step_first_steps(&mut self) {
        // Never out of sleep.
        let here = matches!(
            self.phase,
            Phase::Shelf | Phase::Networks { .. } | Phase::NetworkScan { .. } | Phase::NetworkPage { .. }
        );
        if self.first_step == Some(FirstStep::Wifi)
            && here
            && self.wifi_up()
            && self.keyboard.is_none()
            && !self.forget_prompt
        {
            self.phase = Phase::Shelf;
            self.first_step = Some(FirstStep::Games);
            self.first_step_deaf = self.now() + DEAF_MS;
        }
    }

    pub(super) fn draw_first_step(&self, step: FirstStep, out: &mut Vec<slot_ui::Draw>) {
        self.draw_prompt(&self.first_step_faces[step as usize], out);
        // It opens by itself: the card's alarm still shows over it.
        self.hud.draw(self.canvas(), self.now(), out);
    }
}
