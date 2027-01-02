use std::io::{self, Read};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
#[cfg(test)]
use std::{collections::BTreeMap, sync::Mutex};

use serde_json::{json, Value};
use ureq::{http::Uri, SendBody};

/// How long a request without a body may take.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 20 });

/// The slowest link a file is still sent over: this much each second.
const SLOWEST: u64 = 256 << 10;
/// How soon a stopped copy lets go of a request.
const LET_GO: Duration = Duration::from_millis(50);

fn allowance(bytes: usize) -> Duration {
    PATIENCE + Duration::from_secs((bytes as u64).div_ceil(SLOWEST))
}

/// A file on its way out. It ends in an error once the copy has let go of it.
struct Outgoing {
    data: io::Cursor<Vec<u8>>,
    dropped: Arc<AtomicBool>,
}

impl Read for Outgoing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.dropped.load(Ordering::Relaxed) {
            return Err(io::Error::other("copy stopped"));
        }
        self.data.read(buf)
    }
}

/// The tests' servers, by the private address they stand for.
#[cfg(test)]
pub(super) static STAND_IN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub(super) struct Settings {
    pub address: String,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Address,
    Credentials,
    Full,
    Unreachable,
    Refused,
    /// The NAS answers, and lets this login write nothing.
    ReadOnly,
    /// The NAS made the folder, then could not keep the file: most often it is full.
    Store,
    Card,
    Limit,
    Interrupted,
}

impl Fault {
    const ALL: [Self; 10] = [
        Self::Address,
        Self::Credentials,
        Self::Full,
        Self::Unreachable,
        Self::Refused,
        Self::ReadOnly,
        Self::Store,
        Self::Card,
        Self::Limit,
        Self::Interrupted,
    ];

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.code() == code)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::Credentials => "credentials",
            Self::Full => "full",
            Self::Unreachable => "unreachable",
            Self::Refused => "refused",
            Self::ReadOnly => "readonly",
            Self::Store => "store",
            Self::Card => "card",
            Self::Limit => "limit",
            Self::Interrupted => "interrupted",
        }
    }
}

fn private(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_unique_local(),
        Err(_) => false,
    }
}

impl Settings {
    pub fn parse(json: &Value) -> Result<Self, Fault> {
        let map = json
            .as_object()
            .filter(|map| map.len() == 3)
            .ok_or(Fault::Address)?;
        let field = |key| {
            map.get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or(Fault::Address)
        };
        let settings = Self {
            address: field("address")?,
            username: field("username")?,
            password: field("password")?,
        };
        settings.valid()?;
        Ok(settings)
    }

    pub fn json(&self) -> Value {
        json!({ "address": self.address, "username": self.username, "password": self.password })
    }

    pub fn valid(&self) -> Result<(), Fault> {
        let uri: Uri = self.address.parse().map_err(|_| Fault::Address)?;
        let host = uri.host().ok_or(Fault::Address)?;
        if self.address.len() > 1024
            || self.address.contains(['@', '?', '#', '\\'])
            || self
                .address
                .bytes()
                .any(|b| b.is_ascii_control() || b == b' ')
            || uri.path().split('/').any(|p| {
                matches!(p, "." | "..")
                    || p.to_ascii_lowercase().contains("%2e")
                    || p.to_ascii_lowercase().contains("%2f")
                    || p.to_ascii_lowercase().contains("%5c")
            })
            || !match uri.scheme_str() {
                Some("https") => true,
                Some("http") => private(host),
                _ => false,
            }
        {
            return Err(Fault::Address);
        }
        if self.username.contains(':')
            || self.username.len() > 256
            || self.password.len() > 512
            || self
                .username
                .chars()
                .chain(self.password.chars())
                .any(char::is_control)
        {
            return Err(Fault::Credentials);
        }
        Ok(())
    }
}

pub(super) struct Dav {
    agent: ureq::Agent,
    base: String,
    auth: Option<String>,
}

