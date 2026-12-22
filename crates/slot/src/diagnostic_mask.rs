//! What a diagnostic report must never say: passwords, network names, addresses, account names,
//! keys, the web access code, personal paths. Two nets, one after the other: the values the card
//! is known to hold (every value of its config files, in the forms a log may print them), then
//! shapes that look private whatever their value. When in doubt, it is masked.

use std::path::Path;

pub const MASKED: &str = "[masqué]";
pub const CARD: &str = "<carte>";

/// Shorter values would be found in ordinary words, and tell more by the holes they leave.
const KNOWN_MIN: usize = 3;
/// A number this short is a port or a count, and masking it everywhere would point at it.
const NUMBER_MIN: usize = 5;
/// A run of letters and digits this long is a key, a token or an identifier.
const OPAQUE_MIN: usize = 16;

/// Values of a config file that are settings, not secrets.
const PLAIN: [&str; 14] = [
    "true", "false", "yes", "no", "on", "off", "none", "null", "auto", "http", "https", "any",
    "wpa-psk", "enabled",
];

/// Named before a `=` or a `:`, the rest of the line is the secret.
const STRONG: [&str; 19] = [
    "pass",
    "password",
    "passwd",
    "passphrase",
    "pwd",
    "psk",
    "ssid",
    "bssid",
    "token",
    "secret",
    "apikey",
    "authorization",
    "auth",
    "cookie",
    "pin",
    "login",
    "username",
    "email",
    "credentials",
];

/// Named before a `=` or a `:`, the next word is masked: these also start ordinary log lines.
const WEAK: [&str; 21] = [
    "server", "host", "hostname", "address", "addr", "url", "uri", "id", "key", "user", "session",
    "group", "account", "mac", "mail", "peer", "name", "ip", "gateway", "dns", "code",
];

/// A strong key written in one word with what it belongs to: `devpassword`, `ratoken`.
const STRONG_ENDS: [&str; 8] = [
    "password", "passwd", "token", "secret", "apikey", "ssid", "username", "psk",
];

/// Folders whose next part is somebody's name.
const HOMES: [&str; 8] = [
    "/home/",
    "/users/",
    "\\users\\",
    "/media/",
    "/volumes/",
    "\\documents and settings\\",
    "/var/mobile/",
    "/mnt/c/users/",
];

#[derive(Clone, Debug, Default)]
pub struct Mask {
    /// Lowercase, longest first.
    known: Vec<String>,
    roots: Vec<String>,
}

impl Mask {
    pub fn new() -> Mask {
        Mask::default()
    }

    /// The card's own path is not private, but on a computer it sits in somebody's folder.
    pub fn root(&mut self, root: &Path) {
        let shown = root.display().to_string();
        let shown = shown.trim_end_matches(['/', '\\']);
        for form in [shown.to_string(), shown.replace('\\', "/")] {
            let form = lower(&form);
            if form.len() >= KNOWN_MIN && !self.roots.contains(&form) {
                self.roots.push(form);
            }
        }
        self.roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
    }

    /// A value that must not be read, in every form a log may print it.
    pub fn secret(&mut self, value: &str) {
        let value = value.trim().trim_matches(['"', '\'']).trim();
        let number = value.bytes().all(|b| b.is_ascii_digit());
        if value.len() < KNOWN_MIN
            || number && value.len() < NUMBER_MIN
            || PLAIN.contains(&value.to_ascii_lowercase().as_str())
        {
            return;
        }
        let mut forms = vec![value.to_string(), hex(value), percent(value)];
        if let Some(text) = unhex(value) {
            forms.push(text);
        }
        if let Some((_, rest)) = value.split_once("://") {
            let host_port = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let host_port = host_port.rsplit('@').next().unwrap_or_default();
            forms.push(host_port.to_string());
            forms.push(host_port.split(':').next().unwrap_or_default().to_string());
        }
        for form in forms {
            let form = lower(&form);
            if form.len() >= KNOWN_MIN
                && !PLAIN.contains(&form.as_str())
                && !self.known.contains(&form)
            {
                self.known.push(form);
            }
        }
        self.known.sort_by_key(|k| std::cmp::Reverse(k.len()));
    }

