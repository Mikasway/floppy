use std::net::IpAddr;
use std::time::Duration;

use serde_json::{json, Value};
use ureq::http::Uri;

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
    Card,
    Limit,
    Interrupted,
}

impl Fault {
    const ALL: [Self; 8] = [
        Self::Address,
        Self::Credentials,
        Self::Full,
        Self::Unreachable,
        Self::Refused,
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
        Self {
            agent: ureq::Agent::config_builder()
                .allow_non_standard_methods(true)
                .http_status_as_error(false)
                .max_redirects(0)
                .proxy(None)
                .timeout_connect(Some(Duration::from_secs(3)))
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .into(),
            base: settings.address.trim_end_matches('/').into(),
            auth: (!settings.username.is_empty() || !settings.password.is_empty())
                .then(|| basic(&format!("{}:{}", settings.username, settings.password))),
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        dest: Option<&str>,
        body: &[u8],
    ) -> Result<u16, Fault> {
        let url = format!("{}/{}", self.base, path);
        let mut req = ureq::http::Request::builder().method(method).uri(url);
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        if method == "PUT" {
            req = req.header("If-None-Match", "*");
        }
        if method == "PROPFIND" {
            req = req.header("Depth", "0");
        }
        if let Some(dest) = dest {
            req = req
                .header("Destination", format!("{}/{}", self.base, dest))
                .header("Overwrite", "F");
        }
        let response = self
            .agent
            .run(req.body(body).map_err(|_| Fault::Address)?)
            .map_err(|_| Fault::Unreachable)?;
        match response.status().as_u16() {
            401 | 403 => Err(Fault::Credentials),
            507 => Err(Fault::Full),
            300..=399 => Err(Fault::Refused),
            code => Ok(code),
        }
    }

    pub fn probe(&self) -> Result<(), Fault> {
        match self.send("PROPFIND", "", None, &[])? {
            207 => Ok(()),
            _ => Err(Fault::Refused),
        }
    }

    pub fn mkdir(&self, path: &str, existing_ok: bool) -> Result<(), Fault> {
        match self.send("MKCOL", path, None, &[])? {
            201 => Ok(()),
            405 if existing_ok => Ok(()),
            _ => Err(Fault::Refused),
        }
    }

    pub fn upload(
        &self,
        temp: &str,
        path: &str,
        data: &[u8],
        stopped: impl Fn() -> bool,
    ) -> Result<(), Fault> {
        match self.send("PUT", temp, None, data)? {
            201 => {}
            _ => return Err(Fault::Refused),
        }
        if stopped() {
            return Err(Fault::Limit);
        }
        match self.send("MOVE", temp, Some(path), &[])? {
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
        let mut dav = Dav::new(&settings);
        dav.agent = ureq::Agent::config_builder()
            .allow_non_standard_methods(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(1)))
            .build()
            .into();
        let result = if try_upload {
            dav.upload("temp", "Sauvegarde%20%231.sav", &[7; 4096], || false)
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
        let moved = requests[1].to_ascii_lowercase();
        assert!(moved.starts_with("move /dav/temp "));
        assert!(moved.contains("overwrite: f\r\n"));
        assert!(moved.contains("/dav/sauvegarde%20%231.sav"));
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
