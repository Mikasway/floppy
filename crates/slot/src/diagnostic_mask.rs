//! What a diagnostic report must never say: passwords, network names, addresses, account names,
//! nicknames, keys, the web access code, personal paths. Two nets, one after the other: the
//! values the card is known to hold (every value of its config files, in the forms a log may
//! print them), then shapes that look private whatever their value. When in doubt, it is masked.
//!
//! It is given lines of logs, never the report's own words: a hole in a sentence everybody knows
//! would give away what it hides.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::Path;

pub const MASKED: &str = "[masqué]";
pub const CARD: &str = "<carte>";

/// Shorter values would be found in ordinary words, and tell more by the holes they leave.
const KNOWN_MIN: usize = 3;
/// A number this short is a port or a count, and masking it everywhere would point at it.
const NUMBER_MIN: usize = 5;
/// Base64 of a shorter value is a few letters any word may hold.
const BASE64_MIN: usize = 6;
/// More values than a card holds: somebody filled a config file to slow the console down.
const KNOWN_MAX: usize = 4096;
/// A run of letters and digits this long is a key, a token or an identifier.
const OPAQUE_MIN: usize = 16;
/// A MAC address written without its colons.
const BARE_MAC: usize = 12;

/// Values of a config file that are settings, not secrets, and the words every log line starts
/// with: masked, they would leave a report nobody can read and a hole that names its value.
const PLAIN: [&str; 28] = [
    "true", "false", "yes", "no", "on", "off", "none", "null", "auto", "http", "https", "any",
    "wpa-psk", "enabled", "slot", "floppy", "romm", "wifi", "sync", "update", "server", "emu",
    "core", "save", "card", "ppsspp", "default", "psp",
];

/// Around a known value, everything up to one of these goes with it: the words beside a secret
/// say too much about it (`[masqué] Fusion (Europe).gba`).
const EDGES: [char; 5] = ['/', '\\', ':', '"', '\''];

/// Named before a value, the rest of the line is the secret.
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

/// Said before a value with no sign between them: `Bearer abc`, `pin 7391`.
const AHEAD: [&str; 9] = [
    "bearer", "basic", "digest", "pin", "password", "passwd", "psk", "token", "secret",
];

/// A strong key written in one word with what it belongs to: `devpassword`, `ratoken`.
const STRONG_ENDS: [&str; 8] = [
    "password", "passwd", "token", "secret", "apikey", "ssid", "username", "psk",
];

/// Named before a value that may be several words: masked up to the next comma.
const NAMES: [&str; 9] = [
    "user", "account", "name", "peer", "nick", "nickname", "hostname", "owner", "player",
];
const NAMES_ENDS: [&str; 2] = ["name", "user"];

/// Named before a value of one word. These also start ordinary log lines.
const WORDS: [&str; 15] = [
    "server", "host", "address", "addr", "url", "uri", "id", "key", "session", "group", "mac",
    "mail", "ip", "gateway", "dns",
];
const WORDS_ENDS: [&str; 4] = ["address", "server", "host", "mac"];

