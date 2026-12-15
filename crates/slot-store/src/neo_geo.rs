//! The Neo Geo's BIOS and region, chosen in Settings > Game, as slot. for Android offers them:
//! Auto, the home console (AES), the arcade board (MVS) or the Universe BIOS, in Europe, the USA
//! or Japan. Both cores take them as options: Geolith's system and region, FinalBurn Neo's
//! "Neo-Geo mode". A BIOS the card lacks falls back to Auto rather than to a black screen.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NeoGeoBios {
    #[default]
    Auto,
    Aes,
    Mvs,
    UniBios,
}

impl NeoGeoBios {
    pub const ALL: [NeoGeoBios; 4] = [
        NeoGeoBios::Auto,
        NeoGeoBios::Aes,
        NeoGeoBios::Mvs,
        NeoGeoBios::UniBios,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NeoGeoBios::Auto => "auto",
            NeoGeoBios::Aes => "aes",
            NeoGeoBios::Mvs => "mvs",
            NeoGeoBios::UniBios => "unibios",
        }
    }

    pub fn parse(s: &str) -> Option<NeoGeoBios> {
        NeoGeoBios::ALL.into_iter().find(|b| b.as_str() == s.trim())
    }

    pub fn step(self, right: bool) -> NeoGeoBios {
        step(&NeoGeoBios::ALL, self, right)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NeoGeoRegion {
    Europe,
    #[default]
    Usa,
    Japan,
}

impl NeoGeoRegion {
    pub const ALL: [NeoGeoRegion; 3] = [NeoGeoRegion::Europe, NeoGeoRegion::Usa, NeoGeoRegion::Japan];

    pub fn as_str(self) -> &'static str {
        match self {
            NeoGeoRegion::Europe => "eu",
            NeoGeoRegion::Usa => "us",
            NeoGeoRegion::Japan => "jp",
        }
    }

    pub fn parse(s: &str) -> Option<NeoGeoRegion> {
        NeoGeoRegion::ALL.into_iter().find(|r| r.as_str() == s.trim())
    }

    pub fn step(self, right: bool) -> NeoGeoRegion {
        step(&NeoGeoRegion::ALL, self, right)
    }
}

fn step<T: Copy + PartialEq>(all: &[T], at: T, right: bool) -> T {
    let n = all.len();
    let i = all.iter().position(|x| *x == at).unwrap_or(0);
    all[if right { (i + 1) % n } else { (i + n - 1) % n }]
}

static CHOICE: AtomicU8 = AtomicU8::new(0x01);

/// What the next Neo Geo game starts with (Settings > Game sets it, the cores read it).
pub fn set_neo_geo_choice(bios: NeoGeoBios, region: NeoGeoRegion) {
    let b = NeoGeoBios::ALL.iter().position(|x| *x == bios).unwrap_or(0) as u8;
    let r = NeoGeoRegion::ALL.iter().position(|x| *x == region).unwrap_or(1) as u8;
    CHOICE.store(b << 4 | r, Ordering::Relaxed);
}

pub fn neo_geo_choice() -> (NeoGeoBios, NeoGeoRegion) {
    let v = CHOICE.load(Ordering::Relaxed);
    (
        NeoGeoBios::ALL[usize::from(v >> 4).min(3)],
        NeoGeoRegion::ALL[usize::from(v & 0xf).min(2)],
    )
}

/// The BIOS a Neo Geo card holds, as far as the choice needs to know.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NeoGeoBioses {
    /// The home console's own BIOS for the region (aes.zip, or neo-epo.bin / neo-po.bin in
    /// neogeo.zip).
    pub aes: bool,
    /// The Universe BIOS (uni-bios_*.rom in neogeo.zip).
    pub unibios: bool,
}

fn zip_names(path: &Path) -> Vec<String> {
    std::fs::File::open(path)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
        .map(|z| z.file_names().map(str::to_ascii_lowercase).collect())
        .unwrap_or_default()
}

/// What the BIOS archives in `dirs` (tried in order, first found wins for each) hold.
pub fn neo_geo_bioses(dirs: &[&Path], region: NeoGeoRegion) -> NeoGeoBioses {
    let neogeo = dirs.iter().map(|d| d.join("neogeo.zip")).find(|p| p.is_file());
    let names = neogeo.as_deref().map(zip_names).unwrap_or_default();
    let aes_rom = match region {
        NeoGeoRegion::Japan => "neo-po.bin",
        _ => "neo-epo.bin",
    };
    let has = |n: &str| names.iter().any(|x| x == n);
    NeoGeoBioses {
        aes: dirs.iter().any(|d| d.join("aes.zip").is_file()) || (has("000-lo.lo") && has(aes_rom)),
        unibios: names.iter().any(|n| n.starts_with("uni-bios")),
    }
}

/// The choice, the BIOS the card lacks taken back to Auto.
pub fn usable_bios(bios: NeoGeoBios, have: NeoGeoBioses) -> NeoGeoBios {
    match bios {
        NeoGeoBios::Aes if !have.aes => NeoGeoBios::Auto,
        NeoGeoBios::UniBios if !have.unibios => NeoGeoBios::Auto,
        b => b,
    }
}