impl Dav {
    pub fn new(settings: &Settings) -> Self {
        let base = settings.address.trim_end_matches('/').to_owned();
        #[cfg(test)]
        let base = super::lock(&STAND_IN).get(&base).cloned().unwrap_or(base);
        Self {
            agent: ureq::Agent::config_builder()
                .allow_non_standard_methods(true)
                .http_status_as_error(false)
                .max_redirects(0)
                .proxy(None)
                .timeout_connect(Some(Duration::from_secs(3)))
                .timeout_per_write(Some(PATIENCE))
                .build()
                .into(),
            base,
            auth: (!settings.username.is_empty() || !settings.password.is_empty())
                .then(|| basic(&format!("{}:{}", settings.username, settings.password))),
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        dest: Option<&str>,
        body: Vec<u8>,
        within: Duration,
        stopped: &dyn Fn() -> bool,
    ) -> Result<u16, Fault> {
        let url = format!("{}/{}", self.base, path);
        let mut req = ureq::http::Request::builder().method(method).uri(url);
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        if method == "PUT" {
            req = req
                .header("If-None-Match", "*")
                .header("Content-Length", body.len());
        }
        if method == "PROPFIND" {
            req = req.header("Depth", "0");
        }
        if let Some(dest) = dest {
            req = req
                .header("Destination", format!("{}/{}", self.base, dest))
                .header("Overwrite", "F");
        }
        // On its own thread: a silent NAS would hold a stopped copy until the time is up, and
        // the game that stopped it may close slot before the card says where the copy was.
        let (send, answer) = mpsc::channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let (agent, put) = (self.agent.clone(), method == "PUT");
        let outgoing = Outgoing {
            data: io::Cursor::new(body),
            dropped: dropped.clone(),
        };
        std::thread::Builder::new()
            .name("nas-send".into())
            .spawn(move || {
                let body = match put {
                    true => SendBody::from_owned_reader(outgoing),
                    false => SendBody::none(),
                };
                let status = req.body(body).map_err(|_| Fault::Address).and_then(|req| {
                    let req = agent
                        .configure_request(req)
                        .timeout_global(Some(within))
                        .build();
                    let response = agent.run(req).map_err(|_| Fault::Unreachable)?;
                    Ok(response.status().as_u16())
                });
                let _ = send.send(status);
            })
            .map_err(|_| Fault::Unreachable)?;
        let status = loop {
            match answer.recv_timeout(LET_GO) {
                Ok(status) => break status?,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Fault::Unreachable),
                Err(mpsc::RecvTimeoutError::Timeout) if stopped() => {
                    dropped.store(true, Ordering::Relaxed);
                    return Err(Fault::Interrupted);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        match status {
            403 if method != "PROPFIND" => Err(Fault::ReadOnly),
            401 | 403 => Err(Fault::Credentials),
            507 => Err(Fault::Full),
            300..=399 => Err(Fault::Refused),
            code => Ok(code),
        }
    }

    pub fn probe(&self) -> Result<(), Fault> {
        match self.send("PROPFIND", "", None, Vec::new(), PATIENCE, &|| false)? {
            207 => Ok(()),
            _ => Err(Fault::Refused),
        }
    }

    pub fn mkdir(
        &self,
        path: &str,
        existing_ok: bool,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        // Without its last slash, Apache redirects a folder it already has.
        let slashed = format!("{path}/");
        match self.send("MKCOL", &slashed, None, Vec::new(), PATIENCE, stopped)? {
            201 => Ok(()),
            405 if existing_ok => Ok(()),
            405 => Err(Fault::ReadOnly),
            // Its parent was just asked for: that 405 was a refusal, not a folder already there.
            409 if path.contains('/') => Err(Fault::ReadOnly),
            _ => Err(Fault::Refused),
        }
    }

    /// `left` is what remains of the whole copy's time.
    pub fn upload(
        &self,
        temp: &str,
        path: &str,
        data: Vec<u8>,
        left: Duration,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Fault> {
        let within = allowance(data.len()).min(left);
        match self.send("PUT", temp, None, data, within, stopped) {
            Ok(201) => {}
            // Full, rclone says 405 and lighttpd 500.
            Ok(405 | 500) => return Err(Fault::Store),
            // Full, lighttpd stops listening halfway through a large file, and still answers others.
            Err(Fault::Unreachable)
                if self.send("PROPFIND", "", None, Vec::new(), PATIENCE, stopped) == Ok(207) =>
            {
                return Err(Fault::Store)
            }
            Err(fault) => return Err(fault),
            _ => return Err(Fault::Refused),
        }
        if stopped() {
            return Err(Fault::Interrupted);
        }
        match self.send("MOVE", temp, Some(path), Vec::new(), PATIENCE, stopped)? {
            201 => Ok(()),
            _ => Err(Fault::Refused),
        }
    }
}

fn basic(login: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("Basic ");
    for bytes in login.as_bytes().chunks(3) {
        let a = bytes[0];
        let b = bytes.get(1).copied().unwrap_or_default();
        let c = bytes.get(2).copied().unwrap_or_default();
        out.push(ALPHABET[(a >> 2) as usize] as char);
        out.push(ALPHABET[((a & 3) << 4 | b >> 4) as usize] as char);
        out.push(if bytes.len() > 1 {
            ALPHABET[((b & 15) << 2 | c >> 6) as usize] as char
        } else {
            '='
        });
        out.push(if bytes.len() > 2 {
            ALPHABET[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn passwords_can_only_go_to_https_or_a_private_ip() {
        for (address, accepted) in [
            ("http://192.168.10.2/dav", true),
            ("http://[fd00::2]/dav", true),
            ("https://nas.example/dav", true),
            ("http://nas.example/dav", false),
            ("http://127.0.0.1/dav", false),
            ("http://169.254.169.254/dav", false),
            ("https://user:pw@nas.example/dav", false),
            ("https://nas.example/%2e%2e", false),
        ] {
            let settings = Settings {
                address: address.into(),
                username: "user".into(),
                password: "pass".into(),
            };
            assert_eq!(settings.valid().is_ok(), accepted, "{address}");
        }
        assert_eq!(basic("user:pass"), "Basic dXNlcjpwYXNz");
    }

    fn fake(replies: &[&'static str], try_upload: bool) -> (Result<(), Fault>, Vec<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = Settings {
            address: format!("http://{}/dav", listener.local_addr().unwrap()),
            username: "user".into(),
            password: "pass".into(),
        };
        let replies = replies.to_vec();
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for reply in replies {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut headers = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    headers.push_str(&line);
                }
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        key.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if reply == "cut" {
                    let mut first = [0];
                    reader.read_exact(&mut first).unwrap();
                } else if reply == "mute" {
                    std::thread::sleep(Duration::from_millis(1200));
                } else {
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    write!(
                        socket,
                        "HTTP/1.1 {reply}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                }
                requests.push(headers);
            }
            requests
        });
        let dav = Dav::new(&settings);
        let result = if try_upload {
            let data = vec![7; 4096];
            dav.upload("temp", "Sauvegarde%20%231.sav", data, PATIENCE, &|| false)
        } else {
            dav.probe()
        };
        (result, server.join().unwrap())
    }

    #[test]
    fn an_upload_moves_only_after_put_and_cannot_replace_the_target() {
        let (result, requests) = fake(&["201 Created", "201 Created"], true);
        assert_eq!(result, Ok(()));
        assert!(requests[0].starts_with("PUT /dav/temp "));
        let put = requests[0].to_ascii_lowercase();
        assert!(put.contains("content-length: 4096\r\n"));
        assert!(!put.contains("transfer-encoding"));
        let moved = requests[1].to_ascii_lowercase();
        assert!(moved.starts_with("move /dav/temp "));
        assert!(moved.contains("overwrite: f\r\n"));
        assert!(moved.contains("/dav/sauvegarde%20%231.sav"));
    }

    #[test]
    fn the_largest_file_has_its_time_within_that_of_a_copy() {
        let largest = allowance(super::super::MAX_FILE as usize);
        assert_eq!(largest - PATIENCE, Duration::from_secs(256));
        assert!(Duration::from_secs(20 + 256) < super::super::MAX_RUNTIME);
        assert_eq!(allowance(0), PATIENCE);
    }

    #[test]
    fn errors_do_not_promote_partial_files_or_follow_redirects() {
        for (reply, upload, fault) in [
            ("cut", true, Fault::Unreachable),
            ("507 Insufficient Storage", true, Fault::Full),
            ("401 Unauthorized", false, Fault::Credentials),
            ("mute", false, Fault::Unreachable),
            (
                "301 Moved\r\nLocation: http://192.168.1.1/",
                false,
                Fault::Refused,
            ),
        ] {
            let (result, requests) = fake(&[reply], upload);
            assert_eq!(result, Err(fault));
            assert!(!requests[0].starts_with("MOVE"));
            assert!(requests[0]
                .to_ascii_lowercase()
                .contains("authorization: basic "));
        }
    }
}
