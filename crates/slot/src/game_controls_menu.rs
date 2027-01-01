use super::*;
use crate::ds_screens::Shown;
use crate::game_controls::DsKeys;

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
            QuickRow::LocalLayout => Some(match self.ds_options(self.local_controls_console).shown {
                Shown::Top => QuickValue::TopScreen,
                Shown::Bottom => QuickValue::BottomScreen,
                Shown::Both => QuickValue::BothScreens,
            }),
            QuickRow::LocalScale => Some(match self.ds_options(self.local_controls_console).fill {
                true => QuickValue::FullScreen,
                false => QuickValue::Fit,
            }),
            QuickRow::LocalDrawing => {
                Some(QuickValue::flag(self.ds_options(self.local_controls_console).skip_drawing))
            }
            QuickRow::LocalStick => {
                Some(QuickValue::flag(self.ds_options(self.local_controls_console).stick))
            }
            _ => None,
        }
    }

    /// The buttons of the game in the slot. One that a DS game's screens take is none of them.
    pub(crate) fn playing_controls(&self) -> Controls {
        let mut controls = self.control_options(false).0;
        for taken in self.ds_buttons().into_iter().flatten() {
            for button in GameButton::ALL {
                if controls.game(button) == Some(taken) {
                    controls.set_game(button, None);
                }
            }
        }
        controls
    }

    pub(super) fn ds_options(&self, console: bool) -> DsKeys {
        let Some(cart) = self.seated_cart() else {
            return DsKeys::default();
        };
        let stem = if console { "" } else { &cart.stem };
        self.game_controls.ds_keys(cart.platform, stem)
    }

    pub(super) fn step_ds_layout(&mut self, forward: bool) {
        let shown = self.ds_options(self.local_controls_console).shown.step(forward);
        self.show_ds_as_set();
        self.edit_local_controls(|options| options.set_shown(shown));
    }

    pub(super) fn flip_ds_fill(&mut self) {
        let fill = !self.ds_options(self.local_controls_console).fill;
        self.edit_local_controls(|options| options.set_fill(fill));
    }

    pub(super) fn flip_ds_drawing(&mut self) {
        let skip = !self.ds_options(self.local_controls_console).skip_drawing;
        self.edit_local_controls(|options| options.set_skip_drawing(skip));
    }

    pub(super) fn flip_ds_stick(&mut self) {
        let stick = !self.ds_options(self.local_controls_console).stick;
        self.edit_local_controls(|options| options.set_stick(stick));
    }

    /// The rows that do nothing for the game in the slot.
    pub(super) fn hide_local_controls(&self, hidden: &mut Vec<QuickRow>) {
        if !self.one_panel_ds() {
            hidden.extend([QuickRow::LocalLayout, QuickRow::LocalSwitch]);
        }
        if !self.one_panel_ds() || self.ds_options(self.local_controls_console).shown == Shown::Both {
            hidden.push(QuickRow::LocalScale);
        }
        if !self.has_stylus() {
            hidden.push(QuickRow::LocalTouch);
        }
        if !self.has_stick_code() {
            hidden.push(QuickRow::LocalStick);
        }
        if !self.has_drawing_code() {
            hidden.push(QuickRow::LocalDrawing);
        }
        let platform = self.playing_platform();
        hidden.extend(QuickRow::LocalScope.page().iter().filter(|row| {
            row.local_game_button().is_some_and(|button| !button.works_on(platform))
        }));
    }

    /// The row that takes the same button as `row`, where one of the two belongs to the screens
    /// of a DS game: the game would never get it.
    pub(super) fn local_clash(&self, row: QuickRow) -> Option<QuickRow> {
        if !self.one_panel_ds() || !row.local_binds() {
            return None;
        }
        let controls = self.control_options(self.local_controls_console).0;
        let keys = self.ds_options(self.local_controls_console);
        let bound = |row: QuickRow| match row {
            QuickRow::LocalSwitch => keys.switch,
            QuickRow::LocalTouch => keys.touch.filter(|_| self.has_stylus()),
            _ => row.local_game_button().and_then(|button| controls.game(button)),
        };
        let mine = bound(row)?;
        let screens = |row: QuickRow| row.local_game_button().is_none();
        row.page()
            .iter()
            .copied()
            .filter(|r| *r != row && r.local_binds() && (screens(row) || screens(*r)))
            .find(|r| bound(*r) == Some(mine))
    }

    pub fn label_face(&self, row: QuickRow) -> Option<TexId> {
        Some(self.quick_menu_faces.as_ref()?.labels.get(row.index())?[0].0)
    }

    pub fn set_label_face(
        &mut self,
        row: QuickRow,
        faces: [(TexId, u32, u32); 2],
        cuts: slot_ui::LabelCuts,
    ) {
        let Some(all) = self.quick_menu_faces.as_mut() else {
            return;
        };
        if let (Some(label), Some(cut)) =
            (all.labels.get_mut(row.index()), all.label_cuts.get_mut(row.index()))
        {
            (*label, *cut) = (faces, cuts);
        }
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
        match row {
            QuickRow::LocalSwitch => self.ds_options(self.local_controls_console).switch,
            QuickRow::LocalTouch => self.ds_options(self.local_controls_console).touch,
            _ => self
                .control_options(self.local_controls_console)
                .0
                .game(row.local_game_button()?),
        }
    }

    pub(super) fn edit_local_binding(&mut self, row: QuickRow, binding: Option<Binding>) {
        self.edit_local_controls(|options| match (row, row.local_game_button()) {
            (_, Some(button)) => options.bind(button, binding),
            (QuickRow::LocalSwitch, _) => options.bind_switch(binding),
            _ => options.bind_touch(binding),
        });
    }

    pub(super) fn reset_local_controls(&mut self) {
        self.show_ds_as_set();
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
                QuickRow::LocalScope
                    | QuickRow::LocalLayout
                    | QuickRow::LocalScale
                    | QuickRow::LocalStick
                    | QuickRow::LocalDrawing
                    | QuickRow::LocalRumble
                    | QuickRow::RestoreLocalControls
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
            QuickRow::LocalLayout => self.step_ds_layout(true),
            QuickRow::LocalScale => self.flip_ds_fill(),
            QuickRow::LocalStick => self.flip_ds_stick(),
            QuickRow::LocalDrawing => self.flip_ds_drawing(),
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
