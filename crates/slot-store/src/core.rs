use std::collections::HashMap;
use std::path::Path;

use crate::Platform;

pub const SELECTED_CORE_FILE: &str = "Config/selected_core.txt";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Core {
    #[default]
    Mgba,
    Gpsp,
    Gambatte,
    Pcsx,
    Snes9x,
    Fceumm,
    Ppsspp,
    Snes9x2005,
    GenesisPlusGx,
    #[cfg(feature = "nds")]
    Dsperate,
    Geolith,
    Fbneo,
    Nestopia,
    Nodosumi,
    #[cfg(feature = "nds")]
    MelonDs,
    Tic80,
}

static SNES_DEFAULT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The core a SNES game runs on when none was chosen for it: the light Snes9x 2005 unless the
/// player asked for the full Snes9x.
pub fn set_default_snes_core(core: Core) {
    SNES_DEFAULT.store(core != Core::Snes9x, std::sync::atomic::Ordering::Relaxed);
}

pub fn default_snes_core() -> Core {
    match SNES_DEFAULT.load(std::sync::atomic::Ordering::Relaxed) {
        true => Core::Snes9x2005,
        false => Core::Snes9x,
    }
}

impl Core {
    #[cfg(not(feature = "nds"))]
    pub const ALL: [Core; 14] = [
        Core::Mgba,
        Core::Gpsp,
        Core::Gambatte,
        Core::Pcsx,
        Core::Snes9x,
        Core::Fceumm,
        Core::Ppsspp,
        Core::Snes9x2005,
        Core::GenesisPlusGx,
        Core::Geolith,
        Core::Fbneo,
        Core::Nestopia,
        Core::Nodosumi,
        Core::Tic80,
    ];
    #[cfg(feature = "nds")]
    pub const ALL: [Core; 16] = [
        Core::Mgba,
        Core::Gpsp,
        Core::Gambatte,
        Core::Pcsx,
        Core::Snes9x,
        Core::Fceumm,
        Core::Ppsspp,
        Core::Snes9x2005,
        Core::GenesisPlusGx,
        Core::Dsperate,
        Core::Geolith,
        Core::Fbneo,
        Core::Nestopia,
        Core::Nodosumi,
        Core::MelonDs,
        Core::Tic80,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Core::Mgba => "mgba",
            Core::Gpsp => "gpsp",
            Core::Gambatte => "gambatte",
            Core::Pcsx => "pcsx_rearmed",
            Core::Snes9x => "snes9x",
            Core::Fceumm => "fceumm",
            Core::Ppsspp => "ppsspp",
            Core::Snes9x2005 => "snes9x2005_plus",
            Core::GenesisPlusGx => "genesis_plus_gx",
            Core::Geolith => "geolith",
            Core::Fbneo => "fbneo",
            Core::Nestopia => "nestopia",
            Core::Nodosumi => "nodosumi",
            Core::Tic80 => "tic80",
            #[cfg(feature = "nds")]
            Core::Dsperate => "dsperate",
            #[cfg(feature = "nds")]
            Core::MelonDs => "melonds",
        }
    }

    /// False for a core whose states hold no game in progress. TIC-80's are only its persistent
    /// memory, the save itself: loading one would put an old save back and leave the game where
    /// it is.
    pub fn keeps_states(self) -> bool {
        self != Core::Tic80
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            Core::Mgba => "mGBA",
            Core::Gpsp => "gpSP",
            Core::Gambatte => "Gambatte",
            Core::Pcsx => "PCSX",
            Core::Snes9x => "Snes9x",
            Core::Fceumm => "FCEUmm",
            Core::Ppsspp => "PPSSPP",
            Core::Snes9x2005 => "Snes9x 2005",
            Core::GenesisPlusGx => "Genesis Plus GX",
            Core::Geolith => "Geolith",
            Core::Fbneo => "FinalBurn Neo",
            Core::Nestopia => "Nestopia",
            Core::Nodosumi => "Nodosumi",
            Core::Tic80 => "TIC-80",
            #[cfg(feature = "nds")]
            Core::Dsperate => "DSperate",
            #[cfg(feature = "nds")]
            Core::MelonDs => "melonDS",
        }
    }

    pub fn parse(s: &str) -> Option<Core> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mgba" => Some(Core::Mgba),
            "gpsp" => Some(Core::Gpsp),
            "gambatte" => Some(Core::Gambatte),
            "pcsx_rearmed" | "pcsx" => Some(Core::Pcsx),
            "snes9x" => Some(Core::Snes9x),
            "fceumm" => Some(Core::Fceumm),
            "ppsspp" => Some(Core::Ppsspp),
            "snes9x2005_plus" | "snes9x2005" => Some(Core::Snes9x2005),
            "genesis_plus_gx" | "gpgx" => Some(Core::GenesisPlusGx),
            "geolith" => Some(Core::Geolith),
            "fbneo" => Some(Core::Fbneo),
            "nestopia" => Some(Core::Nestopia),
            "nodosumi" => Some(Core::Nodosumi),
            "tic80" => Some(Core::Tic80),
            #[cfg(feature = "nds")]
            "dsperate" => Some(Core::Dsperate),
            #[cfg(feature = "nds")]
            "melonds" => Some(Core::MelonDs),
            _ => None,
        }
    }

    pub fn runs(self, platform: Platform) -> bool {
        match self {
            #[cfg(feature = "nds")]
            _ if platform == Platform::Nds => matches!(self, Core::Dsperate | Core::MelonDs),
            Core::Mgba => !platform.is_console(),
            Core::Gpsp => platform.hardware() == Platform::Gba,
            Core::Gambatte => matches!(platform, Platform::Gb | Platform::Gbc),
            Core::Pcsx => platform == Platform::Ps1,
            Core::Nodosumi => platform == Platform::Dc,
            Core::Tic80 => platform == Platform::Tic80,
            Core::Snes9x | Core::Snes9x2005 => platform == Platform::Snes,
            Core::Fceumm | Core::Nestopia => platform == Platform::Nes,
            Core::Ppsspp => platform == Platform::Psp,
            Core::Geolith | Core::Fbneo => platform == Platform::NeoGeo,
            Core::GenesisPlusGx => matches!(platform, Platform::Md | Platform::Sms | Platform::Gg),
            #[cfg(feature = "nds")]
            Core::Dsperate | Core::MelonDs => false,
        }
    }

    pub fn pair(platform: Platform) -> [Core; 2] {
        match platform {
            Platform::Gba | Platform::Gbav => [Core::Mgba, Core::Gpsp],
            Platform::Gb | Platform::Gbc => [Core::Mgba, Core::Gambatte],
            Platform::Ps1 => [Core::Pcsx, Core::Pcsx],
            Platform::Dc => [Core::Nodosumi, Core::Nodosumi],
            Platform::Tic80 => [Core::Tic80, Core::Tic80],
            Platform::Snes => [Core::Snes9x2005, Core::Snes9x],
            Platform::Nes => [Core::Nestopia, Core::Fceumm],
            Platform::Psp => [Core::Ppsspp, Core::Ppsspp],
            Platform::NeoGeo => [Core::Geolith, Core::Geolith],
            // None plays it: slot hands it over before a core is asked for.
            Platform::Port => [Core::Mgba, Core::Mgba],
            Platform::Md | Platform::Sms | Platform::Gg => [Core::GenesisPlusGx, Core::GenesisPlusGx],
            #[cfg(feature = "nds")]
            Platform::Nds => [Core::Dsperate, Core::MelonDs],
        }
    }
}

