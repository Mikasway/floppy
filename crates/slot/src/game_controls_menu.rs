use super::*;

impl App {
    pub(super) fn game_control_value(&self, row: QuickRow) -> Option<QuickValue> {
        match row {
            QuickRow::LocalScope => Some(if self.local_controls_console {
                QuickValue::ControlConsole
            } else {
                QuickValue::ControlGame
            }),
            QuickRow::LocalRumble => Some(QuickValue::flag(
                self.control_options(self.local_controls_console).1,
            )),
            _ => None,
        }
    }

    pub(crate) fn playing_controls(&self) -> Controls {
        self.control_options(false).0
    }

    fn control_options(&self, console: bool) -> (Controls, bool) {
        let Some(cart) = self.seated_cart() else {
            return (self.controls, self.state.rumble);
        };
        let stem = if console { "" } else { &cart.stem };
        self.game_controls
            .effective(cart.platform, stem, self.controls, self.state.rumble)
    }

    pub(super) fn playing_rumble(&self) -> bool {
        self.control_options(false).1
    }

    pub(super) fn local_binding(&self, row: QuickRow) -> Option<Binding> {
        self.control_options(self.local_controls_console)
            .0
            .game(row.local_game_button()?)
    }

    pub(super) fn edit_local_binding(&mut self, button: GameButton, binding: Option<Binding>) {
        self.edit_local_controls(|options| options.bind(button, binding));
    }

    pub(super) fn reset_local_controls(&mut self) {
        self.edit_local_controls(|options| *options = Default::default());
    }

    pub(super) fn local_controls_are_default(&self) -> bool {
        self.local_controls_key()
            .is_none_or(|(platform, stem)| self.game_controls.own(platform, stem).is_none())
    }

    pub(super) fn open_local_controls(&mut self, row: QuickRow) -> bool {
        if row != QuickRow::GameControls
            && !matches!(
                row,
                QuickRow::LocalScope | QuickRow::LocalRumble | QuickRow::RestoreLocalControls
            )
        {
            return false;
        }
        if self.kid_locked() {
            return true;
        }
        match row {
            QuickRow::GameControls => {
                self.local_controls_console = false;
                self.in_game_menu = Some(QuickRow::LocalScope);
            }
            QuickRow::LocalScope => self.local_controls_console = !self.local_controls_console,
            QuickRow::LocalRumble => {
                let on = self.control_options(self.local_controls_console).1;
                self.edit_local_controls(|options| options.set_rumble(!on));
            }
            QuickRow::RestoreLocalControls => self.reset_local_controls(),
            _ => {}
        }
        true
    }

    fn local_controls_key(&self) -> Option<(Platform, &str)> {
        let cart = self.seated_cart()?;
        Some(if self.local_controls_console {
            (cart.platform.hardware(), "")
        } else {
            (cart.platform, &cart.stem)
        })
    }

    fn edit_local_controls(&mut self, edit: impl FnOnce(&mut crate::game_controls::Options)) {
        if self.kid_locked() {
            return;
        }
        let (Some(root), Some((platform, stem))) =
            (self.root.as_deref(), self.local_controls_key())
        else {
            return;
        };
        let stem = stem.to_owned();
        let mut options = self
            .game_controls
            .own(platform, &stem)
            .cloned()
            .unwrap_or_default();
        edit(&mut options);
        let result = self.game_controls.write(root, platform, &stem, options);
        self.card_writes.wrote("game controls", &result);
        if let Err(error) = result {
            eprintln!("slot: game controls: {error}");
        }
    }
}
