//! Cover art for the home console games, from the libretro thumbnails.
//!
//! The slot art set behind Fetch Missing Art holds Game Boy labels only. For a PlayStation or
//! PSP game with no picture in Labels/, this looks the game's name up in the
//! list of boxarts libretro keeps for its console (named after No-Intro and Redump, as most
//! ROM sets are) and saves the best match as its label. The list is kept on the card for a
//! month, so a second run asks the server for the pictures alone.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use slot_store::{best_match, libretro_name, Cart, Platform};

use super::source::{self, Source};
use crate::update::UpdateFail;

pub const THUMBS: &str = "https://thumbnails.libretro.com/";
/// libretro's thumbnails also live on GitHub, one repository per console: used when the
/// thumbnail server answers with nothing (it served empty listings and 404s in December 2026).
const MIRROR_API: &str = "https://api.github.com/repos/libretro-thumbnails/";
pub(super) const MIRROR_RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";
const CACHE: &str = "Cache/art/covers";
const LIST_FRESH: Duration = Duration::from_secs(30 * 24 * 3600);

/// The console's folder on the thumbnail server.
pub fn system(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Nes => Some("Nintendo - Nintendo Entertainment System"),
        Platform::Snes => Some("Nintendo - Super Nintendo Entertainment System"),
        Platform::Ps1 => Some("Sony - PlayStation"),
        Platform::Dc => Some("Sega - Dreamcast"),
        Platform::Psp => Some("Sony - PlayStation Portable"),
        Platform::Md => Some("Sega - Mega Drive - Genesis"),
        Platform::Sms => Some("Sega - Master System - Mark III"),
        Platform::Gg => Some("Sega - Game Gear"),
        _ => None,
    }
}

/// The kind of picture a console's games are given: the PSP's UMD label is wide, as its
/// title screens are, where its boxes are tall; the others take their box.
pub fn folder(platform: Platform) -> &'static str {
    match platform {
        Platform::Psp => "Named_Titles",
        _ => "Named_Boxarts",
    }
}

/// The console games on the card with no picture of their own.
pub fn missing(root: &Path) -> Vec<Cart> {
    targets(root, false)
}

/// The console games a run fetches for: those with no picture, or every one when it replaces. A disc
/// console's game has two, its disc's and its case's.
pub fn targets(root: &Path, replace: bool) -> Vec<Cart> {
    slot_store::scan(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| replace || c.label.is_none() || super::fronts::wanted(root, c))
        .filter(|c| c.platform.is_console() && !matches!(c.platform, Platform::Port | Platform::Tic80))
        .collect()
}

/// A replaced picture saved under another name (a .jpg the player put there, now a .png)
/// would leave two: the old one goes.
pub fn retire_old_label(cart: &Cart, new: &Path) {
    if let Some(old) = cart.label.as_deref().filter(|old| *old != new) {
        // The shelf still draws the label under its old name, dated by what boot learned.
        crate::label_cache::forget_stamp(old);
        if !same_file(old, new) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Whether two names reach one file: on the card (FAT) `a.png` is `A.png`.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!(
            (std::fs::metadata(a), std::fs::metadata(b)),
            (Ok(x), Ok(y)) if x.dev() == y.dev() && x.ino() == y.ino()
        )
    }
    #[cfg(not(unix))]
    {
        matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
    }
}

