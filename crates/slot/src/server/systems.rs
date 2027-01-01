//! Which systems the page may ask about. It manages the handhelds' carts, and does everything with
//! them; for the games of the others it reads the list, brings a picture to one that has none, has
//! another chosen, and keeps its description. The rest of those is managed on the card.

use slot_store::Platform;

use super::Request;

/// The systems the page manages: the ones it is told of.
pub(super) fn managed() -> impl Iterator<Item = Platform> {
    #[cfg(feature = "nds")]
    return Platform::ALL
        .into_iter()
        .filter(|p| *p != Platform::Nds && !p.is_console());
    #[cfg(not(feature = "nds"))]
    Platform::ALL.into_iter().filter(|p| !p.is_console())
}

pub(super) fn is_managed(platform: Platform) -> bool {
    managed().any(|p| p == platform)
}

/// The system `/api/games/<SYS>/…` asks about, None when this may not be asked of it.
pub(super) fn asked(req: &Request) -> Option<Platform> {
    let tag = req.path.get(2)?;
    Platform::ALL
        .into_iter()
        .find(|p| p.dir_name().eq_ignore_ascii_case(tag))
        .filter(|p| is_managed(*p) || open_to_all(req))
}

/// How a first picture is sent: the game it is for, and how it is laid on the label.
const NEW_ART: [&str; 5] = ["new", "rom", "name", "logo", "whole"];

/// Named one by one: what is added to the games of the page stays closed to the other systems.
fn open_to_all(req: &Request) -> bool {
    let what: Vec<&str> = req.path.iter().skip(3).map(String::as_str).collect();
    match (req.method.as_str(), &what[..]) {
        ("GET" | "HEAD", []) => true,
        ("GET" | "HEAD" | "POST" | "DELETE", [_, "about"]) => true,
        ("GET" | "HEAD" | "POST", [_, "pictures"]) => true,
        ("POST", [_, "art"]) => {
            let named = |asked: &String| NEW_ART.contains(&asked.as_str());
            req.query.contains_key("new") && req.query.keys().all(named)
        }
        _ => false,
    }
}
