use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::md5;

#[derive(Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    pub enabled: bool,
    pub username: String,
    pub token: String,
    pub password: String,
}

impl Config {
    pub fn read(path: &Path) -> Result<Self, &'static str> {
        let text = std::fs::read_to_string(path).map_err(|_| "Cannot read achievement config")?;
        // TOML diagnostics include source lines, which may contain credentials.
        toml::from_str(&text).map_err(|_| "Invalid achievement config")
    }

    /// Rewrites the config with the account's token in place of its password: the password is
    /// never kept once it has logged in.
    pub fn remember(path: &Path, username: &str, token: &str) -> Result<(), String> {
        let text = format!(
            "# RetroAchievements (softcore). Written by Floppy after logging in:\n\
             # the password is never stored, only the account's token.\n\
             enabled = true\nusername = {}\ntoken = {}\n",
            toml_string(username),
            toml_string(token)
        );
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|_| "Cannot create the config folder")?;
        }
        slot_store::atomic_write(path, text.as_bytes())
            .map_err(|_| "Cannot save achievement config")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

/// A TOML basic string.
fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An account's folder: the MD5 of its lowercased name, so the name itself is not on the card.
pub(crate) fn account_dir(root: &Path, username: &str) -> PathBuf {
    let account = format!("{:x}", md5::compute(username.to_lowercase()));
    root.join("Saves/RetroAchievements").join(account)
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Auth {
    pub username: String,
    pub token: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Achievement {
    #[serde(rename = "BadgeName", default)]
    pub badge: String,
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Description")]
    pub description: String,
    #[serde(rename = "Points")]
    pub points: u32,
    #[serde(rename = "Flags")]
    pub flags: u32,
    #[serde(rename = "MemAddr")]
    pub definition: String,
}

fn nullable_string<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// The id the server gives its own warnings ("Unknown Emulator", "Unsupported Game Version"),
/// slipped among the achievements of every game. No player earns them: they are left out.
const SERVER_WARNING: u32 = 101_000_001;

fn earnable<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Achievement>, D::Error> {
    let mut all = Vec::<Achievement>::deserialize(deserializer)?;
    all.retain(|a| a.id != SERVER_WARNING);
    Ok(all)
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Game {
    #[serde(
        rename = "RichPresencePatch",
        default,
        deserialize_with = "nullable_string"
    )]
    pub presence: String,
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "ConsoleID")]
    pub console: u32,
    #[serde(rename = "Title")]
    pub title: String,
    // Official game/mastery icon, distinct from individual achievement badges.
    // Defaults for previously cached PatchData created before this version.
    #[serde(rename = "ImageIcon", default, deserialize_with = "nullable_string")]
    pub image_icon: String,
    #[serde(rename = "Achievements", deserialize_with = "earnable")]
    pub achievements: Vec<Achievement>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Unlock {
    pub id: u32,
    pub hash: String,
    pub earned_at: u64,
    pub synced: bool,
}

/// Confirmed records are retained to suppress repeated unlocks after an offline restart.
/// One account owns a ledger. A token is never copied into an unlock or game cache.
pub(crate) struct Store {
    pub dir: PathBuf,
    pub unlocks: BTreeMap<u32, Unlock>,
}

impl Store {
    pub fn open(root: &Path, username: &str) -> Result<Self, String> {
        let dir = account_dir(root, username);
        std::fs::create_dir_all(&dir).map_err(|_| "Cannot create achievement cache")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let path = dir.join("unlocks.json");
        // A broken ledger is an error, never an empty ledger that overwrites unsynced awards.
        let unlocks = if path.exists() {
            read(&path)?
        } else {
            BTreeMap::new()
        };
        Ok(Self { dir, unlocks })
    }

    pub fn record(&mut self, unlock: Unlock) -> Result<bool, String> {
        if self.unlocks.contains_key(&unlock.id) {
            return Ok(false);
        }
        let id = unlock.id;
        self.unlocks.insert(id, unlock);
        if let Err(e) = self.save() {
            self.unlocks.remove(&id);
            return Err(e);
        }
        Ok(true)
    }

    pub fn ack(&mut self, id: u32) -> Result<(), String> {
        let was_synced = self.unlocks.get(&id).is_some_and(|u| u.synced);
        if let Some(unlock) = self.unlocks.get_mut(&id) {
            unlock.synced = true;
        }
        if let Err(e) = self.save() {
            if let Some(unlock) = self.unlocks.get_mut(&id) {
                unlock.synced = was_synced;
            }
            return Err(e);
        }
        Ok(())
    }

    fn save(&self) -> Result<(), String> {
        write(&self.dir.join("unlocks.json"), &self.unlocks)
    }
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let file = std::fs::File::open(path).map_err(|_| "Cannot read achievement data")?;
    serde_json::from_reader(file).map_err(|_| "Invalid achievement data".into())
}

pub(crate) fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| "Cannot encode achievement data")?;
    slot_store::atomic_write(path, &bytes).map_err(|_| "Cannot save achievement data")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // FAT cards may not support Unix permissions. No credentials are ever logged.
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
