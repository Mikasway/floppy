use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::conf::RommConf;
use super::resume::{self, Kept};
use crate::server::RESERVE;
use crate::update::CONNECT_TIMEOUT;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK: usize = 64 * 1024;
const MAX_INTERVAL: u64 = 60;
const MAX_CODE: usize = 32;
const MAX_PATH: usize = 512;
const MAX_ID: usize = 128;
const SCOPES: [&str; 5] = [
    "devices.read",
    "devices.write",
    "roms.read",
    "assets.read",
    "assets.write",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub device_code: String,
    pub user_code: String,
    pub path: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Poll {
    Waiting,
    SlowDown,
    Denied,
    Expired,
    Paired { token: String, device_id: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Install {
    pub id: String,
    pub rom_id: u64,
    pub file_ids: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomFile {
    pub id: u64,
    pub file_name: String,
    /// In bytes, when the server says.
    pub size: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomInfo {
    pub platform_slug: String,
    pub fs_name: String,
    /// In bytes, when the server says.
    pub size: Option<u64>,
    pub files: Vec<RomFile>,
}

/// What a download may take of the card.
pub struct Room<'a> {
    pub max: u64,
    pub free: &'a dyn Fn() -> u64,
}

impl Room<'_> {
    /// Refuses a file of `len` bytes that is too big, or whose `more` bytes still to write would
    /// not leave the card its reserve.
    pub fn check(&self, len: u64, more: u64) -> Result<(), ApiError> {
        if len > self.max {
            return Err(ApiError::TooBig);
        }
        if (self.free)() < more.saturating_add(RESERVE) {
            return Err(ApiError::Write("no room".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cancel {
    own: Arc<AtomicBool>,
    halt: Arc<AtomicBool>,
}

impl Cancel {
    pub fn new(halt: Arc<AtomicBool>) -> Cancel {
        Cancel {
            own: Arc::default(),
            halt,
        }
    }

    pub fn set(&self) {
        self.own.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.own.load(Ordering::SeqCst) || self.halt.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done,
    AlreadyInstalled,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    Unauthorized,
    NotFound,
    Client(u16),
    Server(u16),
    /// No answer came.
    Offline,
    Cancelled,
    Truncated,
    /// An answer came, and could not be read, or not to its end.
    Dropped,
    TooBig,
    Write(String),
}

pub trait Api: Send {
    fn version(&self) -> Result<String, ApiError>;
    fn pair_start(&self, conf: &RommConf) -> Result<Pending, ApiError>;
    fn pair_poll(&self, device_code: &str) -> Result<Poll, ApiError>;
    fn enable_install(&self, device_id: &str, token: &str) -> Result<(), ApiError>;
    fn claim(&self) -> Result<Vec<Install>, ApiError>;
    fn device_exists(&self) -> Result<bool, ApiError>;
    fn rom(&self, id: u64) -> Result<RomInfo, ApiError>;
    fn download(
        &self,
        rom: u64,
        name: &str,
        file_ids: &[u64],
        to: &Path,
        room: &Room,
        cancel: &Cancel,
    ) -> Result<(), ApiError>;
    fn report(&self, id: &str, outcome: &Outcome) -> Result<(), ApiError>;
    fn delete_device(&self) -> Result<(), ApiError>;
}

pub fn version_ok(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next().and_then(|p| p.parse::<u64>().ok());
    if major.is_none() {
        return true;
    }
    let minor = parts.next().and_then(|p| p.parse::<u64>().ok());
    let patch = parts.next().and_then(|p| p.parse::<u64>().ok());
    match (major, minor, patch, parts.next()) {
        (Some(major), Some(minor), Some(_), None) => (major, minor) >= (5, 4),
        _ => false,
    }
}

pub fn status_error(status: u16) -> ApiError {
    match status {
        401 => ApiError::Unauthorized,
        404 => ApiError::NotFound,
        // Too slow or too many: the same request may pass later.
        408 | 429 => ApiError::Server(status),
        400..=499 => ApiError::Client(status),
        _ => ApiError::Server(status),
    }
}

pub fn parse_version(json: &str) -> Result<String, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    v["SYSTEM"]["VERSION"]
        .as_str()
        .map(str::to_string)
        .ok_or(ApiError::Server(200))
}

pub fn parse_pending(json: &str) -> Result<Pending, ApiError> {
    let unreadable = ApiError::Server(200);
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| unreadable.clone())?;
    let text = |key: &str| v[key].as_str().map(str::to_string);
    let pending = Pending {
        device_code: text("device_code").ok_or(unreadable.clone())?,
        user_code: text("user_code").ok_or(unreadable.clone())?,
        path: text("verification_path_complete").ok_or(unreadable.clone())?,
        interval: match &v["interval"] {
            serde_json::Value::Null => 5,
            given => given.as_u64().ok_or(unreadable.clone())?,
        },
        expires_in: v["expires_in"].as_u64().unwrap_or(600),
    };
    let sound = (1..=MAX_INTERVAL).contains(&pending.interval)
        && (1..=MAX_CODE).contains(&pending.user_code.chars().count())
        && pending.path.len() <= MAX_PATH
        && pending.path.starts_with('/');
    match sound {
        true => Ok(pending),
        false => Err(unreadable),
    }
}

pub fn parse_poll(status: u16, body: &str) -> Result<Poll, ApiError> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    match status {
        200 => {
            let token = v["access_token"].as_str().ok_or(ApiError::Server(200))?;
            let device_id = v["device_id"].as_str().ok_or(ApiError::Server(200))?;
            Ok(Poll::Paired {
                token: token.to_string(),
                device_id: device_id.to_string(),
            })
        }
        400 => match v["detail"].as_str() {
            Some("authorization_pending") => Ok(Poll::Waiting),
            Some("slow_down") => Ok(Poll::SlowDown),
            Some("access_denied") => Ok(Poll::Denied),
            Some("expired_token") => Ok(Poll::Expired),
            _ => Err(ApiError::Client(400)),
        },
        other => Err(status_error(other)),
    }
}

pub fn parse_installs(json: &str) -> Result<Vec<Install>, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    let list = v.as_array().ok_or(ApiError::Server(200))?;
    list.iter()
        .map(|item| {
            Ok(Install {
                id: item["id"]
                    .as_str()
                    .filter(|id| id.chars().count() <= MAX_ID)
                    .ok_or(ApiError::Server(200))?
                    .to_string(),
                rom_id: item["rom_id"].as_u64().ok_or(ApiError::Server(200))?,
                file_ids: item["file_ids"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|n| n.as_u64()).collect())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

pub fn parse_rom(json: &str) -> Result<RomInfo, ApiError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| ApiError::Server(200))?;
    Ok(RomInfo {
        platform_slug: v["platform_slug"]
            .as_str()
            .ok_or(ApiError::Server(200))?
            .to_string(),
        fs_name: v["fs_name"]
            .as_str()
            .ok_or(ApiError::Server(200))?
            .to_string(),
        size: v["fs_size_bytes"].as_u64(),
        files: v["files"]
            .as_array()
            .map(|files| {
                files
                    .iter()
                    .filter_map(|file| {
                        Some(RomFile {
                            id: file["id"].as_u64()?,
                            file_name: file["file_name"].as_str()?.to_string(),
                            size: file["file_size_bytes"].as_u64(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn bearer(token: Option<&str>) -> Option<String> {
    token.map(|t| format!("Bearer {t}"))
}

pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn content_path(rom: u64, name: &str, file_ids: &[u64]) -> String {
    let mut path = format!("/api/roms/{rom}/content/{}", percent_encode(name));
    if !file_ids.is_empty() {
        let ids: Vec<String> = file_ids.iter().map(u64::to_string).collect();
        path.push_str(&format!("?file_ids={}", ids.join(",")));
    }
    path
}

pub fn report_body(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Done => serde_json::json!({"status": "done"}),
        Outcome::AlreadyInstalled => serde_json::json!({"status": "already_installed"}),
        Outcome::Failed(reason) => serde_json::json!({"status": "failed", "reason": reason}),
    }
    .to_string()
}

pub fn device_name(model: Option<&str>) -> String {
    match model {
        Some(model) => format!("Floppy on {model}"),
        None => "Floppy".to_string(),
    }
}

pub fn pair_body(conf: &RommConf) -> String {
    serde_json::json!({
        "client_device_identifier": conf.client_id,
        "name": device_name(
            crate::baseos::var("BASEOS_MODEL")
                .and_then(|model| crate::server::model_name(&model))
                .as_deref(),
        ),
        "client": "slot",
        "platform": "linux",
        "client_version": crate::build_info::Build::current().version,
        "requested_scopes": SCOPES,
    })
    .to_string()
}

pub(super) struct HttpApi {
    agent: ureq::Agent,
    downloads: ureq::Agent,
    origin: String,
    device_id: Option<String>,
    token: Option<String>,
}

pub fn http_api(conf: &RommConf) -> Box<dyn Api> {
    http_api_within(conf, REPLY_TIMEOUT)
}

/// [`http_api`], with `reply` the longest a whole answer may take. A download has no such limit.
pub fn http_api_within(conf: &RommConf, reply: Duration) -> Box<dyn Api> {
    Box::new(client(conf, reply))
}

pub(super) fn client(conf: &RommConf, reply: Duration) -> HttpApi {
    let agent = |whole: Option<Duration>| -> ureq::Agent {
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(whole)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .http_status_as_error(false)
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
            .user_agent(format!(
                "floppy/{}",
                crate::build_info::Build::current().version
            ));
        if conf.self_signed {
            builder = builder.tls_config(
                ureq::tls::TlsConfig::builder()
                    .disable_verification(true)
                    .build(),
            );
        }
        builder.build().into()
    };
    HttpApi {
        agent: agent(Some(reply)),
        downloads: agent(None),
        origin: conf.origin(),
        device_id: conf.device_id.clone(),
        token: conf.token.clone(),
    }
}

pub(super) type Reply = ureq::http::Response<ureq::Body>;

impl HttpApi {
    fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }

    fn device(&self) -> Result<&str, ApiError> {
        self.device_id.as_deref().ok_or(ApiError::Unauthorized)
    }

    fn auth(&self, token: Option<&str>) -> Option<String> {
        bearer(token)
    }

    pub(super) fn get(&self, path: &str) -> Result<Reply, ApiError> {
        self.get_with(&self.agent, path, &[])
    }

    fn get_with(
        &self,
        agent: &ureq::Agent,
        path: &str,
        headers: &[(&str, &str)],
    ) -> Result<Reply, ApiError> {
        let mut req = agent.get(self.url(path));
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        if let Some(h) = self.auth(self.token.as_deref()) {
            req = req.header("Authorization", h);
        }
        req.call().map_err(unread)
    }

    pub(super) fn post_bytes(
        &self,
        path: &str,
        kind: &str,
        body: &[u8],
    ) -> Result<Reply, ApiError> {
        let mut req = self.agent.post(self.url(path)).header("Content-Type", kind);
        if let Some(h) = self.auth(self.token.as_deref()) {
            req = req.header("Authorization", h);
        }
        req.send(body).map_err(unread)
    }

    fn bodyless(&self, method: &str, path: &str) -> Result<Reply, ApiError> {
        let url = self.url(path);
        let header = self.auth(self.token.as_deref());
        let reply = match method {
            "DELETE" => {
                let mut req = self.agent.delete(url);
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.call()
            }
            _ => {
                let mut req = self.agent.post(url);
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send_empty()
            }
        };
        reply.map_err(unread)
    }

    fn with_json(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: String,
    ) -> Result<Reply, ApiError> {
        let url = self.url(path);
        let header = self.auth(token);
        let reply = match method {
            "PUT" => {
                let mut req = self
                    .agent
                    .put(url)
                    .header("Content-Type", "application/json");
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send(body)
            }
            _ => {
                let mut req = self
                    .agent
                    .post(url)
                    .header("Content-Type", "application/json");
                if let Some(h) = header {
                    req = req.header("Authorization", h);
                }
                req.send(body)
            }
        };
        reply.map_err(unread)
    }
}

/// Why no reply came of a request: nothing answered, or something did and it made no sense.
fn unread(error: ureq::Error) -> ApiError {
    use ureq::Error::{ConnectionFailed, HostNotFound, Io, Timeout};
    match error {
        Io(_) | Timeout(_) | HostNotFound | ConnectionFailed => ApiError::Offline,
        _ => ApiError::Dropped,
    }
}

pub(super) fn ok(reply: Reply) -> Result<Reply, ApiError> {
    match reply.status().as_u16() {
        200..=299 => Ok(reply),
        other => Err(status_error(other)),
    }
}

pub(super) fn text(mut reply: Reply) -> Result<String, ApiError> {
    reply
        .body_mut()
        .read_to_string()
        .map_err(|_| ApiError::Dropped)
}

impl Api for HttpApi {
    fn version(&self) -> Result<String, ApiError> {
        parse_version(&text(ok(self.get("/api/heartbeat")?)?)?)
    }

    fn pair_start(&self, conf: &RommConf) -> Result<Pending, ApiError> {
        let reply = self.with_json("POST", "/api/auth/device/init", None, pair_body(conf))?;
        parse_pending(&text(ok(reply)?)?)
    }

    fn pair_poll(&self, device_code: &str) -> Result<Poll, ApiError> {
        let body = serde_json::json!({"device_code": device_code}).to_string();
        let reply = self.with_json("POST", "/api/auth/device/token", None, body)?;
        let status = reply.status().as_u16();
        parse_poll(status, &text(reply)?)
    }

    fn enable_install(&self, device_id: &str, token: &str) -> Result<(), ApiError> {
        let body = r#"{"capabilities":{"remote_install":true}}"#.to_string();
        let path = format!("/api/devices/{device_id}");
        ok(self.with_json("PUT", &path, Some(token), body)?).map(|_| ())
    }

    fn claim(&self) -> Result<Vec<Install>, ApiError> {
        let path = format!("/api/devices/{}/installs/claim", self.device()?);
        parse_installs(&text(ok(self.bodyless("POST", &path)?)?)?)
    }

    fn device_exists(&self) -> Result<bool, ApiError> {
        let path = format!("/api/devices/{}", self.device()?);
        match ok(self.get(&path)?) {
            Ok(_) => Ok(true),
            Err(ApiError::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn rom(&self, id: u64) -> Result<RomInfo, ApiError> {
        parse_rom(&text(ok(self.get(&format!("/api/roms/{id}"))?)?)?)
    }

    fn download(
        &self,
        rom: u64,
        name: &str,
        file_ids: &[u64],
        to: &Path,
        room: &Room,
        cancel: &Cancel,
    ) -> Result<(), ApiError> {
        if cancel.is_set() {
            return Err(ApiError::Cancelled);
        }
        let path = content_path(rom, name, file_ids);
        let kept = Kept::read(to, &path);
        let range = kept.as_ref().map(|(_, from)| format!("bytes={from}-"));
        let validator = kept.as_ref().and_then(|(kept, _)| kept.validator());
        let asked = match (&range, validator) {
            (Some(range), Some(validator)) => {
                vec![("Range", range.as_str()), ("If-Range", validator)]
            }
            _ => Vec::new(),
        };
        let reply = self.get_with(&self.downloads, &path, &asked)?;
        let rest = match (reply.status().as_u16(), &kept) {
            (206, Some((kept, from))) if kept.goes_on(*from, reply.headers()) => Some(*from),
            // Not the rest of what is here: the next try starts over.
            (206, _) | (416, Some(_)) => {
                resume::forget(to);
                return Err(ApiError::Truncated);
            }
            _ => None,
        };
        let reply = ok(reply)?;
        let expected = match (&kept, rest) {
            (Some((kept, _)), Some(_)) => Some(kept.total()),
            _ => resume::length(reply.headers()),
        };
        let from = rest.unwrap_or(0);
        if rest.is_none() {
            // Before the room is looked at: it takes some.
            resume::forget(to);
        }
        if let Some(len) = expected {
            room.check(len, len - from)?;
        }
        let unwritten = |e: std::io::Error| ApiError::Write(e.to_string());
        let mut file = if rest.is_some() {
            let mut file = OpenOptions::new().write(true).open(to).map_err(unwritten)?;
            file.seek(SeekFrom::Start(from)).map_err(unwritten)?;
            file
        } else {
            let file = File::create(to).map_err(unwritten)?;
            if let Some(kept) = Kept::of(&path, expected, reply.headers()) {
                kept.write(to).map_err(unwritten)?;
            }
            file
        };
        let mut reader = reply.into_body().into_reader();
        let mut buf = vec![0u8; CHUNK];
        let mut total = from;
        loop {
            if cancel.is_set() {
                return Err(ApiError::Cancelled);
            }
            let n = match reader.read(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Err(ApiError::Truncated)
                }
                Err(_) => return Err(ApiError::Dropped),
            };
            if n == 0 {
                break;
            }
            total += n as u64;
            match expected {
                // The room was checked for the announced size only.
                Some(len) if total > len => {
                    resume::forget(to);
                    return Err(ApiError::Truncated);
                }
                Some(_) => {}
                None => room.check(total, n as u64)?,
            }
            file.write_all(&buf[..n])
                .map_err(|e| ApiError::Write(e.to_string()))?;
        }
        file.flush().map_err(|e| ApiError::Write(e.to_string()))?;
        match expected {
            Some(len) if total < len => Err(ApiError::Truncated),
            _ => Ok(()),
        }
    }

    fn report(&self, id: &str, outcome: &Outcome) -> Result<(), ApiError> {
        let path = format!("/api/devices/{}/installs/{id}", self.device()?);
        ok(self.with_json("PUT", &path, self.token.as_deref(), report_body(outcome))?).map(|_| ())
    }

    fn delete_device(&self) -> Result<(), ApiError> {
        let path = format!("/api/devices/{}", self.device()?);
        ok(self.bodyless("DELETE", &path)?).map(|_| ())
    }
}