/// `s` as a URL path segment.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The picture names (without .png) in a folder's `.index` (one file name a line) or, from a
/// server that has none, its HTML listing.
pub fn parse_listing(body: &str) -> Vec<String> {
    if !body.contains("href=") {
        let mut names: Vec<String> = body
            .lines()
            .map(str::trim)
            .filter_map(|l| l.strip_suffix(".png"))
            .map(str::to_string)
            .collect();
        names.sort();
        names.dedup();
        return names;
    }
    let html = body;
    let mut names: Vec<String> = html
        .split("href=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .filter(|href| !href.contains('/') && !href.starts_with('?'))
        .filter_map(|href| href.strip_suffix(".png"))
        .filter_map(decode)
        .map(|n| n.replace("&amp;", "&"))
        .collect();
    names.sort();
    names.dedup();
    names
}

fn list_path(root: &Path, platform: Platform) -> PathBuf {
    root.join(CACHE)
        .join(format!("{}-{}.txt", platform.dir_name(), folder(platform)))
}

fn cached_list(root: &Path, platform: Platform) -> Option<Vec<String>> {
    let path = list_path(root, platform);
    let age = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())?;
    if age > LIST_FRESH {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let names: Vec<String> = text.lines().map(str::to_string).collect();
    (!names.is_empty()).then_some(names)
}

/// The boxart names for the console, from the card when fresh, else from the server.
pub fn names(
    root: &Path,
    platform: Platform,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Vec<String>, UpdateFail> {
    if let Some(names) = cached_list(root, platform) {
        return Ok(names);
    }
    let sys = system(platform).ok_or(UpdateFail::Bad)?;
    let folder = format!("{THUMBS}{}/{}/", encode(sys), folder(platform));
    let listed = |url: &str| -> Result<Vec<String>, UpdateFail> {
        Ok(parse_listing(&String::from_utf8_lossy(&fetch(url)?)))
    };
    let names = match listed(&format!("{folder}.index")) {
        Ok(names) if !names.is_empty() => names,
        _ => match listed(&folder) {
            Ok(names) if !names.is_empty() => names,
            _ => mirror_names(platform, fetch)?,
        },
    };
    if names.is_empty() {
        return Err(UpdateFail::Bad);
    }
    let path = list_path(root, platform);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = super::make::write_replacing(&path, names.join("\n").as_bytes());
    Ok(names)
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

pub enum Got {
    Landed(PathBuf),
    Missed,
    Lost(UpdateFail),
}

/// Finds and saves the cover for one game.
pub fn fetch_one(
    root: &Path,
    cart: &Cart,
    names: &[String],
    replace: bool,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Got {
    let bytes = match cover(root, cart, names, fetch) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Got::Missed,
        Err(e) => return Got::Lost(e),
    };
    match super::kept::write(root, cart, &bytes, replace) {
        Ok(_) => Got::Landed(super::make::label_path(root, cart)),
        Err(_) => Got::Lost(UpdateFail::Space),
    }
}

/// The cover of one game, as a PNG: none when the server has no picture under its name.
pub fn cover(
    root: &Path,
    cart: &Cart,
    names: &[String],
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    match best_match(&cart.stem, names) {
        Some(name) => named(root, cart.platform, name, fetch),
        None => Ok(None),
    }
}

/// The console's picture of that name, as a PNG, from the server then from its mirror.
pub fn named(
    root: &Path,
    platform: Platform,
    name: &str,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    let Some(sys) = system(platform) else {
        return Ok(None);
    };
    let file = encode(&libretro_name(name));
    let urls = [
        format!("{THUMBS}{}/{}/{file}.png", encode(sys), folder(platform)),
        format!(
            "{MIRROR_RAW}{}/master/{}/{file}.png",
            mirror_repo(sys),
            folder(platform)
        ),
    ];
    for url in urls {
        match fetch(&url) {
            Ok(bytes) if is_png(&bytes) => {
                source::note(root, &bytes, Source::Libretro, source::region_named(name).as_deref());
                return Ok(Some(bytes));
            }
            Ok(_) | Err(UpdateFail::Download) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// The console's repository on GitHub: its server folder with `_` for spaces.
pub(super) fn mirror_repo(sys: &str) -> String {
    sys.replace(' ', "_")
}

/// The picture names of the console's folder, from its GitHub repository: the folder's tree
/// is found in the root's, then listed.
fn mirror_names(
    platform: Platform,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Vec<String>, UpdateFail> {
    let sys = system(platform).ok_or(UpdateFail::Bad)?;
    let tree = |url: &str| -> Result<serde_json::Value, UpdateFail> {
        serde_json::from_slice(&fetch(url)?).map_err(|_| UpdateFail::Bad)
    };
    let base = format!("{MIRROR_API}{}/git/trees/", mirror_repo(sys));
    let root = tree(&format!("{base}master"))?;
    let sha = root["tree"]
        .as_array()
        .and_then(|entries| {
            entries
                .iter()
                .find(|e| e["path"].as_str() == Some(folder(platform)))
        })
        .and_then(|e| e["sha"].as_str())
        .ok_or(UpdateFail::Bad)?
        .to_string();
    Ok(parse_tree(&tree(&format!("{base}{sha}"))?))
}

/// The picture names (without .png) in a GitHub tree listing.
pub fn parse_tree(tree: &serde_json::Value) -> Vec<String> {
    let mut names: Vec<String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["path"].as_str()?.strip_suffix(".png"))
        .map(str::to_string)
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neo_geo_game_is_a_label_target_but_a_handheld_one_or_a_port_is_not() {
        let d = tempfile::tempdir().unwrap();
        for (dir, file) in [("NEOGEO", "mslug.zip"), ("GBA", "game.gba"), ("PORTS", "Blobby Volley 2.port")] {
            let games = d.path().join("Games").join(dir);
            std::fs::create_dir_all(&games).unwrap();
            std::fs::write(games.join(file), b"x").unwrap();
        }
        let got: Vec<Platform> = targets(d.path(), false).iter().map(|c| c.platform).collect();
        assert_eq!(got, [Platform::NeoGeo]);
        assert!(targets(d.path(), true).iter().all(|c| c.platform != Platform::Port));
    }

    #[test]
    fn a_github_tree_gives_its_picture_names() {
        let tree = serde_json::json!({"sha": "a", "tree": [
            {"path": "ActRaiser (Europe).png", "type": "blob"},
            {"path": "ActRaiser (France).png", "type": "blob"},
            {"path": "notes.txt", "type": "blob"}
        ], "truncated": false});
        assert_eq!(parse_tree(&tree), ["ActRaiser (Europe)", "ActRaiser (France)"]);
    }

    #[test]
    fn the_mirror_is_found_by_the_server_folder() {
        assert_eq!(
            mirror_repo(system(Platform::Md).unwrap()),
            "Sega_-_Mega_Drive_-_Genesis"
        );
    }

    #[test]
    fn a_listing_gives_its_picture_names() {
        let html = r#"<a href="../">../</a>
<a href="Chrono%20Trigger%20%28USA%29.png">Chrono Trigger (USA).png</a>
<a href="Final%20Fantasy%20VII%20%28France%29%20%28Disc%201%29.png">x</a>
<a href="Tom%20_%20Jerry%20%28USA%29.png">x</a>
<a href="?C=N;O=D">Name</a>"#;
        assert_eq!(
            parse_listing(html),
            [
                "Chrono Trigger (USA)",
                "Final Fantasy VII (France) (Disc 1)",
                "Tom _ Jerry (USA)"
            ]
        );
    }

    #[test]
    fn an_index_file_lists_one_picture_a_line() {
        assert_eq!(
            parse_listing("Chrono Trigger (USA).png\nEarthBound (USA).png\n\n"),
            ["Chrono Trigger (USA)", "EarthBound (USA)"]
        );
    }

    #[test]
    fn a_name_is_sent_as_one_path_segment() {
        assert_eq!(encode("Tom _ Jerry (USA)"), "Tom%20_%20Jerry%20%28USA%29");
        assert_eq!(decode("Pok%C3%A9mon").as_deref(), Some("Pokémon"));
    }

    #[test]
    fn a_rom_finds_its_cover_by_title_and_region() {
        let names: Vec<String> = [
            "Secret of Mana (USA)",
            "Secret of Mana (France)",
            "Secret of Mana (Germany)",
            "Super Mario All-Stars (Europe)",
            "Super Mario All-Stars (USA)",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(best_match("Secret of Mana (France)", &names), Some("Secret of Mana (France)"));
        assert_eq!(best_match("Secret of Mana", &names), Some("Secret of Mana (USA)"));
        assert_eq!(
            best_match("Super Mario All-Stars (Europe)", &names),
            Some("Super Mario All-Stars (Europe)")
        );
    }
}
