//! A game's cheats: `Cheats/<SYS>/<stem>.cht`, in RetroArch's own format, so a file from
//! RetroArch or libretro's database works as it is. Which cheats are on is kept in the same
//! file (`cheatN_enable`), as RetroArch does.

use std::path::{Path, PathBuf};

use crate::Platform;

pub const CHEATS_DIR: &str = "Cheats";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cheat {
    pub desc: String,
    pub code: String,
    pub enabled: bool,
}

/// Where the game's cheats are, or would be.
pub fn cheat_path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    root.join(CHEATS_DIR)
        .join(platform.dir_name())
        .join(format!("{stem}.cht"))
}

/// The game's cheat file, its name's case aside.
pub fn find_cheats(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(CHEATS_DIR).join(platform.dir_name());
    let want = format!("{stem}.cht").to_lowercase();
    std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.to_lowercase() == want)
        .map(|n| dir.join(n))
}

pub fn read_cheats(path: &Path) -> std::io::Result<Vec<Cheat>> {
    Ok(parse_cheats(&String::from_utf8_lossy(&std::fs::read(path)?)))
}

pub fn write_cheats(path: &Path, cheats: &[Cheat]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic_write(path, format_cheats(cheats).as_bytes())
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    let v = v.strip_prefix('"').unwrap_or(v);
    let v = v.strip_suffix('"').unwrap_or(v);
    v.replace("\\\"", "\"")
}

/// The cheats of a `.cht` file, in order. A cheat with no code is left out: there is nothing
/// to turn on.
pub fn parse_cheats(text: &str) -> Vec<Cheat> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut found: Vec<(usize, Cheat)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let Some(rest) = key.strip_prefix("cheat") else {
            continue;
        };
        let Some((n, field)) = rest.split_once('_') else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else {
            continue;
        };
        let at = match found.iter().position(|(i, _)| *i == n) {
            Some(at) => at,
            None => {
                found.push((
                    n,
                    Cheat {
                        desc: String::new(),
                        code: String::new(),
                        enabled: false,
                    },
                ));
                found.len() - 1
            }
        };
        let cheat = &mut found[at].1;
        match field {
            "desc" => cheat.desc = unquote(value),
            "code" => cheat.code = unquote(value),
            "enable" => cheat.enabled = unquote(value).eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    found.sort_by_key(|(n, _)| *n);
    found
        .into_iter()
        .map(|(n, mut c)| {
            if c.desc.trim().is_empty() {
                c.desc = format!("Cheat {}", n + 1);
            }
            c
        })
        .filter(|c| !c.code.trim().is_empty())
        .collect()
}

pub fn format_cheats(cheats: &[Cheat]) -> String {
    let mut out = format!("cheats = {}\n", cheats.len());
    for (n, c) in cheats.iter().enumerate() {
        out.push_str(&format!(
            "\ncheat{n}_desc = \"{}\"\ncheat{n}_code = \"{}\"\ncheat{n}_enable = {}\n",
            c.desc.replace('"', "\\\""),
            c.code.replace('"', "\\\""),
            c.enabled
        ));
    }
    out
}

/// The codes to hand the core: the cheats that are on.
pub fn enabled_codes(cheats: &[Cheat]) -> Vec<String> {
    cheats
        .iter()
        .filter(|c| c.enabled)
        .map(|c| c.code.trim().to_string())
        .collect()
}

/// A cheat that sets one of the core's own options (FinalBurn Neo reads a set's cheat file and
/// offers each cheat as an option): its code is `option:<key>=<value>`.
pub const OPTION_CHEAT: &str = "option:";

/// The option an option cheat sets, if the code is one.
pub fn option_key(code: &str) -> Option<&str> {
    code.strip_prefix(OPTION_CHEAT)?.split_once('=').map(|(key, _)| key)
}

/// "3 - Mission 4" -> "Mission 4" (FinalBurn Neo numbers its values).
fn option_value_label(value: &str) -> &str {
    value
        .split_once(" - ")
        .filter(|(n, _)| n.trim().parse::<u32>().is_ok())
        .map(|(_, label)| label.trim())
        .unwrap_or(value)
}

/// The cheats a core offers as options (key, name, values, the first value being off), one per
/// value that is not off, all off: a cheat with several values reads "Name: value".
pub fn option_cheat_list(options: &[(String, String, Vec<String>)]) -> Vec<Cheat> {
    options
        .iter()
        .flat_map(|(key, name, values)| {
            let several = values.len() > 2;
            values.iter().skip(1).map(move |value| Cheat {
                desc: match several {
                    true => format!("{name}: {}", option_value_label(value)),
                    false => name.clone(),
                },
                code: format!("{OPTION_CHEAT}{key}={value}"),
                enabled: false,
            })
        })
        .collect()
}

/// The cheats `fresh` lists, each left on if it was on in `saved`.
pub fn merge_cheats(fresh: Vec<Cheat>, saved: &[Cheat]) -> Vec<Cheat> {
    fresh
        .into_iter()
        .map(|mut c| {
            c.enabled = saved.iter().any(|s| s.enabled && s.code == c.code);
            c
        })
        .collect()
}