/// How `card/System/external/psp.sh` starts the line that names an input device.
const INPUT: &str = "input:";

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
    known: BTreeSet<(Reverse<usize>, String)>,
    roots: Vec<String>,
    /// The web access code: digits, found only where no other digit touches them.
    codes: Vec<String>,
    /// Too many values to look for: nothing of a log is shown.
    flooded: bool,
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
        self.roots.sort_by_key(|r| Reverse(r.len()));
    }

    /// The web access code of this very request. Too short to be looked for inside words.
    pub fn code(&mut self, code: &str) {
        if !code.is_empty() && !self.codes.iter().any(|c| c == code) {
            self.codes.push(code.to_string());
        }
    }

    /// A config file could not be read whole: its values are unknown, so nothing of a log is
    /// shown rather than a line that may hold one of them.
    pub fn distrust(&mut self) {
        self.flooded = true;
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
        let debug = format!("{value:?}");
        let mut forms = vec![
            value.to_string(),
            hex(value),
            percent(value),
            escaped(value),
            debug.trim_matches('"').to_string(),
        ];
        if value.len() >= BASE64_MIN {
            forms.push(base64(value));
        }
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
            if form.len() < KNOWN_MIN || PLAIN.contains(&form.as_str()) {
                continue;
            }
            if self.known.len() >= KNOWN_MAX {
                self.flooded = true;
                return;
            }
            self.known.insert((Reverse(form.len()), form));
        }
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

    /// A file of settings that holds a few private values among many plain ones: only the
    /// values of `keys` are secrets.
    pub fn private_keys(&mut self, text: &str, keys: &[&str]) {
        for line in text.lines() {
            let Some((key, value)) = line.split_once(['=', ':']) else {
                continue;
            };
            if keys.iter().any(|k| k.eq_ignore_ascii_case(key.trim())) {
                self.secret(value);
            }
        }
    }

    /// Nothing of a log is shown: the report says so, in its own words.
    pub fn shows_nothing(&self) -> bool {
        self.flooded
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

    /// Text that came from outside the program: lines of a log, the name of a device.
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
        if self.flooded {
            return match line.trim().is_empty() {
                true => line.to_string(),
                false => MASKED.to_string(),
            };
        }
        let line: String = line
            .chars()
            .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
            .collect();
        // `psp.sh` names each controller in external.log: a name somebody may have chosen.
        if line.trim_start().starts_with(INPUT) {
            return format!("{INPUT} {MASKED}");
        }
        let line = replace_roots(&line, &self.roots);
        let line = self.replace_known(&line);
        let line = self.replace_codes(&line);
        let line = keys(&line);
        let line = homes(&line);
        let line = words(&line);
        let line = addresses(&line);
        opaque(&line)
    }

    fn replace_known(&self, line: &str) -> String {
        if self.known.is_empty() {
            return line.to_string();
        }
        let low = lower(line);
        let mut out = String::with_capacity(line.len());
        let mut done = 0;
        let mut i = 0;
        while i < low.len() {
            let found = self
                .known
                .iter()
                .find(|(_, known)| low[i..].starts_with(known.as_str()));
            match found {
                Some((_, known)) => {
                    let after = i + known.len();
                    let start = low[done..i].rfind(EDGES).map_or(done, |p| done + p + 1);
                    let end = low[after..].find(EDGES).map_or(low.len(), |p| after + p);
                    // A key swallowed here would no longer mask the value that follows it.
                    let key = low[start..end]
                        .split(|c: char| !in_name(c))
                        .any(|word| key_kind(word).is_some());
                    let end = if key { low.len() } else { end };
                    out.push_str(&line[done..start]);
                    out.push_str(MASKED);
                    done = end;
                    i = end;
                }
                None => i += low[i..].chars().next().map_or(1, char::len_utf8),
            }
        }
        out.push_str(&line[done..]);
        out
    }
}

