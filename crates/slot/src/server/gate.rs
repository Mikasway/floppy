//! Who may use the API. The PIN has 4 digits, so what protects the card is how few of them can
//! be tried: after `MAX_WRONG` wrong ones, no new device gets in until Gamebit is opened again,
//! with a new PIN. That count is the server's, whatever the connection or the address. A device
//! stops at `MAX_EACH`, so that one alone does not shut the door on the others.

use std::collections::{HashMap, HashSet};
use std::hint::black_box;
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard};

const MAX_WRONG: usize = 10;
const MAX_EACH: usize = 5;
const USER: &str = "slot";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Granted,
    Wrong,
    /// Too many wrong PINs: this one was not even looked at.
    Locked,
}

#[derive(Default)]
struct Device {
    /// Gave the right PIN: it stays in when the others are locked out.
    known: bool,
    wrong: usize,
}

#[derive(Default)]
struct Tries {
    /// Different wrong PINs. The same one again teaches nothing: a page left open with an old
    /// PIN sends it many times.
    wrong: HashSet<String>,
    devices: HashMap<IpAddr, Device>,
}

pub(crate) struct Gate {
    pin: String,
    tries: Mutex<Tries>,
}

impl Gate {
    pub(crate) fn new(pin: String) -> Gate {
        Gate {
            pin,
            tries: Mutex::new(Tries::default()),
        }
    }

    fn tries(&self) -> MutexGuard<'_, Tries> {
        self.tries.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn check(&self, headers: &HashMap<String, String>, from: IpAddr) -> Access {
        match pin_sent(headers) {
            Some(pin) => self.try_pin(&pin, from),
            None => Access::Wrong,
        }
    }

    pub(crate) fn try_pin(&self, pin: &str, from: IpAddr) -> Access {
        // Held from the count to the answer, so that guesses sent together are counted one by one.
        let mut tries = self.tries();
        let (known, wrong) = tries
            .devices
            .get(&from)
            .map_or((false, 0), |d| (d.known, d.wrong));
        if wrong >= MAX_EACH || !known && tries.wrong.len() >= MAX_WRONG {
            return Access::Locked;
        }
        if same(pin, &self.pin) {
            tries.devices.entry(from).or_default().known = true;
            return Access::Granted;
        }
        if tries.wrong.insert(pin.to_string()) {
            tries.devices.entry(from).or_default().wrong += 1;
            if tries.wrong.len() == MAX_WRONG {
                eprintln!("slot: server: {MAX_WRONG} wrong PINs, new devices wait for a new one");
            }
        }
        Access::Wrong
    }
}

/// Takes as long whatever the digits that match.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let differ = a.iter().zip(b).fold(0, |d, (x, y)| black_box(d | (x ^ y)));
    a.len() == b.len() && differ == 0
}

pub(super) fn pin_sent(headers: &HashMap<String, String>) -> Option<String> {
    let (scheme, token) = headers.get("authorization")?.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let text = String::from_utf8(base64_decode(token)?).ok()?;
    let (user, pin) = text.split_once(':')?;
    (user == USER).then(|| pin.to_string())
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for c in input.trim().bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn device(n: usize) -> IpAddr {
        Ipv4Addr::from(0x0a00_0000 + n as u32).into()
    }

    /// Other devices use up the wrong PINs, from 0000 on.
    fn lock(gate: &Gate) {
        for code in 0..MAX_WRONG {
            let answer = gate.try_pin(&format!("{code:04}"), device(100 + code));
            assert_eq!(answer, Access::Wrong);
        }
    }

    #[test]
    fn changing_address_at_each_guess_does_not_help() {
        let gate = Gate::new("7391".into());
        let answers: Vec<Access> = (0..10_000)
            .map(|code| gate.try_pin(&format!("{code:04}"), device(code)))
            .collect();
        let count = |a| answers.iter().filter(|x| **x == a).count();
        assert_eq!(count(Access::Granted), 0);
        assert_eq!(count(Access::Wrong), MAX_WRONG);
    }

    #[test]
    fn one_device_does_not_lock_the_others_out() {
        let gate = Gate::new("7391".into());
        let wrong = (0..7391)
            .filter(|code| gate.try_pin(&format!("{code:04}"), device(1)) == Access::Wrong)
            .count();
        assert_eq!(wrong, MAX_EACH);
        assert_eq!(gate.try_pin("7391", device(1)), Access::Locked);
        assert_eq!(gate.try_pin("7391", device(2)), Access::Granted);
    }

    #[test]
    fn a_device_already_in_stays_in_when_the_others_are_locked_out() {
        let gate = Gate::new("7391".into());
        assert_eq!(gate.try_pin("7391", device(1)), Access::Granted);
        lock(&gate);
        assert_eq!(gate.try_pin("7391", device(2)), Access::Locked);
        assert_eq!(gate.try_pin("7391", device(1)), Access::Granted);
        // Its other tab, left open since an earlier PIN nobody tried.
        for _ in 0..20 {
            assert_eq!(gate.try_pin("5822", device(1)), Access::Wrong);
        }
        assert_eq!(gate.try_pin("7391", device(1)), Access::Granted);
    }

    #[test]
    fn a_device_already_in_cannot_go_on_guessing_for_another() {
        let gate = Gate::new("7391".into());
        assert_eq!(gate.try_pin("7391", device(1)), Access::Granted);
        lock(&gate);
        let wrong = (1000..7391)
            .filter(|code| gate.try_pin(&code.to_string(), device(1)) == Access::Wrong)
            .count();
        assert_eq!(wrong, MAX_EACH);
        assert_eq!(gate.try_pin("7391", device(1)), Access::Locked);
    }

    #[test]
    fn only_the_whole_pin_is_the_same() {
        assert!(same("7391", "7391"));
        for other in ["", "7", "739", "7390", "0391", "73910"] {
            assert!(!same(other, "7391"), "{other}");
        }
    }

    #[test]
    fn a_request_without_a_pin_is_not_a_guess() {
        let gate = Gate::new("7391".into());
        for value in [
            "",
            "Basic",
            "Bearer x",
            "Basic !!",
            "Basic bm9ubmE6NzM5MQ==",
        ] {
            let headers = HashMap::from([("authorization".to_string(), value.to_string())]);
            assert_eq!(gate.check(&headers, device(1)), Access::Wrong, "{value}");
        }
        assert!(gate.tries().wrong.is_empty());
    }
}
