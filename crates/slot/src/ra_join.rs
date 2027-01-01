//! Joining a RetroArch host from the link screen: the home Wi-Fi first, then the computer, asked
//! for on the keyboard when it does not show itself.

use std::io::Read;
use std::net::{SocketAddrV4, TcpListener};
use std::path::Path;
use std::sync::Arc;

use slot_input::Millis;
use slot_retro::LinkChannel;
use slot_store::Core;

use super::{App, GameMenu, KeyboardFor, LinkRow, LinkStarting};
use crate::friend_address::{self, Refused};
use crate::link_net::{Cancel, HOST_BOUND, WIFI_BOUND};
use crate::link_start::{LinkFail, LinkStarter, LinkStep};
use crate::ra_link::{self, Player, RaFail, RaLink};

/// The computer last typed in, one line.
const KEPT: &str = "Config/retroarch.txt";

const TITLE: &str = "Computer Address";
const EXAMPLE: &str = "Like 192.168.1.20";
const NOT_FOUND: &str = "No RetroArch found nearby";

/// Under the friend's choice. What `tests/link_at_a_distance.rs` measures, and no more.
const FAR: &str = "The farther, the slower the link";

/// What the link screen says about the friend's address, one picture each.
pub fn friend_lines() -> impl Iterator<Item = &'static str> {
    std::iter::once(FAR).chain(Refused::ALL.map(Refused::line))
}

/// The address typed, the one kept, who plays: the link, or why not.
pub type RaReach = dyn Fn(Option<SocketAddrV4>, Option<SocketAddrV4>, &Player, &Cancel) -> Result<RaLink, RaFail>
    + Send
    + Sync;

pub type RaHost = dyn Fn(SocketAddrV4, &Player, &Cancel) -> Result<RaLink, LinkFail> + Send + Sync;

pub(super) fn serve() -> Arc<RaHost> {
    Arc::new(|at, me, cancel| {
        let listener = TcpListener::bind(at).map_err(|_| LinkFail::Radio)?;
        ra_link::host(listener, me, cancel).map_err(|why| match why {
            RaFail::Cancelled => LinkFail::Cancelled,
            RaFail::Absent => LinkFail::NobodyCame,
            RaFail::Game => LinkFail::GuestGame,
            RaFail::Core => LinkFail::GuestCore,
            RaFail::Version => LinkFail::GuestVersion,
            why => LinkFail::RetroArch(why),
        })
    })
}

pub(super) fn reach() -> Arc<RaReach> {
    Arc::new(ra_link::find)
}

/// While there is one, the home Wi-Fi stays up under the game.
pub(super) struct RaJoin {
    typed: Option<SocketAddrV4>,
    bound: Option<SocketAddrV4>,
    /// Since when the network is waited for, before anything is sent.
    waiting: Option<Millis>,
}

fn kept(root: &Path) -> Option<SocketAddrV4> {
    let mut line = String::new();
    std::fs::File::open(root.join(KEPT)).ok()?.take(64).read_to_string(&mut line).ok()?;
    ra_link::parse_address(&line)
}

impl App {
    pub fn set_ra_host(&mut self, serve: Arc<RaHost>) {
        self.ra_host = serve;
    }

    pub fn set_ra_reach(&mut self, reach: Arc<RaReach>) {
        self.ra_reach = reach;
    }

    /// Only gpSP has packets RetroArch can carry, and a child is not asked for an address.
    pub(super) fn offers_retroarch(&self) -> bool {
        self.core == Core::Gpsp && !self.kid_locked()
    }

    pub(super) fn offers(&self, role: LinkRow) -> bool {
        match role {
            LinkRow::Host | LinkRow::Join => true,
            LinkRow::RetroArch | LinkRow::RetroArchHost => self.offers_retroarch(),
            LinkRow::Friend => self.offers_retroarch() && matches!(self.friend, Some(Ok(_))),
        }
    }

