//! The requests about states. The rights are those of the saves.

use std::time::Duration;

use super::api::{client, ok, percent_encode, text, ApiError, HttpApi};
use super::conf::RommConf;
use super::save_api::{form_of, iso_date, read_whole};

/// The longest a whole answer may take: a state is much larger than a save.
const TIMEOUT: Duration = Duration::from_secs(120);

/// A state on the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub id: u64,
    pub name: String,
    pub size: u64,
    /// When the server got it, in unix seconds.
    pub at: u64,
}

pub trait StateApi: Send {
    /// The states of a game under `label`, and no other.
    fn list(&self, rom_id: u64, label: &str) -> Result<Vec<There>, ApiError>;
    /// What a state holds: as many bytes as the list said, or [`ApiError::Truncated`].
    fn content(&self, there: &There) -> Result<Vec<u8>, ApiError>;
    /// Sends a state. The one of that name goes.
    fn send(&self, rom_id: u64, label: &str, name: &str, state: &[u8]) -> Result<(), ApiError>;
}

pub fn http_state_api(conf: &RommConf) -> Box<dyn StateApi> {
    Box::new(client(conf, TIMEOUT))
}

fn there(v: &serde_json::Value, rom_id: u64, label: &str) -> Option<There> {
    let ours = v["rom_id"].as_u64() == Some(rom_id)
        && v["emulator"].as_str() == Some(label)
        && v["missing_from_fs"].as_bool() != Some(true);
    ours.then_some(())?;
    Some(There {
        id: v["id"].as_u64()?,
        name: v["file_name"].as_str()?.to_string(),
        size: v["file_size_bytes"].as_u64()?,
        at: iso_date(v["updated_at"].as_str()?)?,
    })
}

impl StateApi for HttpApi {
    fn list(&self, rom_id: u64, label: &str) -> Result<Vec<There>, ApiError> {
        let reply = text(ok(self.get(&format!("/api/states?rom_id={rom_id}"))?)?)?;
        let v: serde_json::Value = serde_json::from_str(&reply).unwrap_or_default();
        let all = v.as_array().ok_or(ApiError::Server(200))?;
        Ok(all.iter().filter_map(|v| there(v, rom_id, label)).collect())
    }

    fn content(&self, there: &There) -> Result<Vec<u8>, ApiError> {
        let reply = ok(self.get(&format!("/api/states/{}/content", there.id))?)?;
        let state = read_whole(reply, there.size)?;
        let whole = state.len() as u64 == there.size;
        whole.then_some(state).ok_or(ApiError::Truncated)
    }

    fn send(&self, rom_id: u64, label: &str, name: &str, state: &[u8]) -> Result<(), ApiError> {
        let (form_type, body) = form_of("stateFile", name, state);
        let label = percent_encode(label);
        let path = format!("/api/states?rom_id={rom_id}&emulator={label}");
        ok(self.post_bytes(&path, &form_type, &body)?).map(|_| ())
    }
}
