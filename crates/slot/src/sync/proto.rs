//! The words consoles say to each other on the Wi-Fi.
//!
//! Every message starts with `FLOPPY1`. Over UDP (port [`PORT`], broadcast):
//!
//! - `HELLO <id> <tag> <gen> <version> <name>`: a linked console says it is here. `tag` is drawn
//!   from the group secret, so only consoles of the same group know one another; `gen` grows
//!   when something worth syncing changed.
//! - `PAIR <id> <nonce> <mac>`: a console asks to join with the 4-digit code shown on another.
//! - `WELCOME <id> <nonce> <sealed> <mac> <name>`: the console showing the code hands over the
//!   group secret, sealed with a key drawn from the code.
//! - `NOPE <id>`: the code did not match.
//!
//! The secret itself never travels in the clear, and every TCP session starts with both sides
//! proving they hold it ([`proof`]).

use sha2::{Digest, Sha256};
use std::io::Read;

pub const PORT: u16 = 47810;
pub const MAGIC: &str = "FLOPPY1";

pub type Key = [u8; 32];

/// HMAC-SHA256 over the parts, one after the other.
pub fn hmac(key: &[u8], parts: &[&[u8]]) -> Key {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    for p in parts {
        inner.update(p);
    }
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Same bytes, in a time that does not say where they first differ.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut out));
    if read.is_err() {
        // No urandom (a host build): time, pid and a counter, hashed.
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let mut seed = Vec::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        seed.extend_from_slice(&now.as_nanos().to_le_bytes());
        seed.extend_from_slice(&std::process::id().to_le_bytes());
        seed.extend_from_slice(&COUNT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        let mut block = Sha256::digest(&seed);
        for chunk in out.chunks_mut(32) {
            chunk.copy_from_slice(&block[..chunk.len()]);
            block = Sha256::digest(block);
        }
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn unhex_n<const N: usize>(text: &str) -> Option<[u8; N]> {
    unhex(text)?.try_into().ok()
}

/// What a console says its name is: one line, no control characters, not too long.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    name.trim().to_string()
}

/// A 4-digit code to show on screen.
pub fn new_code() -> String {
    format!("{:04}", u32::from_le_bytes(random::<4>()) % 10_000)
}

/// Who belongs to the group, without saying the secret.
pub fn tag(group: &Key) -> String {
    hex(&hmac(group, &[b"floppy-tag"])[..8])
}

/// A TCP session's proof: `side` is "c" for the console that called, "s" for the one called.
pub fn proof(group: &Key, side: &str, caller: &[u8; 16], called: &[u8; 16]) -> Key {
    hmac(group, &[b"floppy-proof", side.as_bytes(), caller, called])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub id: String,
    pub tag: String,
    pub gen: u64,
    pub version: String,
    pub name: String,
}

pub fn hello(group: &Key, id: &str, gen: u64, version: &str, name: &str) -> String {
    format!(
        "{MAGIC} HELLO {id} {} {gen} {} {}",
        tag(group),
        version.replace(' ', "_"),
        clean_name(name)
    )
}

fn words(line: &str, verb: &str, n: usize) -> Option<Vec<String>> {
    let rest = line.trim_end().strip_prefix(MAGIC)?.strip_prefix(' ')?;
    let rest = rest.strip_prefix(verb)?;
    let rest = match rest {
        "" => "",
        r => r.strip_prefix(' ')?,
    };
    let mut parts: Vec<String> = rest.splitn(n, ' ').map(str::to_string).collect();
    while parts.len() < n {
        parts.push(String::new());
    }
    Some(parts)
}

/// An id names a folder of the card (see `conf::BASES`): nothing else may pass for one.
pub fn id_ok(id: &str) -> bool {
    (4..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_hello(line: &str) -> Option<Hello> {
    let w = words(line, "HELLO", 5)?;
    if !id_ok(&w[0]) || w[1].len() != 16 {
        return None;
    }
    Some(Hello {
        id: w[0].clone(),
        tag: w[1].clone(),
        gen: w[2].parse().ok()?,
        version: w[3].clone(),
        name: clean_name(&w[4]),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairAsk {
    pub id: String,
    pub nonce: [u8; 16],
    pub mac: Key,
}

pub fn pair(code: &str, id: &str, nonce: &[u8; 16]) -> String {
    let mac = hmac(code.as_bytes(), &[b"floppy-pair", id.as_bytes(), nonce]);
    format!("{MAGIC} PAIR {id} {} {}", hex(nonce), hex(&mac))
}

pub fn parse_pair(line: &str) -> Option<PairAsk> {
    let w = words(line, "PAIR", 3)?;
    if !id_ok(&w[0]) {
        return None;
    }
    Some(PairAsk {
        id: w[0].clone(),
        nonce: unhex_n(&w[1])?,
        mac: unhex_n(&w[2])?,
    })
}

/// The ask was made with this code.
pub fn pair_ok(code: &str, ask: &PairAsk) -> bool {
    let want = hmac(
        code.as_bytes(),
        &[b"floppy-pair", ask.id.as_bytes(), &ask.nonce],
    );
    same(&want, &ask.mac)
}

fn seal_key(code: &str, asker: &[u8; 16], answerer: &[u8; 16]) -> Key {
    hmac(code.as_bytes(), &[b"floppy-seal", asker, answerer])
}

pub fn welcome(
    code: &str,
    ask: &PairAsk,
    id: &str,
    nonce: &[u8; 16],
    group: &Key,
    name: &str,
) -> String {
    let key = seal_key(code, &ask.nonce, nonce);
    let sealed: Vec<u8> = group.iter().zip(key).map(|(g, k)| g ^ k).collect();
    let mac = hmac(
        code.as_bytes(),
        &[b"floppy-welcome", &ask.nonce, nonce, group],
    );
    format!(
        "{MAGIC} WELCOME {id} {} {} {} {}",
        hex(nonce),
        hex(&sealed),
        hex(&mac),
        clean_name(name)
    )
}

/// The group secret and who sent it, when the welcome answers our ask with our code.
pub fn open_welcome(code: &str, asked: &[u8; 16], line: &str) -> Option<(String, Key, String)> {
    let w = words(line, "WELCOME", 5)?;
    if !id_ok(&w[0]) {
        return None;
    }
    let nonce: [u8; 16] = unhex_n(&w[1])?;
    let sealed: Key = unhex_n(&w[2])?;
    let mac: Key = unhex_n(&w[3])?;
    let key = seal_key(code, asked, &nonce);
    let mut group = [0u8; 32];
    for (g, (s, k)) in group.iter_mut().zip(sealed.iter().zip(key)) {
        *g = s ^ k;
    }
    let want = hmac(code.as_bytes(), &[b"floppy-welcome", asked, &nonce, &group]);
    same(&want, &mac).then(|| (w[0].clone(), group, clean_name(&w[4])))
}

pub fn nope(id: &str) -> String {
    format!("{MAGIC} NOPE {id}")
}

pub fn is_nope(line: &str) -> bool {
    words(line, "NOPE", 1).is_some()
}