    pub(super) fn next_role(&self, role: LinkRow, forward: bool) -> LinkRow {
        let n = LinkRow::ALL.len();
        let step = if forward { 1 } else { n - 1 };
        (1..n)
            .map(|i| LinkRow::ALL[(role.index() + i * step) % n])
            .find(|r| self.offers(*r))
            .unwrap_or(role)
    }

    pub(super) fn read_friend(&mut self) {
        self.friend = self.root.as_deref().filter(|_| self.offers_retroarch()).and_then(friend_address::read);
        if let Some(Err(why)) = self.friend {
            eprintln!("slot: link: {} not used: {why:?}", friend_address::FILE);
        }
    }

    /// One picture for each of [`friend_lines`].
    pub fn set_friend_faces(&mut self, faces: Vec<(slot_ui::TexId, u32, u32)>) {
        self.friend_faces = faces;
    }

    /// Under the friend's choice how far it goes. Under RetroArch's, why there is no friend's.
    pub(super) fn friend_face(&self, role: LinkRow) -> Option<(slot_ui::TexId, u32, u32)> {
        let line = match (role, self.friend?) {
            (LinkRow::Friend, Ok(_)) => FAR,
            (LinkRow::RetroArch, Err(why)) => why.line(),
            _ => return None,
        };
        self.friend_faces.get(friend_lines().position(|l| l == line)?).copied()
    }

    pub(super) fn look_for_retroarch(&mut self, role: LinkRow, since: Millis) {
        if self.art_busy() {
            return self.refuse();
        }
        self.learn_game();
        self.stop_romm();
        let typed = match role {
            // Without an address the whole home network would be asked.
            LinkRow::Friend => match self.friend {
                Some(Ok(at)) => Some(at),
                _ => return self.refuse(),
            },
            _ => self.ra_join.take().and_then(|j| j.typed),
        };
        self.ra_join = Some(RaJoin {
            typed,
            bound: None,
            waiting: Some(self.now()),
        });
        self.game_menu = Some(GameMenu::Working {
            role,
            step: if role == LinkRow::RetroArchHost {
                LinkStep::RetroArchHost
            } else {
                LinkStep::RetroArch
            },
            since,
        });
    }

    pub(super) fn poll_retroarch(&mut self) {
        let Some(join) = &self.ra_join else {
            return;
        };
        if self.game_menu.is_none() && self.starting.is_none() && !self.link_active() {
            // The game left under the screen: the Wi-Fi goes back to what it was.
            self.ra_join = None;
            return;
        }
        if self.link_active() {
            self.ra_refused = false;
        }
        let Some(asked) = join.waiting else {
            return;
        };
        let typed = join.typed;
        let crc = self.game_known().map(|(crc, _)| *crc);
        // Held for this, and settled: right after a link the network still looks up as it goes down.
        let settled = self.wifi_held && self.wifi.as_ref().is_some_and(|(w, _, _)| !w.busy());
        let (true, Some(crc)) = (settled && self.wifi_up(), crc) else {
            let bound = if self.wifi_up() { HOST_BOUND } else { WIFI_BOUND };
            let late = self.now().saturating_sub(asked) >= bound.as_millis() as Millis;
            if self.wifi_is_off() || !self.has_saved() || (late && !self.wifi_up()) {
                self.retroarch_failed(RaFail::NoWifi);
            } else if late {
                // Asked for again at the next try, or it would fail for as long as the game is in.
                self.facts = None;
                self.retroarch_failed(RaFail::Unread);
            }
            return;
        };
        let (role, _) = self.working_role(1);
        let hosting = role == LinkRow::RetroArchHost;
        let bound = if hosting {
            let at = self
                .wifi()
                .status
                .ip
                .as_deref()
                .and_then(ra_link::parse_address);
            let Some(at) = at else {
                return self.retroarch_failed(RaFail::NoWifi);
            };
            Some(at)
        } else {
            None
        };
        self.ra_join = Some(RaJoin {
            typed,
            bound,
            waiting: None,
        });
        let me = Player {
            crc,
            nick: self.nickname(),
        };
        if let Some(at) = bound {
            let serve = self.ra_host.clone();
            self.starting = Some(LinkStarting {
                starter: LinkStarter::over_wifi(LinkStep::RetroArchHost, move |cancel| {
                    serve(at, &me, cancel).map(|link| Box::new(link) as Box<dyn LinkChannel>)
                }),
                client_id: role.client_id(),
            });
            return;
        }
        let kept = self.root.as_deref().and_then(kept);
        let reach = self.ra_reach.clone();
        self.starting = Some(LinkStarting {
            starter: LinkStarter::over_wifi(LinkStep::RetroArch, move |cancel| {
                match reach(typed, kept, &me, cancel) {
                    Ok(link) => Ok(Box::new(link) as Box<dyn LinkChannel>),
                    Err(RaFail::Cancelled) => Err(LinkFail::Cancelled),
                    Err(why) => {
                        eprintln!("slot: link: RetroArch: {why:?}");
                        Err(LinkFail::RetroArch(why))
                    }
                }
            }),
            client_id: role.client_id(),
        });
    }

