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

    /// The volume of the music of the shelf, none until asked for.
    pub fn shelf_music(&self) -> u8 {
        self.state.shelf_music
    }

    /// Its row: the volume, or that the card has nothing to play.
    pub(super) fn shelf_music_value(&self) -> QuickValue {
        match self.shelf_music() {
            0 => QuickValue::Off,
            _ if self.music.shelf_has_none() => QuickValue::NoMusic,
            n => QuickValue::level(n),
        }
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
            // Nothing to hear: Left turns it off at once, no volume is counted down unseen.
            QuickRow::ShelfMusic if self.shelf_music_value() == QuickValue::NoMusic => {
                if !right {
                    self.state.shelf_music = 0;
                }
            }
            QuickRow::ShelfMusic => self.state.shelf_music = volume(self.state.shelf_music),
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
    /// draw them in the new ones, as it does for the language and the pixel style. It waits on the
    /// shelf and in its menus for a write the card still owes, and never holds back the power nor
    /// the sleep.
    pub(super) fn draw_in_new_colors(&mut self) {
        let done = match self.phase {
            Phase::QuickMenu { row } => row != QuickRow::MenuColors,
            _ => matches!(self.phase, Phase::Shelf),
        };
        if self.drawn_colors == self.state.menu_colors
            || !done
            || self.shutting_down()
            || self.relaunching
            || self.still_to_write()
        {
            return;
        }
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
