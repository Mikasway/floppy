//! A card of floppy-art's `fronts/<SYS>.json`: which picture of libretro's is a game's front, looked
//! at by hand, and how to keep it. It holds no picture and no address: the address is made here. The
//! file comes from outside, so a card that is wrong is left out alone.

use std::collections::HashMap;

use serde_json::Value;
use slot_store::Platform;

use super::{covers, source};

/// The only version read.
const VERSION: u64 = 1;
const MAX_CARDS_BYTES: usize = 4 * 1024 * 1024;
/// The most a picture may weigh and measure, as for the set's own.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SIDE: u64 = 2048;
/// The longest side kept.
const MAX_FIT: u64 = 512;

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub file: String,
    pub region: Option<String>,
    /// Lower case.
    pub sha256: String,
    pub bytes: u64,
    pub size: (u32, u32),
    /// x, y, width, height in the picture.
    pub crop: [u32; 4],
    pub fit: (u32, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrontCard {
    Good(Picture),
    /// libretro's is a bad one (`refused`), or there is none (`absent`): not to be asked for.
    Without,
}

#[derive(Debug, PartialEq)]
pub struct FrontCards {
    /// The commit of libretro's repository the cards were written from.
    commit: String,
    games: HashMap<String, FrontCard>,
}

fn hexa(text: &str, len: usize) -> Option<String> {
    (text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

/// One file name, nothing that leaves its folder.
fn safe_file(name: &str) -> bool {
    name.len() <= 255
        && name.strip_suffix(".png").is_some_and(|stem| !stem.is_empty())
        && !name.contains("..")
        && !name.chars().any(|c| matches!(c, '/' | '\\') || c.is_control())
}

fn numbers<const N: usize>(raw: &Value, most: u64) -> Option<[u32; N]> {
    let list: Option<Vec<u32>> = raw
        .as_array()?
        .iter()
        .map(|n| n.as_u64().filter(|n| *n <= most).map(|n| n as u32))
        .collect();
    list?.try_into().ok()
}

fn picture(raw: &Value) -> Option<Picture> {
    let [w, h] = numbers(&raw["size"], MAX_SIDE)?;
    let crop = numbers(&raw["crop"], MAX_SIDE)?;
    let [x, y, cw, ch] = crop;
    let [fw, fh] = numbers(&raw["fit"], MAX_FIT)?;
    // Never enlarged, and of the same shape but for the rounding: nothing more would be cut.
    let inside = cw > 0 && ch > 0 && x + cw <= w && y + ch <= h;
    let same_shape = (fw * ch).abs_diff(fh * cw) <= cw.max(ch);
    if !inside || fw == 0 || fh == 0 || fw > cw || fh > ch || !same_shape {
        return None;
    }
    Some(Picture {
        file: raw["file"].as_str().filter(|f| safe_file(f))?.to_string(),
        region: raw["region"].as_str().and_then(source::region_code),
        sha256: hexa(raw["sha256"].as_str()?, 64)?,
        bytes: raw["bytes"].as_u64().filter(|b| (1..=MAX_BYTES).contains(b))?,
        size: (w, h),
        crop,
        fit: (fw, fh),
    })
}

fn card(raw: &Value) -> Option<FrontCard> {
    match raw["verdict"].as_str()? {
        "ok" => picture(raw).map(FrontCard::Good),
        "refused" | "absent" => Some(FrontCard::Without),
        _ => None,
    }
}

impl FrontCards {
    pub fn parse(body: &[u8]) -> Option<FrontCards> {
        if body.len() > MAX_CARDS_BYTES {
            return None;
        }
        let all: Value = serde_json::from_slice(body).ok()?;
        if all["version"].as_u64() != Some(VERSION) {
            return None;
        }
        let games = all["games"].as_object()?.iter();
        Some(FrontCards {
            commit: hexa(all["commit"].as_str()?, 40)?,
            games: games.filter_map(|(key, raw)| Some((key.to_ascii_lowercase(), card(raw)?))).collect(),
        })
    }

    pub fn get(&self, key: &str) -> Option<&FrontCard> {
        self.games.get(&key.to_ascii_lowercase())
    }

    /// Where the picture is: at the cards' commit on GitHub, then on libretro's own server.
    pub fn urls(&self, platform: Platform, picture: &Picture) -> Option<[String; 2]> {
        let sys = covers::system(platform)?;
        let file = covers::encode(&picture.file);
        let (raw, repo, commit) = (covers::MIRROR_RAW, covers::mirror_repo(sys), &self.commit);
        Some([
            format!("{raw}{repo}/{commit}/Named_Boxarts/{file}"),
            format!("{}{}/Named_Boxarts/{file}", covers::THUMBS, covers::encode(sys)),
        ])
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    pub(crate) const COMMIT: &str = "35922ed51fbe265a8e4b280957c978173987fce8";

    /// A good card for `png`, whole, kept at `fit`.
    pub(crate) fn good(file: &str, png: &[u8], (w, h): (u32, u32), fit: (u32, u32)) -> Value {
        json!({"verdict": "ok", "region": "fr", "file": file,
            "sha256": format!("{:x}", Sha256::digest(png)), "bytes": png.len(),
            "size": [w, h], "crop": [0, 0, w, h], "fit": [fit.0, fit.1]})
    }

    pub(crate) fn cards(games: Value) -> Vec<u8> {
        json!({"version": 1, "commit": COMMIT, "games": games}).to_string().into_bytes()
    }

    fn with(key: &str, value: Value) -> Value {
        let mut card = good("Jeu (France).png", b"x", (600, 600), (512, 512));
        card[key] = value;
        card
    }

    fn read(card: Value) -> Option<FrontCard> {
        FrontCards::parse(&cards(json!({"Jeu": card}))).unwrap().get("Jeu").cloned()
    }

    #[test]
    fn a_good_card_gives_the_picture_and_its_two_addresses() {
        let body = cards(json!({"Jeu (France)": with("crop", json!([10, 20, 512, 512])),
            "Autre": {"verdict": "refused", "why": "flyer"}, "Rien": {"verdict": "absent"}}));
        let all = FrontCards::parse(&body).unwrap();
        let Some(FrontCard::Good(picture)) = all.get("jeu (france)") else {
            panic!("{all:?}");
        };
        assert_eq!((picture.crop, picture.fit), ([10, 20, 512, 512], (512, 512)));
        assert_eq!(picture.region.as_deref(), Some("fr"));
        assert_eq!(all.urls(Platform::Ps1, picture).unwrap(), [
            format!("https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation/{COMMIT}/Named_Boxarts/Jeu%20%28France%29.png"),
            "https://thumbnails.libretro.com/Sony%20-%20PlayStation/Named_Boxarts/Jeu%20%28France%29.png".to_string(),
        ]);
        assert_eq!(all.get("Autre"), Some(&FrontCard::Without));
        assert_eq!(all.get("Rien"), Some(&FrontCard::Without));
        assert_eq!(all.get("Inconnu"), None);
    }

    #[test]
    fn a_file_that_is_not_of_this_version_is_ignored() {
        let games = || json!({"Jeu": {"verdict": "absent"}});
        for (version, commit) in [(json!(2), COMMIT), (json!("1"), COMMIT), (Value::Null, COMMIT), (json!(1), "master"), (json!(1), "../../x")] {
            let body = json!({"version": version, "commit": commit, "games": games()}).to_string();
            assert_eq!(FrontCards::parse(body.as_bytes()), None, "{body}");
        }
        assert_eq!(FrontCards::parse(b"<html>"), None);
        let mut heavy = cards(games());
        assert!(FrontCards::parse(&heavy).is_some());
        heavy.resize(MAX_CARDS_BYTES + 1, b' ');
        assert_eq!(FrontCards::parse(&heavy), None);
    }

    #[test]
    fn a_name_that_leaves_its_folder_is_refused() {
        let long = format!("{}.png", "a".repeat(252));
        for file in ["../a.png", "a/b.png", "a\\b.png", "https://elsewhere.test/a.png", "a..png", "a\n.png", "a\0.png", ".png", "a.jpg", "a", "", &long] {
            assert_eq!(read(with("file", json!(file))), None, "{file:?}");
        }
        assert!(read(with("file", json!(long[1..]))).is_some());
        assert!(read(with("file", json!("a?b#c%2F@d.png"))).is_some());
        assert_eq!(covers::encode("a?b#c%2F@d.png"), "a%3Fb%23c%252F%40d.png");
    }

    #[test]
    fn a_picture_that_does_not_add_up_is_refused() {
        for (key, value) in [
            ("crop", json!([100, 0, 512, 512])), ("crop", json!([0, 0, 0, 512])),
            ("crop", json!([0, 0, 4294967295u32, 600])), ("crop", json!([-1, 0, 512, 512])),
            ("crop", json!([0, 0, 600])), ("crop", json!([0, 0, 600, 300])),
            ("fit", json!([0, 512])), ("fit", json!([513, 513])), ("fit", json!([512, 200])),
            ("size", json!([2049, 600])), ("size", json!([0, 0])), ("size", json!([300, 300])),
            ("bytes", json!(0)), ("bytes", json!(MAX_BYTES + 1)),
            ("sha256", json!("ab")), ("sha256", json!("g".repeat(64))),
            ("verdict", json!("maybe")), ("verdict", Value::Null),
        ] {
            assert_eq!(read(with(key, value.clone())), None, "{key} {value}");
        }
    }

    #[test]
    fn a_wrong_card_costs_only_itself() {
        let body = cards(json!({"Bon": with("bytes", json!(1)), "Faux": with("fit", json!([0, 0])), "Nul": 3}));
        let all = FrontCards::parse(&body).unwrap();
        assert!(all.get("Bon").is_some());
        assert_eq!((all.get("Faux"), all.get("Nul")), (None, None));
    }
}