    pub fn ra_host_address(&self) -> Option<SocketAddrV4> {
        if matches!(
            self.game_menu,
            Some(GameMenu::Working {
                role: LinkRow::RetroArchHost,
                ..
            })
        ) {
            self.ra_join.as_ref().and_then(|join| join.bound)
        } else {
            None
        }
    }

    pub fn set_ra_host_face(&mut self, face: Option<(slot_ui::TexId, u32, u32)>) {
        self.ra_host_face = face;
    }

    pub(super) fn retroarch_failed(&mut self, why: RaFail) {
        let (role, worked) = self.working_role(1);
        if matches!(role, LinkRow::RetroArchHost | LinkRow::Friend) {
            self.ra_join = None;
            self.game_menu = Some(GameMenu::Failed {
                role,
                worked,
                since: self.now(),
                fail: LinkFail::RetroArch(why),
            });
            return;
        }
        let typed = match &mut self.ra_join {
            Some(join) => {
                join.waiting = None;
                join.typed.take()
            }
            None => None,
        };
        // Refused twice without an address given: it may be the wrong computer.
        let refused = typed.is_none() && !matches!(why, RaFail::NoWifi | RaFail::Absent | RaFail::Unread);
        let again = std::mem::replace(&mut self.ra_refused, refused) && refused;
        if again || (typed.is_none() && why == RaFail::Absent) {
            self.game_menu = Some(GameMenu::Pick(LinkRow::RetroArch));
            let said = if why == RaFail::Absent { NOT_FOUND } else { why.line() };
            let text = self.root.as_deref().and_then(kept).map(shown);
            return self.open_keyboard(
                TITLE,
                Some(said),
                KeyboardFor::RetroArch,
                slot_ui::Layout::Host,
                &text.unwrap_or_default(),
            );
        }
        let (role, worked) = self.working_role(LinkRow::RetroArch.client_id());
        self.game_menu = Some(GameMenu::Failed {
            role,
            fail: LinkFail::RetroArch(why),
            worked,
            since: self.now(),
        });
    }

    pub(super) fn retroarch_typed(&mut self, text: &str) {
        let Some(at) = ra_link::parse_address(text) else {
            if let Some((kb, _)) = &mut self.keyboard {
                kb.refuse_for_now(EXAMPLE);
            }
            return;
        };
        self.keyboard = None;
        if let Some(root) = &self.root {
            let written = slot_store::atomic_write(&root.join(KEPT), format!("{at}\n").as_bytes());
            self.card_writes.wrote("retroarch address", &written);
            if let Err(e) = written {
                eprintln!("slot: link: RetroArch address not kept: {e}");
            }
        }
        self.ra_join = Some(RaJoin {
            typed: Some(at),
            bound: None,
            waiting: None,
        });
        self.look_for_retroarch(LinkRow::RetroArch, self.now());
    }
}

/// Without the port when it is the usual one.
fn shown(at: SocketAddrV4) -> String {
    match at.port() {
        ra_link::PORT => at.ip().to_string(),
        _ => at.to_string(),
    }
}
