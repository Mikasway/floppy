use std::{collections::BTreeMap, io, path::Path};

use serde::{Deserialize, Serialize};
use slot_store::{Binding, Controls, GameButton, Platform};

pub(crate) const FILE: &str = "Config/game_controls.json";
const MAX_FILE: u64 = 1024 * 1024;

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Options {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    buttons: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rumble: Option<bool>,
}

impl Options {
    fn valid(&self) -> bool {
        self.buttons.iter().all(|(key, value)| {
            GameButton::ALL
                .into_iter()
                .any(|button| button.key() == key)
                && Binding::parse(value).is_some()
        })
    }

    pub fn bind(&mut self, button: GameButton, binding: Option<Binding>) {
        self.buttons
            .insert(button.key().into(), Binding::key(binding));
    }

    fn apply(&self, controls: &mut Controls, rumble: &mut bool) {
        for button in GameButton::ALL {
            if let Some(binding) = self
                .buttons
                .get(button.key())
                .and_then(|value| Binding::parse(value))
            {
                controls.set_game(button, binding);
            }
        }
        if let Some(on) = self.rumble {
            *rumble = on;
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct GameControls(BTreeMap<String, BTreeMap<String, Options>>);

impl GameControls {
    pub fn load(root: &Path) -> Self {
        Self::reload(root).unwrap_or_default()
    }

    pub fn reload(root: &Path) -> Option<Self> {
        match slot_store::plain_file::read(&root.join(FILE), MAX_FILE) {
            Ok(bytes) => {
                let settings: Self = Self(serde_json::from_slice(&bytes).ok()?);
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
        slot_store::atomic_write(
            &root.join(FILE),
            &serde_json::to_vec_pretty(&next.0).map_err(io::Error::other)?,
        )?;
        *self = next;
        Ok(())
    }
}
