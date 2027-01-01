//! What a console prints on the button each of ours plays, and those of ours it has none for.
//! The names go with the way each core reads its pad.

use crate::{GameButton, Platform};

impl GameButton {
    /// The name of this button on `platform`. Turbo stays where X and Y do repeat A and B.
    pub fn name_on(self, platform: Platform) -> &'static str {
        use GameButton::{Select, TurboA, TurboB, A, B, L, R};
        match (platform, self) {
            (Platform::Ps1 | Platform::Psp, A) => "Circle",
            (Platform::Ps1 | Platform::Psp, B) => "Cross",
            (Platform::Ps1 | Platform::Psp, TurboA) => "Triangle",
            (Platform::Ps1 | Platform::Psp, TurboB) => "Square",
            (Platform::Ps1, L) => "L1 Button",
            (Platform::Ps1, R) => "R1 Button",
            // The six-button pad: A, B and C on Y, B and A; X, Y and Z on L, X and R.
            (Platform::Md, A) => "C Button",
            (Platform::Md, TurboB) => "A Button",
            (Platform::Md, L) => "X Button",
            (Platform::Md, TurboA) => "Y Button",
            (Platform::Md, R) => "Z Button",
            (Platform::Md, Select) => "Mode Button",
            (Platform::NeoGeo, A) => "B Button",
            (Platform::NeoGeo, B) => "A Button",
            (Platform::NeoGeo, TurboA) => "D Button",
            (Platform::NeoGeo, TurboB) => "C Button",
            // Its core reads A and X where a pad has B and Y.
            (Platform::Tic80, A) => "B Button",
            (Platform::Tic80, B) => "A Button",
            (Platform::Tic80, TurboA) => "Y Button",
            (Platform::Tic80, TurboB) => "X Button",
            (p, TurboA) if own_x_and_y(p) => "X Button",
            (p, TurboB) if own_x_and_y(p) => "Y Button",
            _ => self.label(),
        }
    }

    /// False when nothing on `platform` answers to this button.
    pub fn works_on(self, platform: Platform) -> bool {
        use GameButton::{Select, Start, TurboA, TurboB, L, R};
        match platform {
            // A cross and four buttons.
            Platform::Tic80 => !matches!(self, Select | Start | L | R),
            // Its core reads two buttons and START.
            Platform::Sms | Platform::Gg => !matches!(self, Select | TurboA | TurboB | L | R),
            // Its shoulders are the L2 and R2 triggers, and it has no SELECT.
            Platform::Dc => !matches!(self, Select | L | R),
            _ => GameButton::of(platform).contains(&self),
        }
    }
}

fn own_x_and_y(platform: Platform) -> bool {
    match platform {
        Platform::Snes | Platform::Dc => true,
        #[cfg(feature = "nds")]
        Platform::Nds => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(platform: Platform) -> Vec<&'static str> {
        GameButton::ALL
            .into_iter()
            .skip(4)
            .filter(|b| b.works_on(platform))
            .map(|b| b.name_on(platform))
            .collect()
    }

    #[test]
    fn each_console_calls_its_buttons_by_their_own_names() {
        let ps1 = ["Circle", "Cross", "Select", "Start", "L1 Button", "R1 Button", "Triangle", "Square"];
        assert_eq!(names(Platform::Ps1), ps1);
        let psp = ["Circle", "Cross", "Select", "Start", "L Button", "R Button", "Triangle", "Square"];
        assert_eq!(names(Platform::Psp), psp);
        let snes = ["A Button", "B Button", "Select", "Start", "L Button", "R Button", "X Button", "Y Button"];
        assert_eq!(names(Platform::Snes), snes);
        #[cfg(feature = "nds")]
        assert_eq!(names(Platform::Nds), snes);
        let md = ["C Button", "B Button", "Mode Button", "Start", "X Button", "Z Button", "Y Button", "A Button"];
        assert_eq!(names(Platform::Md), md);
        assert_eq!(names(Platform::Dc), ["A Button", "B Button", "Start", "X Button", "Y Button"]);
        assert_eq!(names(Platform::Tic80), ["B Button", "A Button", "Y Button", "X Button"]);
        assert_eq!(names(Platform::Sms), ["A Button", "B Button", "Start"]);
        assert_eq!(names(Platform::Gg), names(Platform::Sms));
    }

    #[test]
    fn turbo_keeps_its_name_where_it_is_turbo() {
        for p in [Platform::Gba, Platform::Gb, Platform::Gbc, Platform::Nes] {
            assert!(names(p).ends_with(&["Turbo A", "Turbo B"]), "{p:?}");
        }
        assert!(!names(Platform::Gb).contains(&"L Button"));
        assert!(!names(Platform::Nes).contains(&"R Button"));
    }

    #[test]
    fn no_console_names_two_buttons_alike() {
        for p in Platform::CONSOLE_VIDEO.into_iter().chain([Platform::Gba, Platform::Gb, Platform::Gbc]) {
            let mut all = names(p);
            all.sort();
            let count = all.len();
            all.dedup();
            assert_eq!(all.len(), count, "{p:?}");
        }
    }
}
