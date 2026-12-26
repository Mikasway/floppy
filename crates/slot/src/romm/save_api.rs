//! The requests about saves. They need rights a pairing made before them does not have.

use super::api::{client, ok, percent_encode, text, ApiError, HttpApi};
use super::conf::RommConf;

/// The slot of the game's saves on the server that holds those of Floppy, and nothing else: other
/// programs share theirs, and do not all write a save the same way.
const SLOT: &str = "floppy";
const EMULATOR: &str = "floppy";

pub trait SaveApi: Send {
    /// Whether the pairing lets saves be read.
    fn allowed(&self) -> Result<bool, ApiError>;
    /// Adds a version of the save, and says its id there. No other is replaced.
    fn send(&self, rom_id: u64, name: &str, sav: &[u8]) -> Result<u64, ApiError>;
}

pub fn http_save_api(conf: &RommConf) -> Box<dyn SaveApi> {
    Box::new(client(conf, super::api::REPLY_TIMEOUT))
}

pub fn send_path(rom_id: u64) -> String {
    format!(
        "/api/saves?rom_id={rom_id}&slot={}&emulator={}",
        percent_encode(SLOT),
        percent_encode(EMULATOR)
    )
}

/// The form with the file `saveFile` in it, and its content type.
pub fn form(name: &str, sav: &[u8]) -> (String, Vec<u8>) {
    // Drawn from what it goes around, so not in it.
    let print = crate::save_shelter::print(sav);
    let boundary = format!("floppy-{}", crate::sync::proto::hex(&print[..16]));
    let name = name
        .replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"saveFile\"; filename=\"{name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(sav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

impl SaveApi for HttpApi {
    fn allowed(&self) -> Result<bool, ApiError> {
        match ok(self.get("/api/saves/identifiers")?) {
            Ok(_) => Ok(true),
            Err(ApiError::Client(403)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn send(&self, rom_id: u64, name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let (kind, body) = form(name, sav);
        let reply = text(ok(self.post_bytes(&send_path(rom_id), &kind, &body)?)?)?;
        let v: serde_json::Value = serde_json::from_str(&reply).unwrap_or_default();
        v["id"].as_u64().ok_or(ApiError::Server(200))
    }
}
