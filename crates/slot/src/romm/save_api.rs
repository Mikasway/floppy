//! The requests about saves. They need rights a pairing made before them does not have.

use std::io::Read;

use super::api::{client, ok, percent_encode, text, ApiError, HttpApi, Reply};
use super::conf::RommConf;
use super::save_pack;
use super::save_place::Kind;
use crate::sync::files::{day_start, MAX_FILE};

/// The slot of the game's saves on the server that holds those of Floppy, and nothing else: other
/// programs share theirs, and do not all write a save the same way.
const SLOT: &str = "floppy";

/// A version of a save on the server, with what it takes to check it once here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub id: u64,
    pub size: u64,
    pub md5: String,
    /// When the server got it, in unix seconds.
    pub at: u64,
}

#[derive(Debug, Default)]
pub struct Listed {
    /// The newest one Floppy sent. One that could not be checked is as if it were not there.
    pub version: Option<Version>,
    /// The server's own date.
    pub now: Option<u64>,
}

pub trait SaveApi: Send {
    /// Whether the pairing lets saves be read.
    fn allowed(&self) -> Result<bool, ApiError>;
    fn newest(&self, rom_id: u64, kind: Kind) -> Result<Listed, ApiError>;
    /// What a version holds: all of it, or [`ApiError::Truncated`].
    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError>;
    /// Adds a version of the save, and says its id there. No other is replaced.
    fn send(&self, rom_id: u64, kind: Kind, name: &str, sav: &[u8]) -> Result<u64, ApiError>;
}

pub fn http_save_api(conf: &RommConf) -> Box<dyn SaveApi> {
    Box::new(client(conf, super::api::REPLY_TIMEOUT))
}

pub fn send_path(rom_id: u64, kind: Kind) -> String {
    format!(
        "/api/saves?rom_id={rom_id}&slot={}&emulator={}",
        percent_encode(SLOT),
        percent_encode(kind.label())
    )
}

fn version(v: &serde_json::Value, rom_id: u64, kind: Kind) -> Option<Version> {
    let ours = v["rom_id"].as_u64() == Some(rom_id)
        && v["slot"].as_str() == Some(SLOT)
        && v["emulator"].as_str() == Some(kind.label())
        && v["missing_from_fs"].as_bool() != Some(true);
    let version = Version {
        id: v["id"].as_u64()?,
        size: v["file_size_bytes"].as_u64()?,
        md5: v["content_hash"].as_str()?.to_ascii_lowercase(),
        at: iso_date(v["updated_at"].as_str()?)?,
    };
    let hex = version.md5.len() == 32 && version.md5.bytes().all(|b| b.is_ascii_hexdigit());
    (ours && hex && version.size <= MAX_FILE).then_some(version)
}

/// Unix seconds of `2026-01-31T12:34:56.789Z`, which RomM gives in UTC only.
pub(super) fn iso_date(text: &str) -> Option<u64> {
    let (day, time) = text.split_once('T')?;
    let zone = time.trim_start_matches(|c: char| c.is_ascii_digit() || ":.".contains(c));
    let utc = matches!(zone, "" | "Z" | "+00:00");
    utc.then_some(day_start(day)? + clock(time.get(..8)?)?)
}

/// Unix seconds of a `Date` header, `Sat, 31 Jan 2026 12:34:56 GMT`.
pub fn http_date(text: &str) -> Option<u64> {
    const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let [_, day, month, year, time, "GMT"] = text.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let month = (month.len() == 3).then(|| MONTHS.find(month))?? / 3 + 1;
    Some(day_start(&format!("{year}-{month:02}-{day}"))? + clock(time)?)
}

/// Seconds into the day of `12:34:56`.
fn clock(time: &str) -> Option<u64> {
    let parts: Vec<u64> = time.split(':').map_while(|p| p.parse().ok()).collect();
    match parts[..] {
        [h, m, s] if h < 24 && m < 60 && s <= 60 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

/// The form with the file `saveFile` in it, and its content type.
pub fn form(name: &str, sav: &[u8]) -> (String, Vec<u8>) {
    form_of("saveFile", name, sav)
}

/// [`form`], for the file called `field`.
pub(super) fn form_of(field: &str, name: &str, sav: &[u8]) -> (String, Vec<u8>) {
    // Drawn from what it goes around, so not in it.
    let print = crate::save_shelter::print(sav);
    let boundary = format!("floppy-{}", crate::sync::proto::hex(&print[..16]));
    let name = name
        .replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(sav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// The body of `reply`, told to be of `size` bytes.
pub(super) fn read_whole(reply: Reply, size: u64) -> Result<Vec<u8>, ApiError> {
    let body = reply.into_body().into_reader();
    let mut all = Vec::new();
    // One byte more tells a longer one, and no more of it is waited for.
    match body.take(size + 1).read_to_end(&mut all) {
        Ok(_) => Ok(all),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(ApiError::Truncated),
        Err(_) => Err(ApiError::Dropped),
    }
}

impl SaveApi for HttpApi {
    fn allowed(&self) -> Result<bool, ApiError> {
        match ok(self.get("/api/saves/identifiers")?) {
            Ok(_) => Ok(true),
            Err(ApiError::Client(403)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn newest(&self, rom_id: u64, kind: Kind) -> Result<Listed, ApiError> {
        let path = format!("/api/saves?rom_id={rom_id}&slot={}", percent_encode(SLOT));
        let reply = ok(self.get(&path)?)?;
        let date = reply.headers().get("date").and_then(|d| d.to_str().ok());
        let now = date.and_then(http_date);
        let v: serde_json::Value = serde_json::from_str(&text(reply)?).unwrap_or_default();
        let all = v.as_array().ok_or(ApiError::Server(200))?;
        let known = all.iter().filter_map(|v| version(v, rom_id, kind));
        let version = known.max_by_key(|v| (v.at, v.id));
        Ok(Listed { version, now })
    }

    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError> {
        let reply = ok(self.get(&format!("/api/saves/{}/content", version.id))?)?;
        let sav = read_whole(reply, version.size)?;
        let whole = sav.len() as u64 == version.size
            && (slot_achievements::md5_hex(&sav) == version.md5
                // The server hashes what a zip holds, and not the zip.
                || save_pack::unpack(&sav).is_some_and(|all| save_pack::md5(&all) == version.md5))
            // Floppy sends none packed: the game would read something else than these bytes.
            && !sav.starts_with(crate::rzip::MAGIC);
        whole.then_some(sav).ok_or(ApiError::Truncated)
    }

    fn send(&self, rom_id: u64, kind: Kind, name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let (form_type, body) = form(name, sav);
        let reply = text(ok(self.post_bytes(&send_path(rom_id, kind), &form_type, &body)?)?)?;
        let v: serde_json::Value = serde_json::from_str(&reply).unwrap_or_default();
        v["id"].as_u64().ok_or(ApiError::Server(200))
    }
}