    /// Every value of a config file of the card is taken for a secret: nothing here has to know
    /// which of its keys are private, nor to follow the file when it gains one.
    pub fn config(&mut self, text: &str) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(text) {
            return self.json(&json);
        }
        for line in text.lines() {
            let line = line.trim();
            let Some(at) = line.find(['=', ':']) else {
                continue;
            };
            let value = line[at + 1..].trim();
            self.secret(value);
            for part in value.split(['|', ',', ';']) {
                self.secret(part);
            }
        }
    }

    fn json(&mut self, value: &serde_json::Value) {
        match value {
            serde_json::Value::String(s) => self.secret(s),
            serde_json::Value::Number(n) => self.secret(&n.to_string()),
            serde_json::Value::Array(items) => items.iter().for_each(|v| self.json(v)),
            serde_json::Value::Object(map) => map.values().for_each(|v| self.json(v)),
            _ => {}
        }
    }

    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let (line, end) = match line.strip_suffix('\n') {
                Some(line) => (line, "\n"),
                None => (line, ""),
            };
            out.push_str(&self.line(line));
            out.push_str(end);
        }
        out
    }

    fn line(&self, line: &str) -> String {
        let line: String = line
            .chars()
            .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
            .collect();
        let line = replace_all(&line, &self.known, MASKED);
        let line = replace_all(&line, &self.roots, CARD);
        let line = keys(&line);
        let line = homes(&line);
        let line = words(&line);
        let line = addresses(&line);
        opaque(&line)
    }
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<String> {
    if s.len() < 2 || !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..s.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect();
    String::from_utf8(bytes)
        .ok()
        .filter(|t| !t.chars().any(char::is_control))
}

fn percent(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Lowercase of the same length in bytes, so that a place in one is the same place in the other.
fn lower(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut low = c.to_lowercase();
            match (low.next(), low.next()) {
                (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
                _ => c,
            }
        })
        .collect()
}

/// `needles` are lowercase and sorted longest first.
fn replace_all(line: &str, needles: &[String], with: &str) -> String {
    if needles.is_empty() {
        return line.to_string();
    }
    let low = lower(line);
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        match needles.iter().find(|n| low[i..].starts_with(n.as_str())) {
            Some(n) => {
                out.push_str(with);
                i += n.len();
            }
            None => {
                let c = line[i..].chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    Strong,
    Weak,
}

fn key_kind(name: &str) -> Option<Key> {
    let name = name.to_lowercase();
    let parts: Vec<&str> = name.split(['_', '-', '.']).collect();
    if parts.iter().any(|p| STRONG.contains(p))
        || STRONG_ENDS.iter().any(|end| name.ends_with(end))
        || name.contains("password")
    {
        return Some(Key::Strong);
    }
    parts.iter().any(|p| WEAK.contains(p)).then_some(Key::Weak)
}

/// `name=value`, `name: value`, `"name": "value"`.
fn keys(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        if !in_name(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && in_name(chars[i]) {
            i += 1;
        }
        let name: String = chars[start..i].iter().collect();
        out.push_str(&name);
        let mut j = i;
        while j < chars.len() && matches!(chars[j], '"' | '\'' | ' ' | '\t') {
            j += 1;
        }
        if j >= chars.len() || !matches!(chars[j], '=' | ':') {
            continue;
        }
        let Some(kind) = key_kind(name.trim_matches(['.', '-'])) else {
            continue;
        };
        j += 1;
        while j < chars.len() && matches!(chars[j], ' ' | '\t') {
            j += 1;
        }
        out.extend(&chars[i..j]);
        if j >= chars.len() {
            return out;
        }
        if kind == Key::Strong {
            out.push_str(MASKED);
            return out;
        }
        let end = match chars[j] {
            quote @ ('"' | '\'') => chars[j + 1..]
                .iter()
                .position(|c| *c == quote)
                .map_or(chars.len(), |n| j + n + 2),
            _ => chars[j..]
                .iter()
                .position(|c| c.is_whitespace())
                .map_or(chars.len(), |n| j + n),
        };
        out.push_str(MASKED);
        i = end;
    }
    out
}

/// `/home/<name>/…` keeps its shape and loses the name.
fn homes(line: &str) -> String {
    let low = lower(line);
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        match HOMES.iter().find(|h| low[i..].starts_with(**h)) {
            Some(home) => {
                out.push_str(&line[i..i + home.len()]);
                i += home.len();
                let len = line[i..]
                    .find(|c: char| matches!(c, '/' | '\\' | '"' | '\'') || c.is_whitespace())
                    .unwrap_or(line.len() - i);
                if len > 0 {
                    out.push_str(MASKED);
                }
                i += len;
            }
            None => {
                let c = line[i..].chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

/// Words that are private as a whole: a URL, anything with an `@`, what follows `Bearer`.
fn words(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut hide_next = false;
    let mut rest = line;
    while !rest.is_empty() {
        let space = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..space]);
        rest = &rest[space..];
        let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..len];
        rest = &rest[len..];
        if word.is_empty() {
            continue;
        }
        let bare = word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        let hide = hide_next || word.contains("://") || word.contains('@') || hex_colons(word);
        hide_next = matches!(bare.as_str(), "bearer" | "basic" | "digest");
        out.push_str(if hide { MASKED } else { word });
    }
    out
}

/// An IPv6 address, or anything else made of hexadecimal and colons that is not a time.
fn hex_colons(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_hexdigit() && c != ':');
    let word = word.split(['%', '/']).next().unwrap_or_default();
    let colons = word.matches(':').count();
    if colons < 2 || !word.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
        return false;
    }
    let time = word
        .split(':')
        .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()));
    !(time && colons == 2)
}