/// Geolith's geolith_system_type: Auto is the AES when its BIOS is there, else the MVS.
pub fn geolith_system(bios: NeoGeoBios, have: NeoGeoBioses) -> &'static str {
    match usable_bios(bios, have) {
        NeoGeoBios::Auto | NeoGeoBios::Aes if have.aes => "aes",
        NeoGeoBios::UniBios => "uni",
        _ => "mvs",
    }
}

/// Geolith's geolith_region.
pub fn geolith_region(region: NeoGeoRegion) -> &'static str {
    region.as_str()
}

/// FinalBurn Neo's fbneo-neogeo-mode. Auto keeps the set's own DIP switch (the MVS) unless the
/// AES BIOS is there, as slot. for Android.
pub fn fbneo_neogeo_mode(bios: NeoGeoBios, region: NeoGeoRegion, have: NeoGeoBioses) -> &'static str {
    let aes = match region {
        NeoGeoRegion::Japan => "AES_JAP",
        _ => "AES_EUR",
    };
    let mvs = match region {
        NeoGeoRegion::Europe => "MVS_EUR",
        NeoGeoRegion::Usa => "MVS_USA",
        NeoGeoRegion::Japan => "MVS_JAP",
    };
    match usable_bios(bios, have) {
        NeoGeoBios::Auto if have.aes => aes,
        NeoGeoBios::Auto => "DIPSWITCH",
        NeoGeoBios::Aes => aes,
        NeoGeoBios::Mvs => mvs,
        NeoGeoBios::UniBios => "UNIBIOS",
    }
}

/// Where FinalBurn Neo reads a set's own cheat file: `<system>/fbneo/cheats/<set>.ini`, the
/// system folder being the card's BIOS folder.
pub fn fbneo_cheat_ini(bios_dir: &Path, set: &str) -> std::path::PathBuf {
    bios_dir
        .join("fbneo")
        .join("cheats")
        .join(format!("{}.ini", set.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: NeoGeoBioses = NeoGeoBioses { aes: false, unibios: false };
    const ALL: NeoGeoBioses = NeoGeoBioses { aes: true, unibios: true };

    #[test]
    fn a_missing_bios_falls_back_to_auto() {
        assert_eq!(usable_bios(NeoGeoBios::Aes, NONE), NeoGeoBios::Auto);
        assert_eq!(usable_bios(NeoGeoBios::UniBios, NONE), NeoGeoBios::Auto);
        assert_eq!(usable_bios(NeoGeoBios::Mvs, NONE), NeoGeoBios::Mvs);
        assert_eq!(usable_bios(NeoGeoBios::UniBios, ALL), NeoGeoBios::UniBios);
    }

    #[test]
    fn geolith_starts_on_the_mvs_without_the_aes_bios() {
        assert_eq!(geolith_system(NeoGeoBios::Auto, NONE), "mvs");
        assert_eq!(geolith_system(NeoGeoBios::Auto, ALL), "aes");
        assert_eq!(geolith_system(NeoGeoBios::Aes, NONE), "mvs");
        assert_eq!(geolith_system(NeoGeoBios::Mvs, ALL), "mvs");
        assert_eq!(geolith_system(NeoGeoBios::UniBios, ALL), "uni");
        assert_eq!(geolith_system(NeoGeoBios::UniBios, NONE), "mvs");
    }

    #[test]
    fn finalburn_neo_modes_follow_bios_and_region() {
        use NeoGeoRegion::*;
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::Auto, Usa, NONE), "DIPSWITCH");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::Auto, Japan, ALL), "AES_JAP");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::Aes, Europe, ALL), "AES_EUR");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::Mvs, Usa, NONE), "MVS_USA");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::Mvs, Japan, NONE), "MVS_JAP");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::UniBios, Usa, ALL), "UNIBIOS");
        assert_eq!(fbneo_neogeo_mode(NeoGeoBios::UniBios, Usa, NONE), "DIPSWITCH");
    }

    #[test]
    fn the_choice_survives_the_round_trip() {
        for b in NeoGeoBios::ALL {
            assert_eq!(NeoGeoBios::parse(b.as_str()), Some(b));
            for r in NeoGeoRegion::ALL {
                set_neo_geo_choice(b, r);
                assert_eq!(neo_geo_choice(), (b, r));
            }
        }
        set_neo_geo_choice(NeoGeoBios::Auto, NeoGeoRegion::Usa);
        assert_eq!(NeoGeoRegion::Usa.step(true), NeoGeoRegion::Japan);
        assert_eq!(NeoGeoRegion::Europe.step(false), NeoGeoRegion::Japan);
        assert_eq!(NeoGeoBios::UniBios.step(true), NeoGeoBios::Auto);
    }

    #[test]
    fn the_bios_archives_are_read_by_name() {
        let dir = std::env::temp_dir().join(format!("slot-neo-bios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("neogeo.zip")).unwrap();
        let mut z = zip::ZipWriter::new(file);
        for name in ["000-lo.lo", "neo-epo.bin", "uni-bios_4_0.rom"] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, b"x").unwrap();
        }
        z.finish().unwrap();
        let have = neo_geo_bioses(&[&dir], NeoGeoRegion::Europe);
        assert_eq!(have, ALL);
        let japan = neo_geo_bioses(&[&dir], NeoGeoRegion::Japan);
        assert!(!japan.aes, "the Japanese AES needs neo-po.bin");
        assert_eq!(neo_geo_bioses(&[&dir.join("missing")], NeoGeoRegion::Usa), NONE);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
