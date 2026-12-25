use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use slot_store::{Cart, Scale, Shader, Stretch};

pub(crate) const FILE: &str = "Config/game_screen.json";

const MAX_FILE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Framing {
    Fit,
    Fill,
    Actual(Scale),
    Stretch(Stretch),
}

impl Framing {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "fit" => Some(Self::Fit),
            "fill" => Some(Self::Fill),
            _ => {
                let (kind, name) = value.split_once(':')?;
                match kind {
                    "actual" => Scale::parse(name).map(Self::Actual),
                    "stretch" => Stretch::parse(name).map(Self::Stretch),
                    _ => None,
                }
            }
        }
    }

    fn key(self) -> String {
        match self {
            Self::Fit => "fit".into(),
            Self::Fill => "fill".into(),
            Self::Actual(scale) => format!("actual:{}", scale.name()),
            Self::Stretch(stretch) => format!("stretch:{}", stretch.name()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GameScreen {
    pub shader: Option<Shader>,
    pub framing: Option<Framing>,
}

#[derive(Default)]
pub(crate) struct GameScreens(BTreeMap<String, BTreeMap<String, GameScreen>>);

impl GameScreens {
    pub fn load(root: &Path) -> Self {
        std::fs::read(root.join(FILE)).ok().and_then(|body| Self::parse(&body)).unwrap_or_default()
    }

    /// As [`load`](Self::load), but `None` when the file is there and does not read.
    pub fn reload(root: &Path) -> Option<Self> {
        match slot_store::plain_file::read(&root.join(FILE), MAX_FILE) {
            Ok(body) => Self::parse(&body),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Self::default()),
            Err(_) => None,
        }
    }

    fn parse(body: &[u8]) -> Option<Self> {
        let rows: BTreeMap<String, BTreeMap<String, [String; 2]>> = serde_json::from_slice(body).ok()?;
        Some(Self(rows.into_iter().map(|(platform, games)| {
            let games = games.into_iter().map(|(stem, row)| (stem, GameScreen {
                shader: Shader::parse(&row[0]),
                framing: Framing::parse(&row[1]),
            })).collect();
            (platform, games)
        }).collect()))
    }

    pub fn get(&self, cart: &Cart) -> GameScreen {
        self.0.get(cart.platform.dir_name())
            .and_then(|games| games.get(&cart.stem))
            .copied().unwrap_or_default()
    }

    pub fn write(&mut self, root: Option<&Path>, cart: &Cart, screen: GameScreen) -> io::Result<()> {
        let key = cart.platform.dir_name().to_owned();
        let mut updated = self.0.clone();
        let games = updated.entry(key.clone()).or_default();
        if screen == GameScreen::default() {
            games.remove(&cart.stem);
            if games.is_empty() {
                updated.remove(&key);
            }
        } else {
            games.insert(cart.stem.clone(), screen);
        }
        if let Some(root) = root {
            let rows: BTreeMap<_, BTreeMap<_, _>> = updated.iter().map(|(platform, games)| {
                let games = games.iter().map(|(stem, screen)| (stem, [
                    screen.shader.map_or("", Shader::name).to_owned(),
                    screen.framing.map_or_else(String::new, Framing::key),
                ])).collect();
                (platform, games)
            }).collect();
            let body = serde_json::to_vec_pretty(&rows).map_err(io::Error::other)?;
            slot_store::atomic_write(&root.join(FILE), &body)?;
        }
        self.0 = updated;
        Ok(())
    }
}