/// UUIDs, IPv4 (`a.b.c.d`) and MAC (`aa:bb:cc:dd:ee:ff`, `aa-bb-…`) addresses, wherever they sit.
fn addresses(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        let fresh = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let found = || {
            uuid_at(b, i)
                .or_else(|| mac_at(b, i))
                .or_else(|| ipv4_at(b, i))
        };
        match fresh.then(found).flatten() {
            Some(len) => {
                out.push_str(MASKED);
                i += len;
            }
            None => {
                let c = line[i..].chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
    out
}

fn uuid_at(b: &[u8], at: usize) -> Option<usize> {
    let mut i = at;
    for (n, len) in [8, 4, 4, 4, 12].into_iter().enumerate() {
        if n > 0 {
            if b.get(i) != Some(&b'-') {
                return None;
            }
            i += 1;
        }
        if b.len() < i + len || !b[i..i + len].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        i += len;
    }
    Some(i - at)
}

fn mac_at(b: &[u8], at: usize) -> Option<usize> {
    let mut i = at;
    for pair in 0..6 {
        if pair > 0 {
            if !matches!(b.get(i), Some(b':' | b'-')) {
                return None;
            }
            i += 1;
        }
        if !(b.get(i)?.is_ascii_hexdigit() && b.get(i + 1)?.is_ascii_hexdigit()) {
            return None;
        }
        i += 2;
    }
    (!b.get(i).is_some_and(u8::is_ascii_alphanumeric)).then_some(i - at)
}

fn ipv4_at(b: &[u8], at: usize) -> Option<usize> {
    let mut i = at;
    for part in 0..4 {
        if part > 0 {
            if b.get(i) != Some(&b'.') {
                return None;
            }
            i += 1;
        }
        let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=3).contains(&digits) {
            return None;
        }
        i += digits;
    }
    Some(i - at)
}

/// Long runs of letters and digits: keys, tokens, identifiers of a device.
fn opaque(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let digits = run.chars().any(|c| c.is_ascii_digit());
        let letters = run.chars().any(|c| c.is_alphabetic());
        match run.chars().count() >= OPAQUE_MIN && digits && letters {
            true => out.push_str(MASKED),
            false => out.push_str(run),
        }
        run.clear();
    };
    for c in line.chars() {
        if c.is_alphanumeric() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}