pub fn read_selected_cores(root: &Path) -> HashMap<String, Core> {
    crate::ini::read(root, SELECTED_CORE_FILE)
        .into_iter()
        .filter_map(|(stem, name)| Core::parse(&name).map(|core| (stem, core)))
        .collect()
}

pub fn core_for_platform(root: &Path, stem: &str, platform: Platform, gb_core: Core) -> Core {
    let mut lines = crate::ini::read(root, SELECTED_CORE_FILE);
    lines
        .remove(&core_key(platform, stem))
        .or_else(|| lines.remove(stem))
        .as_deref()
        .and_then(Core::parse)
        .filter(|core| core.runs(platform) && platform != Platform::NeoGeo)
        .unwrap_or_else(|| match platform {
            Platform::Gb | Platform::Gbc if gb_core.runs(platform) => gb_core,
            Platform::Ps1 => Core::Pcsx,
            Platform::Dc => Core::Nodosumi,
            Platform::Tic80 => Core::Tic80,
            Platform::Snes => snes_core_for(root, stem),
            Platform::Nes => nes_core_for(root, stem),
            Platform::Psp => Core::Ppsspp,
            Platform::NeoGeo => Core::Geolith,
            Platform::Md | Platform::Sms | Platform::Gg => Core::GenesisPlusGx,
            #[cfg(feature = "nds")]
            Platform::Nds => match has_states(root, Platform::Nds, Core::MelonDs, stem) {
                true => Core::MelonDs,
                false => Core::Dsperate,
            },
            _ => Core::Mgba,
        })
}

/// A game left mid-play on the full Snes9x stays on it, so its resume state still opens; the
/// light core is for everything else.
fn snes_core_for(root: &Path, stem: &str) -> Core {
    let default = default_snes_core();
    if default == Core::Snes9x {
        return default;
    }
    match left_mid_play(root, Platform::Snes, Core::Snes9x, stem) {
        true => Core::Snes9x,
        false => default,
    }
}

/// Nestopia for the NES, unless the game has states on FCEUmm (the NES core before it): its
/// resume, a resume moved aside, or states saved by hand. It stays there, so they still open.
fn nes_core_for(root: &Path, stem: &str) -> Core {
    match has_states(root, Platform::Nes, Core::Fceumm, stem) {
        true => Core::Fceumm,
        false => Core::Nestopia,
    }
}

/// Any `.state` in the game's folder for that core: the resume, a retired one
/// (`resume-refused-<stamp>.state`) or a state saved by hand. Stops at the first one found.
fn has_states(root: &Path, platform: Platform, core: Core, stem: &str) -> bool {
    let dir = root
        .join("States")
        .join(platform.dir_name())
        .join(core.as_str())
        .join(stem);
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some("state"))
    })
}

fn left_mid_play(root: &Path, platform: Platform, core: Core, stem: &str) -> bool {
    root.join("States")
        .join(platform.dir_name())
        .join(core.as_str())
        .join(stem)
        .join("resume.state")
        .is_file()
}

pub fn write_selected_core(
    root: &Path,
    platform: Platform,
    stem: &str,
    core: Core,
) -> std::io::Result<()> {
    let path = root.join(SELECTED_CORE_FILE);
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let bare = crate::ini::set(&existing, stem, None)?;
    let out = crate::ini::set(&bare, &core_key(platform, stem), Some(core.as_str()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic::atomic_write(&path, out.as_bytes())
}

fn core_key(platform: Platform, stem: &str) -> String {
    format!("{}/{stem}", platform.dir_name())
}
