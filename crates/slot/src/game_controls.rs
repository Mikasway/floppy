use std::{collections::BTreeMap, io, path::Path};

use slot_store::{Binding, Controls, Device, GameButton, Platform};

use crate::ds_screens::Shown;

pub(crate) const FILE: &str = "Config/game_controls.json";
const MAX_FILE: u64 = 1024 * 1024;

const DS_SCREENS: &str = "ds_screens";
const DS_FILL: &str = "ds_fill";
const DS_SKIP_DRAWING: &str = "ds_skip_drawing";
const DS_STICK: &str = "ds_stick";
const DS_SWITCH: &str = "ds_switch";
const DS_TOUCH: &str = "ds_touch";

/// What a DS game takes on a console with one panel, beside its own buttons.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct DsKeys {
    pub shown: Shown,
    /// A screen shown alone takes the whole panel, out of its shape.
    pub fill: bool,
    /// The left stick moves the character, in a game the core has a code for.
    pub stick: bool,
    pub skip_drawing: bool,
    pub switch: Option<Binding>,
    pub touch: Option<Binding>,
}

impl Default for DsKeys {
    fn default() -> Self {
        DsKeys {
            shown: Shown::default(),
            fill: false,
            stick: true,
            skip_drawing: true,
            switch: Binding::plain(Device::L2),
            touch: Binding::plain(Device::R2),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Options(BTreeMap<String, String>);

impl Options {
    fn valid(&self) -> bool {
        self.0.iter().all(|(key, value)| {
            if matches!(key.as_str(), "rumble" | DS_FILL | DS_STICK | DS_SKIP_DRAWING) {
                matches!(value.as_str(), "on" | "off")
            } else if key == DS_SCREENS {
                Shown::parse(value).is_some()
            } else {
                (GameButton::ALL.into_iter().any(|button| button.key() == key)
                    || matches!(key.as_str(), DS_SWITCH | DS_TOUCH))
                    && Binding::parse(value).is_some_and(|binding| {
                        binding.is_none_or(|b| {
                            matches!(b.modifier, None | Some(slot_store::Modifier::Menu))
                        })
                    })
            }
        })
    }

    pub fn bind(&mut self, button: GameButton, binding: Option<Binding>) {
        self.0.insert(button.key().into(), Binding::key(binding));
    }

    pub fn set_shown(&mut self, shown: Shown) {
        self.0.insert(DS_SCREENS.into(), shown.key().into());
    }

    pub fn set_fill(&mut self, on: bool) {
        self.0.insert(DS_FILL.into(), if on { "on" } else { "off" }.into());
    }

    pub fn set_skip_drawing(&mut self, on: bool) {
        self.0.insert(DS_SKIP_DRAWING.into(), if on { "on" } else { "off" }.into());
    }

    pub fn set_stick(&mut self, on: bool) {
        self.0.insert(DS_STICK.into(), if on { "on" } else { "off" }.into());
    }

    pub fn bind_switch(&mut self, binding: Option<Binding>) {
        self.0.insert(DS_SWITCH.into(), Binding::key(binding));
    }

    pub fn bind_touch(&mut self, binding: Option<Binding>) {
        self.0.insert(DS_TOUCH.into(), Binding::key(binding));
    }

    pub fn set_rumble(&mut self, on: bool) {
        self.0
            .insert("rumble".into(), if on { "on" } else { "off" }.into());
    }

    fn apply(&self, controls: &mut Controls, rumble: &mut bool) {
        for button in GameButton::ALL {
            if let Some(binding) = self
                .0
                .get(button.key())
                .and_then(|value| Binding::parse(value))
            {
                controls.set_game(button, binding);
            }
        }
        if let Some(on) = self.0.get("rumble") {
            *rumble = on == "on";
        }
    }

    fn apply_ds(&self, keys: &mut DsKeys) {
        if let Some(shown) = self.0.get(DS_SCREENS).and_then(|v| Shown::parse(v)) {
            keys.shown = shown;
        }
        if let Some(fill) = self.0.get(DS_FILL) {
            keys.fill = fill == "on";
        }
        if let Some(skip) = self.0.get(DS_SKIP_DRAWING) {
            keys.skip_drawing = skip == "on";
        }
        if let Some(stick) = self.0.get(DS_STICK) {
            keys.stick = stick == "on";
        }
        let binding = |key| self.0.get(key).and_then(|v: &String| Binding::parse(v));
        if let Some(switch) = binding(DS_SWITCH) {
            keys.switch = switch;
        }
        if let Some(touch) = binding(DS_TOUCH) {
            keys.touch = touch;
        }
    }
}

type Settings = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;
#[derive(Clone, Default)]
pub(crate) struct GameControls(BTreeMap<String, BTreeMap<String, Options>>);

impl GameControls {
    pub fn load(root: &Path) -> Self {
        Self::reload(root).unwrap_or_default()
    }

    pub fn reload(root: &Path) -> Option<Self> {
        match slot_store::plain_file::read(&root.join(FILE), MAX_FILE) {
            Ok(bytes) => {
                let raw: Settings = serde_json::from_slice(&bytes).ok()?;
                let settings = Self(
                    raw.into_iter()
                        .map(|(platform, games)| {
                            (
                                platform,
                                games
                                    .into_iter()
                                    .map(|(stem, options)| (stem, Options(options)))
                                    .collect(),
                            )
                        })
                        .collect(),
                );
                settings
                    .0
                    .values()
                    .flat_map(|games| games.values())
                    .all(Options::valid)
                    .then_some(settings)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Self::default()),
            Err(_) => None,
        }
    }

    pub fn own(&self, platform: Platform, stem: &str) -> Option<&Options> {
        self.0.get(platform.dir_name())?.get(stem)
    }

    pub fn effective(
        &self,
        platform: Platform,
        stem: &str,
        mut controls: Controls,
        mut rumble: bool,
    ) -> (Controls, bool) {
        if let Some(console) = self.own(platform.hardware(), "") {
            console.apply(&mut controls, &mut rumble);
        }
        if !stem.is_empty() {
            if let Some(game) = self.own(platform, stem) {
                game.apply(&mut controls, &mut rumble);
            }
        }
        (controls, rumble)
    }

    pub fn ds_keys(&self, platform: Platform, stem: &str) -> DsKeys {
        let mut keys = DsKeys::default();
        if let Some(console) = self.own(platform.hardware(), "") {
            console.apply_ds(&mut keys);
        }
        if let Some(game) = self.own(platform, stem).filter(|_| !stem.is_empty()) {
            game.apply_ds(&mut keys);
        }
        keys
    }

    pub fn write(
        &mut self,
        root: &Path,
        platform: Platform,
        stem: &str,
        settings: Options,
    ) -> io::Result<()> {
        let _one = crate::save_backup::exclusive();
        // Keep an unreadable or newer file on the card, and keep playing with defaults.
        let mut next =
            Self::reload(root).ok_or_else(|| io::Error::other("unreadable game controls"))?;
        let games = next.0.entry(platform.dir_name().into()).or_default();
        if settings == Options::default() {
            games.remove(stem);
        } else {
            games.insert(stem.into(), settings);
        }
        next.0.retain(|_, games| !games.is_empty());
        let path = root.join(FILE);
        let raw: BTreeMap<_, BTreeMap<_, _>> = next
            .0
            .iter()
            .map(|(platform, games)| {
                (
                    platform,
                    games
                        .iter()
                        .map(|(stem, options)| (stem, &options.0))
                        .collect(),
                )
            })
            .collect();
        if path.is_file() {
            slot_store::atomic_copy(&path, &path.with_extension("before.json"))?;
        }
        slot_store::atomic_write(
            &root.join(FILE),
            &serde_json::to_vec_pretty(&raw).map_err(io::Error::other)?,
        )?;
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_store::Device;

    #[test]
    fn overrides_reach_the_game_mask_without_changing_general_controls() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("Config")).unwrap();
        let mut settings = GameControls::default();
        let mut console = Options::default();
        console.bind(GameButton::A, Binding::plain(Device::L1));
        console.set_rumble(false);
        settings
            .write(root.path(), Platform::Gba, "", console)
            .unwrap();
        let mut game = Options::default();
        game.bind(GameButton::A, Binding::plain(Device::R1));
        game.bind(GameButton::B, None);
        settings
            .write(root.path(), Platform::Gba, "Emerald", game)
            .unwrap();

        let general = Controls::default();
        let (controls, rumble) =
            GameControls::load(root.path()).effective(Platform::Gba, "Emerald", general, true);
        let mut pad = crate::input::Pad::default();
        pad.apply(slot_input::Action::GbaDown(slot_input::Btn::R1));
        pad.apply(slot_input::Action::GbaDown(slot_input::Btn::B));
        assert_eq!(
            pad.mask(&controls).0 & (slot_retro::ButtonMask::A | slot_retro::ButtonMask::B),
            slot_retro::ButtonMask::A
        );
        assert!(!rumble);
        assert_eq!(general.game(GameButton::A), Binding::plain(Device::A));
        let (other, _) = settings.effective(Platform::Gba, "Other", general, true);
        assert_eq!(other.game(GameButton::A), Binding::plain(Device::L1));
        let (other_console, _) = settings.effective(Platform::Gb, "Emerald", general, true);
        assert_eq!(other_console.game(GameButton::A), Binding::plain(Device::A));

        std::fs::write(
            root.path().join(FILE),
            br#"{"GBA":{"Emerald":{"a":"unknown"}}}"#,
        )
        .unwrap();
        assert_eq!(
            GameControls::load(root.path()).effective(Platform::Gba, "Emerald", general, true),
            (general, true)
        );
    }
}
