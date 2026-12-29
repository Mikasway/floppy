//! The Ambience page: the colours of the menus, the volumes of slot's own sounds, Silent Start.

use slot_store::SOUND_MAX;

use super::*;
use crate::silent_start;

impl App {
    /// The volume of the cartridges and the printer, up to `SOUND_MAX`.
    pub fn cart_sounds(&self) -> u8 {
        self.state.cart_sounds
    }

    /// The volume of the clicks of the buttons, none until asked for.
    pub fn button_sounds(&self) -> u8 {
        self.state.button_sounds
    }

    pub(super) fn step_ambience(&mut self, row: QuickRow, right: bool) {
        let volume = |level: u8| match right {
            true => up(level, 1, SOUND_MAX),
            false => level.saturating_sub(1),
        };
        match row {
            QuickRow::MenuColors => {
                self.state.menu_colors = self.state.menu_colors.step(right);
                slot_ui::tone::set(self.state.menu_colors);
            }
            QuickRow::CartSounds => {
                self.state.cart_sounds = volume(self.state.cart_sounds);
                // Heard at once, to choose by ear.
                self.sfx = Some(Sfx::Eject);
            }
            QuickRow::ButtonSounds => self.state.button_sounds = volume(self.state.button_sounds),
            QuickRow::SilentStart => {
                self.state.silent_start = !self.state.silent_start;
                // For the next time the console is turned on, not for this one.
                self.quiet = false;
                if self.state.silent_start {
                    silent_start::heard(&run_dir());
                }
            }
            _ => return,
        }
        self.persist_soon();
    }

    /// Every face slot drew has the old colours: once the player has chosen, slot starts again to
    /// draw them in the new ones, as it does for the language and the pixel style.
    pub(super) fn draw_in_new_colors(&mut self) {
        if self.drawn_colors == self.state.menu_colors
            || matches!(self.phase, Phase::QuickMenu { row: QuickRow::MenuColors })
        {
            return;
        }
        self.drawn_colors = self.state.menu_colors;
        self.relaunch_for_faces();
    }

    /// Whether this start is a silent one, said on the screen: no sound is not a fault.
    pub(super) fn start_quiet(&mut self) {
        self.quiet = silent_start::begins_quiet(&run_dir(), self.state.silent_start);
        if self.quiet {
            self.hud.show(HudKind::Volume, 0, true, self.now());
        }
    }

    /// The player reached for the sound: it is theirs again. Says whether it was still quiet.
    pub(super) fn end_quiet(&mut self) -> bool {
        let quiet = std::mem::take(&mut self.quiet);
        if quiet {
            silent_start::heard(&run_dir());
        }
        quiet
    }
}
