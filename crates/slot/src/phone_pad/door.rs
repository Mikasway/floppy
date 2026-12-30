//! Who may be the pad. A phone of the home network, on the page this console gave it, with the
//! code on the screen, while no other phone is there. Nothing else is decided anywhere else.

use std::net::IpAddr;

use super::seat::Seat;
use crate::server::{Access, Gate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// Not from here, or from the page of another site.
    Foreign,
    Wrong,
    /// Too many wrong codes, until the option is turned on again with a new one.
    Locked,
    Busy,
}

/// What a request says of itself.
pub(super) struct Knock<'a> {
    pub from: IpAddr,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub code: Option<&'a str>,
}

pub(super) struct Door {
    /// The address as a browser writes it, port included when it is not 80.
    host: String,
    gate: Gate,
    pub(super) seat: Seat,
}

fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local() || ip.is_loopback(),
        IpAddr::V6(_) => false,
    }
}

impl Door {
    pub(super) fn new(host: String, code: String) -> Door {
        Door { host, gate: Gate::new(code), seat: Seat::default() }
    }

    /// Whether the page may be shown. Asked for under another name, it may be a site that made
    /// its own name lead here.
    pub(super) fn page(&self, from: IpAddr, host: Option<&str>) -> bool {
        local(from) && host == Some(&self.host)
    }

    /// Gives the place to `who`, at `now`.
    pub(super) fn enter(&self, knock: &Knock, who: u16, now: u32) -> Result<(), Refusal> {
        let here = knock.origin.and_then(|o| o.strip_prefix("http://")) == Some(&self.host);
        if !here || !self.page(knock.from, knock.host) {
            return Err(Refusal::Foreign);
        }
        match self.gate.try_pin(knock.code.unwrap_or_default(), knock.from) {
            Access::Wrong => Err(Refusal::Wrong),
            Access::Locked => Err(Refusal::Locked),
            Access::Granted if self.seat.take(who, now) => Ok(()),
            Access::Granted => Err(Refusal::Busy),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "192.168.1.20";
    const ORIGIN: &str = "http://192.168.1.20";

    fn door() -> Door {
        Door::new(HOST.into(), "4821".into())
    }

    fn phone(n: u8) -> IpAddr {
        [192, 168, 1, n].into()
    }

    fn knock<'a>(from: IpAddr, code: &'a str) -> Knock<'a> {
        Knock { from, host: Some(HOST), origin: Some(ORIGIN), code: Some(code) }
    }

    #[test]
    fn the_code_on_the_screen_opens_and_nothing_else_does() {
        let door = door();
        for code in ["", "482", "48211", "0000"] {
            assert_eq!(door.enter(&knock(phone(2), code), 1, 0), Err(Refusal::Wrong), "{code}");
        }
        let none = Knock { code: None, ..knock(phone(3), "") };
        assert_eq!(door.enter(&none, 1, 0), Err(Refusal::Wrong));
        assert_eq!(door.enter(&knock(phone(2), "4821"), 1, 0), Ok(()));
    }

    #[test]
    fn guessing_ends_before_it_gets_anywhere() {
        let door = door();
        let answers: Vec<_> = (0..10_000)
            .map(|n| door.enter(&knock(phone((n % 250) as u8), &format!("{n:04}")), 1, 0))
            .collect();
        assert_eq!(answers.iter().filter(|a| **a == Err(Refusal::Wrong)).count(), 10);
        assert!(!answers.contains(&Ok(())));
        assert_eq!(answers[4821], Err(Refusal::Locked), "the right one, too late");
    }

    #[test]
    fn a_second_phone_waits_for_the_first_to_leave() {
        let door = door();
        assert_eq!(door.enter(&knock(phone(2), "4821"), 1, 0), Ok(()));
        assert_eq!(door.enter(&knock(phone(3), "4821"), 2, 0), Err(Refusal::Busy));
        door.seat.leave(1);
        assert_eq!(door.enter(&knock(phone(3), "4821"), 2, 0), Ok(()));
    }

    #[test]
    fn another_site_or_another_network_is_refused_before_its_code_is_read() {
        let door = door();
        let right = || knock(phone(2), "4821");
        for origin in [None, Some("null"), Some("http://evil.example"), Some("https://192.168.1.20"), Some(HOST)] {
            assert_eq!(door.enter(&Knock { origin, ..right() }, 1, 0), Err(Refusal::Foreign), "{origin:?}");
        }
        for host in [None, Some("evil.example"), Some("192.168.1.20:81")] {
            assert_eq!(door.enter(&Knock { host, ..right() }, 1, 0), Err(Refusal::Foreign), "{host:?}");
            assert!(!door.page(phone(2), host));
        }
        for from in ["8.8.8.8", "2001:db8::1"] {
            let from = from.parse().unwrap();
            assert_eq!(door.enter(&Knock { from, ..right() }, 1, 0), Err(Refusal::Foreign), "{from}");
            assert!(!door.page(from, Some(HOST)));
        }
        assert!(door.page(phone(2), Some(HOST)));
        assert_eq!(door.enter(&right(), 1, 0), Ok(()), "a refused site used up the tries");
    }
}