impl Mask {
    fn replace_codes(&self, line: &str) -> String {
        let b = line.as_bytes();
        let mut out = String::with_capacity(line.len());
        let mut i = 0;
        while i < line.len() {
            let alone = |code: &&String| {
                line[i..].starts_with(code.as_str())
                    && !(i > 0 && b[i - 1].is_ascii_digit())
                    && !b.get(i + code.len()).is_some_and(u8::is_ascii_digit)
            };
            match self.codes.iter().find(alone) {
                Some(code) => {
                    out.push_str(MASKED);
                    i += code.len();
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

/// As `wpa_supplicant` prints a name: `\"`, `\\`, and `\xNN` for what is not plain ASCII.
fn escaped(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'"' => "\\\"".to_string(),
            b'\\' => "\\\\".to_string(),
            0x20..=0x7e => (b as char).to_string(),
            _ => format!("\\x{b:02x}"),
        })
        .collect()
}

/// Without the `=` at the end: what comes before them is enough to find it.
fn base64(s: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in s.as_bytes().chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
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

/// `roots` are lowercase and sorted longest first.
fn replace_roots(line: &str, roots: &[String]) -> String {
    if roots.is_empty() {
        return line.to_string();
    }
    let low = lower(line);
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        match roots.iter().find(|r| low[i..].starts_with(r.as_str())) {
            Some(root) => {
                out.push_str(CARD);
                i += root.len();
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
    /// The rest of the line.
    Strong,
    /// Up to the next comma.
    Names,
    /// One word.
    Word,
}

fn key_kind(name: &str) -> Option<Key> {
    let name = name.to_lowercase();
    let parts: Vec<&str> = name.split(['_', '-', '.']).collect();
    let is = |whole: &[&str], ends: &[&str]| {
        parts.iter().any(|p| whole.contains(p)) || ends.iter().any(|end| name.ends_with(end))
    };
    if is(&STRONG, &STRONG_ENDS) || name.contains("password") {
        Some(Key::Strong)
    } else if is(&NAMES, &NAMES_ENDS) {
        Some(Key::Names)
    } else if is(&WORDS, &WORDS_ENDS) {
        Some(Key::Word)
    } else {
        None
    }
}

/// Where a quoted value ends, past its closing quote. `\"` does not close it.
fn quoted_end(chars: &[char], open: usize) -> usize {
    let mut i = open + 1;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            c if c == chars[open] => return i + 1,
            _ => i += 1,
        }
    }
    chars.len()
}

/// `name=value`, `name: value`, `"name": "value"`, `name "value"`.
fn keys(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let blank = |from: usize| {
        let blanks = chars[from.min(chars.len())..]
            .iter()
            .take_while(|c| matches!(c, ' ' | '\t'));
        from + blanks.count()
    };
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
        let Some(kind) = key_kind(name.trim_matches(['.', '-'])) else {
            continue;
        };
        // The quote that closes a quoted key, then the sign.
        let closed = match chars.get(i) {
            Some('"' | '\'') => i + 1,
            _ => i,
        };
        let sign = blank(closed);
        let colon = chars.get(sign) == Some(&':');
        let value = match chars.get(sign) {
            Some('=' | ':') => blank(sign + 1),
            _ => {
                // No sign: `nickname "Camille"` still names what follows.
                let quote = blank(i);
                if quote == i || !matches!(chars.get(quote), Some('"' | '\'')) {
                    continue;
                }
                quote
            }
        };
        if value >= chars.len() {
            out.extend(&chars[i..]);
            return out;
        }
        out.extend(&chars[i..value]);
        let end = match (kind, chars[value]) {
            (Key::Strong, _) => chars.len(),
            (_, '"' | '\'') => quoted_end(&chars, value),
            (Key::Names, _) => chars[value..]
                .iter()
                .position(|c| matches!(c, ',' | ';'))
                .map_or(chars.len(), |n| value + n),
            (Key::Word, _) => chars[value..]
                .iter()
                .position(|c| c.is_whitespace())
                .map_or(chars.len(), |n| value + n),
        };
        // `server: 10 wrong PINs`, `server: worker thread failed`: these words also start log
        // lines. After a colon, only what looks like an address or an identifier is masked.
        let found = &chars[value..end];
        let small = found.len() < NUMBER_MIN && found.iter().all(char::is_ascii_digit);
        let word = name.eq_ignore_ascii_case("server")
            && colon
            && !matches!(chars[value], '"' | '\'')
            && found.iter().all(|c| c.is_alphabetic());
        if kind == Key::Word && (small || word) {
            out.extend(&chars[value..end]);
            i = end;
            continue;
        }
        out.push_str(MASKED);
        i = end.min(chars.len());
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

/// Words that are private as a whole: a URL, anything with an `@`, and the word that follows
/// `Bearer`, `password`, `pin` and the like when no sign stands between them.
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
        let hide = hide_next || word.contains("://") || word.contains('@');
        hide_next = AHEAD.contains(&bare.as_str());
        out.push_str(if hide { MASKED } else { word });
    }
    out
}

/// UUIDs, MAC (`aa:bb:cc:dd:ee:ff`, `aa-bb-…`), IPv6 and IPv4 addresses, wherever they sit.
fn addresses(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        let fresh = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let found = || {
            uuid_at(b, i)
                .or_else(|| mac_at(b, i))
                .or_else(|| hex_colons_at(b, i))
                .or_else(|| ipv4_at(b, i))
        };
        match fresh.then(found).flatten() {
            Some(len) => {
                out.push_str(MASKED);
                i += len;
                // `::ffff:192.168.1.42`: the IPv4 address at the end of an IPv6 one.
                if b.get(i) == Some(&b'.') {
                    i += b[i..]
                        .iter()
                        .take_while(|c| c.is_ascii_digit() || **c == b'.')
                        .count();
                }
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

/// An IPv6 address, or anything else made of hexadecimal and colons that is not a time.
fn hex_colons_at(b: &[u8], at: usize) -> Option<usize> {
    let len = b[at..]
        .iter()
        .take_while(|c| c.is_ascii_hexdigit() || **c == b':')
        .count();
    if b.get(at + len).is_some_and(u8::is_ascii_alphanumeric) {
        return None;
    }
    // `20:02:11: message`: the colon that ends a time is not part of it.
    let ends = b[at..at + len].ends_with(b":") && !b[at..at + len].ends_with(b"::");
    let len = if ends { len - 1 } else { len };
    let run = &b[at..at + len];
    let colons = run.iter().filter(|c| **c == b':').count();
    if colons < 2 || !run.iter().any(u8::is_ascii_hexdigit) {
        return None;
    }
    let time = colons == 2
        && run
            .split(|c| *c == b':')
            .all(|part| (1..=2).contains(&part.len()) && part.iter().all(u8::is_ascii_digit));
    (!time).then_some(len)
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
        let count = run.chars().count();
        let bare_mac = count == BARE_MAC && run.chars().all(|c| c.is_ascii_hexdigit());
        match digits && letters && (count >= OPAQUE_MIN || bare_mac) {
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
