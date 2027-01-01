//! Which console's slot the bar shows.

use slot_gfx::TexId;
use slot_store::{Cart, Platform};
use slot_ui::{home_mould_of, ConsoleSlot};

use crate::app::App;

impl App {
    /// The slot of the game seated, else of the one chosen. With no game in front (the collection
    /// wall, an empty shelf, the music), the last one stays.
    pub fn wanted_slot(&self) -> ConsoleSlot {
        let chosen = || self.shelf().carts.get(self.shelf().index).filter(|_| !self.wall_shown());
        let Some(cart) = self.seated_cart().or_else(chosen) else {
            return self.console_slot;
        };
        let mould = match cart.platform {
            // Its picture tells the Famicom; until it lands, its name or the form chosen.
            Platform::Nes => self
                .shelf()
                .mould_of(&cart.stem)
                .or_else(|| home_mould_of(&Cart { label: None, ..cart.clone() })),
            _ => None,
        };
        ConsoleSlot::of(cart.platform, mould)
    }

    pub fn set_console_slot(&mut self, slot: ConsoleSlot, [back, front]: [TexId; 2]) {
        self.console_slot = slot;
        self.set_slot_faces(back, front);
    }
}
