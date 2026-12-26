//! Which rows of the in-game menu are off: in their place, but not to be used right now.

use slot_ui::QuickRow;

/// What the running game can do right now.
pub struct Can {
    /// The core holds the game's own progress, so a state of it is worth keeping.
    pub save: bool,
    /// The ring holds a state. The moment kept before a load is not one: Load does not load it.
    pub load: bool,
    /// The album has something to show, that moment included.
    pub states: bool,
    pub guide: bool,
    pub cheats: bool,
    /// In a link game nothing may stop this console or move it in time.
    pub linked: bool,
}

pub fn off(can: &Can) -> Vec<QuickRow> {
    let lit = |row| match row {
        QuickRow::Save => can.save,
        QuickRow::Load => can.load && !can.linked,
        QuickRow::States => can.states && !can.linked,
        QuickRow::Guide => can.guide && !can.linked,
        QuickRow::Notes => !can.linked,
        QuickRow::Cheats => can.cheats && !can.linked,
        _ => true,
    };
    QuickRow::CAN_BE_OFF.into_iter().filter(|&row| !lit(row)).collect()
}
