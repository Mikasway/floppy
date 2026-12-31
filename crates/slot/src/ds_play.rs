//! A DS game on a console with one panel: which screen shows, the stylus and the sticks. The rows that set
//! it are with the game's own controls ([`game_controls_menu`]).

use super::*;
use crate::ds_screens::{self, View};
use crate::game_controls::DsKeys;
use crate::stylus::Stylus;

/// What lasts as long as the game is in the slot.
#[derive(Default)]
pub(super) struct DsPlay {
    /// The other screen than the one the Layout row starts on.
    switched: bool,
    touching: bool,
    stylus: Stylus,
    dt: f32,
    /// `RetroCore::stick_code` of the game.
    code: u8,
    drawing_code: bool,
}

impl App {
    /// Two panels show both screens, one is touched: nothing of this applies there.
    pub fn one_panel_ds(&self) -> bool {
        !self.two_panels && self.ds_seated()
    }

    pub fn has_stylus(&self) -> bool {
        self.left_stick && self.one_panel_ds()
    }

    /// The game answers: no menu over it, and it is neither leaving nor asleep.
    pub(super) fn ds_answers(&self) -> bool {
        self.one_panel_ds() && matches!(self.phase, Phase::Playing { .. }) && !self.held()
    }

    /// The two buttons that never reach the game, `None` where they do nothing.
    pub(crate) fn ds_buttons(&self) -> [Option<Binding>; 2] {
        if !self.one_panel_ds() {
            return [None; 2];
        }
        let DsKeys { switch, touch, .. } = self.ds_options(false);
        [switch, touch.filter(|_| self.has_stylus())]
    }

    /// What slot leaves to a DS game's screens while it plays.
    pub(super) fn ds_chords(&self) -> Vec<Chord> {
        if !matches!(self.phase, Phase::Playing { .. }) {
            return Vec::new();
        }
        self.ds_buttons().into_iter().flatten().map(crate::input::chord).collect()
    }

    pub fn ds_view(&self) -> View {
        self.ds_options(false).shown.view(self.ds_play.switched)
    }

    /// The screen shown alone takes the whole panel.
    pub(super) fn ds_fills(&self) -> bool {
        self.one_panel_ds() && !self.ds_view().both && self.ds_options(false).fill
    }

    pub(super) fn show_ds_as_set(&mut self) {
        self.ds_play.switched = false;
    }

    pub(super) fn start_ds(&mut self) {
        self.ds_play = DsPlay::default();
    }

    pub(super) fn ds_frame_took(&mut self, dt: f32) {
        self.ds_play.dt = dt;
    }

    pub fn switch_ds_screens(&mut self) {
        if self.ds_answers() {
            self.ds_play.switched = !self.ds_play.switched;
        }
    }

    pub(crate) fn set_ds_touching(&mut self, on: bool) {
        self.ds_play.touching = on;
    }

    pub fn set_drawing_code(&mut self, available: bool) {
        self.ds_play.drawing_code = available;
    }

    pub fn has_drawing_code(&self) -> bool {
        self.ds_play.drawing_code && self.ds_seated() && self.permits(crate::hardcore::Aid::Cheats)
    }

    pub fn skip_drawing(&self) -> bool {
        self.has_drawing_code() && self.ds_options(false).skip_drawing
    }

    pub fn set_stick_code(&mut self, code: u8) {
        self.ds_play.code = code;
    }

    /// The core has a code that moves the character of this game by the stick. It writes in the
    /// game's memory, as a cheat does. One stick alone stays the stylus.
    pub fn has_stick_code(&self) -> bool {
        self.has_stylus()
            && self.right_stick
            && self.ds_play.code != 0
            && self.permits(crate::hardcore::Aid::Cheats)
    }

    pub fn stick_moves(&self) -> bool {
        self.has_stick_code() && self.ds_options(false).stick
    }

    /// Who gets the sticks: the point touched, and what is left to the game. With the code on, the
    /// right one is the stylus. A game that aims with it has it too, but while the stylus is down:
    /// its menus want a point chosen before it touches.
    pub fn share_ds_sticks(&mut self, [lx, ly, rx, ry]: [i16; 4]) -> (Option<(u8, u8)>, [i16; 4]) {
        if !self.stick_moves() {
            return (self.steer_stylus([lx, ly]), [0; 4]);
        }
        let touch = self.steer_stylus([rx, ry]);
        let game = match self.ds_answers() {
            false => [0; 4],
            true if self.ds_play.code == 2 && touch.is_none() => [lx, ly, rx, ry],
            true => [lx, ly, 0, 0],
        };
        (touch, game)
    }

    /// Moves the stylus by a stick: the point the game is touched at.
    pub fn steer_stylus(&mut self, tilt: [i16; 2]) -> Option<(u8, u8)> {
        if !self.has_stylus() || !self.ds_answers() || self.touched_screen().is_none() {
            self.ds_play.stylus.lift();
            return None;
        }
        let DsPlay { touching, dt, .. } = self.ds_play;
        self.ds_play.stylus.step(tilt, touching, dt)
    }

    pub(super) fn draw_stylus(&self, out: &mut Vec<Draw>) {
        if !self.has_stylus() || !self.ds_answers() || !self.game_visible() {
            return;
        }
        if let Some(screen) = self.touched_screen() {
            self.ds_play.stylus.draw(screen, out);
        }
    }

    fn touched_screen(&self) -> Option<[f32; 4]> {
        ds_screens::touched(self.ds_view(), self.canvas(), self.ds_alone())
    }

    /// Where one screen shown by itself is on the canvas.
    fn ds_alone(&self) -> [f32; 4] {
        let canvas = self.canvas();
        let GameLayout { panel, rect: [x, y, w, h] } = self.game_layout();
        let (left, top, width, height) = match slot_gfx::framed(self.panel) && !panel {
            true => {
                let (x, y, w, h) =
                    slot_gfx::game_rect((canvas.w as u32, canvas.h as u32), self.picture_on_top());
                (x as f32, y as f32, w as f32, h as f32)
            }
            false => (0.0, 0.0, canvas.w, canvas.h),
        };
        let (sx, sy) = (width / slot_gfx::OUT_W as f32, height / slot_gfx::OUT_H as f32);
        [left + x * sx, top + y * sy, w * sx, h * sy]
    }
}
