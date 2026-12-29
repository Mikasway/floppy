use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Platform {
    #[default]
    Gba,
    Gb,
    Gbc,
    Gbav,
    Ps1,
    Dc,
    Snes,
    Nes,
    Psp,
    Md,
    Sms,
    Gg,
    #[cfg(feature = "nds")]
    Nds,
    NeoGeo,
    /// Not a console: a free game brought from the PC, run beside slot by `external/port.sh`.
    Port,
}

impl Platform {
    pub const CONSOLE_VIDEO: [Platform; 9] = [
        Self::Nes, Self::Snes, Self::Md, Self::Sms, Self::Gg, Self::Ps1, Self::Psp, Self::NeoGeo,
        Self::Dc,
    ];

    #[cfg(not(feature = "nds"))]
    pub const ALL: [Platform; 14] = [
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
        Platform::Gg,
        Platform::Nes,
        Platform::Sms,
        Platform::Snes,
        Platform::Md,
        Platform::Ps1,
        Platform::Dc,
        Platform::Psp,
        Platform::NeoGeo,
        Platform::Port,
    ];
    #[cfg(feature = "nds")]
    pub const ALL: [Platform; 15] = [
        Platform::Nds,
        Platform::Gba,
        Platform::Gbav,
        Platform::Gbc,
        Platform::Gb,
        Platform::Gg,
        Platform::Nes,
        Platform::Sms,
        Platform::Snes,
        Platform::Md,
        Platform::Ps1,
        Platform::Dc,
        Platform::Psp,
        Platform::NeoGeo,
        Platform::Port,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Platform::Gba => "Game Boy Advance",
            Platform::Gb => "Game Boy",
            Platform::Gbc => "Game Boy Color",
            Platform::Gbav => "Game Boy Advance Video",
            Platform::Ps1 => "PlayStation",
            Platform::Dc => "Dreamcast",
            Platform::Snes => "Super Nintendo",
            Platform::Nes => "Nintendo Entertainment System",
            Platform::Psp => "PlayStation Portable",
            Platform::Md => "Mega Drive",
            Platform::Sms => "Master System",
            Platform::Gg => "Game Gear",
            Platform::NeoGeo => "Neo Geo",
            Platform::Port => "PortMaster",
            #[cfg(feature = "nds")]
            Platform::Nds => "Nintendo DS",
        }
    }

    pub fn dir_name(self) -> &'static str {
        match self {
            Platform::Gba => "GBA",
            Platform::Gb => "GB",
            Platform::Gbc => "GBC",
            Platform::Gbav => "GBAV",
            Platform::Ps1 => "PS1",
            Platform::Dc => "DC",
            Platform::Snes => "SNES",
            Platform::Nes => "NES",
            Platform::Psp => "PSP",
            Platform::Md => "MD",
            Platform::Sms => "SMS",
            Platform::Gg => "GG",
            Platform::NeoGeo => "NEOGEO",
            Platform::Port => "PORTS",
            #[cfg(feature = "nds")]
            Platform::Nds => "NDS",
        }
    }

    pub fn hardware(self) -> Platform {
        match self {
            Platform::Gbav => Platform::Gba,
            p => p,
        }
    }

    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Platform::Gba | Platform::Gbav => &["gba"],
            Platform::Gb | Platform::Gbc => &["gb", "gbc"],
            Platform::Ps1 => &["cue", "chd", "m3u", "pbp", "iso"],
            Platform::Dc => &["gdi", "chd", "cdi", "cue", "m3u"],
            Platform::Snes => &["sfc", "smc", "swc", "fig"],
            Platform::Nes => &["nes", "fds", "unf", "unif"],
            Platform::Psp => &["iso", "cso", "pbp", "chd"],
            Platform::Md => &["md", "gen", "smd", "bin", "68k", "sgd"],
            Platform::Sms => &["sms"],
            Platform::Gg => &["gg"],
            Platform::NeoGeo => &["neo", "zip"],
            Platform::Port => &["port"],
            #[cfg(feature = "nds")]
            Platform::Nds => &["nds"],
        }
    }

    pub fn picture(self) -> (u32, u32) {
        match self {
            Platform::Gba | Platform::Gbav => (240, 160),
            Platform::Gb | Platform::Gbc => (160, 144),
            // Drawn at the core's own size by the video pass; this is the fitted 240x160 copy.
            Platform::Ps1
            | Platform::Dc
            | Platform::Snes
            | Platform::Nes
            | Platform::Psp
            | Platform::Md
            | Platform::Sms
            | Platform::Gg
            | Platform::NeoGeo
            | Platform::Port => (240, 160),
            #[cfg(feature = "nds")]
            Platform::Nds => (256, 192),
        }
    }

    /// A console whose picture is drawn at the core's own resolution (PlayStation, Super
    /// Nintendo, NES, the Sega systems) rather than in the 240x160 handheld buffer.
    pub fn is_console(self) -> bool {
        matches!(
            self,
            Platform::Ps1
                | Platform::Dc
                | Platform::Snes
                | Platform::Nes
                | Platform::Psp
                | Platform::Md
                | Platform::Sms
                | Platform::Gg
                | Platform::NeoGeo
                | Platform::Port
        )
    }

    /// A cartridge ROM this platform plays can be kept in a .zip. Discs are too big to unpack
    /// for every game, and a Neo Geo .zip is a romset, not an archive around one ROM.
    pub fn takes_zip(self) -> bool {
        match self {
            Platform::Ps1 | Platform::Dc | Platform::Psp | Platform::NeoGeo | Platform::Port => false,
            #[cfg(feature = "nds")]
            Platform::Nds => false,
            _ => true,
        }
    }

    pub fn accepts(self, path: &Path) -> bool {
        if self.takes_zip() && crate::archive::is_zip(path) {
            return true;
        }
        if self == Platform::NeoGeo
            && path.file_name().and_then(|name| name.to_str()).is_some_and(|name| {
                name.eq_ignore_ascii_case("neogeo.zip") || name.eq_ignore_ascii_case("aes.zip")
            })
        {
            return false;
        }
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                self.extensions()
                    .iter()
                    .any(|k| ext.eq_ignore_ascii_case(k))
            })
    }
}
