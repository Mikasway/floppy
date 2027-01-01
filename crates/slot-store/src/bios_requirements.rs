use std::path::{Path, PathBuf};

use super::{folder_of, BIOS_DIR};
use crate::{Core, Platform};

pub(super) struct Rule {
    pub any_of: &'static [&'static str],
    pub places: Vec<PathBuf>,
    pub folder: PathBuf,
    condition: &'static str,
}

pub(super) fn rule(
    root: &Path,
    game_folder: Option<&Path>,
    extension: &str,
    platform: Platform,
    core: Core,
) -> Option<Rule> {
    let system = root.join(BIOS_DIR);
    match (platform, core) {
        (Platform::NeoGeo, Core::Geolith) => Some(Rule {
            any_of: &["neogeo.zip", "aes.zip"],
            places: vec![system.join("neogeo.zip"), system.join("aes.zip")],
            folder: system,
            condition: "geolith",
        }),
        (Platform::NeoGeo, Core::Fbneo) => {
            let folder = system.join("fbneo");
            let places = [game_folder, Some(&folder), Some(&system)]
                .into_iter()
                .flatten()
                .flat_map(|dir| [dir.join("neogeo.zip"), dir.join("neogeo.7z")])
                .collect();
            Some(Rule {
                any_of: &["neogeo.zip"],
                places,
                folder,
                condition: "fbneo",
            })
        }
        (Platform::Nes, Core::Fceumm | Core::Nestopia) if extension == "fds" => Some(Rule {
            any_of: &["disksys.rom"],
            places: vec![system.join("disksys.rom")],
            folder: system,
            condition: "fds",
        }),
        (Platform::Dc, Core::Nodosumi) => {
            let folder = system.join("dc");
            Some(Rule {
                any_of: &["boot.bin"],
                places: vec![folder.join("boot.bin")],
                folder,
                condition: "nodosumi",
            })
        }
        _ => None,
    }
}

/// A required BIOS group and the files found in its search locations.
pub struct BiosRequirement {
    pub condition: &'static str,
    pub any_of: &'static [&'static str],
    pub folder: String,
    pub present: Vec<String>,
}

/// Inspect the shared BIOS locations and the platform's game folder without opening BIOS files.
pub fn bios_inventory(root: &Path, platform: Platform) -> Vec<BiosRequirement> {
    let Ok(root) = root.canonicalize() else {
        return Vec::new();
    };
    let games = root.join("Games").join(platform.dir_name());
    let mut requirements: Vec<BiosRequirement> = Vec::new();
    for core in Core::ALL.into_iter().filter(|core| core.runs(platform)) {
        for extension in platform.extensions() {
            let Some(rule) = rule(&root, Some(&games), extension, platform, core) else {
                continue;
            };
            if requirements
                .iter()
                .any(|entry| entry.condition == rule.condition)
            {
                continue;
            }
            let present = rule
                .places
                .iter()
                .filter_map(|path| {
                    let real = path.canonicalize().ok()?;
                    if !real.starts_with(&root) || !real.is_file() {
                        return None;
                    }
                    let folder = folder_of(&root, path.parent()?);
                    Some(format!("{folder}{}", path.file_name()?.to_str()?))
                })
                .collect();
            requirements.push(BiosRequirement {
                condition: rule.condition,
                any_of: rule.any_of,
                folder: folder_of(&root, &rule.folder),
                present,
            });
        }
    }
    requirements
}
