//! The platforms of RomM that have a shelf here.

use slot_store::Platform;

const MIB: u64 = 1024 * 1024;
const CART: u64 = 64 * MIB;
/// The biggest file a FAT card can hold.
const DISC: u64 = u32::MAX as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub platform: Platform,
    /// The biggest game installed, in bytes.
    pub max: u64,
}

/// Where the games of RomM's platform `slug` go; none when nothing here plays them. The slugs are
/// those of `UniversalPlatformSlug`, in RomM's `backend/utils/platform_slugs.py`.
pub fn target(slug: &str) -> Option<Target> {
    let (platform, max) = match slug.to_ascii_lowercase().as_str() {
        "gb" => (Platform::Gb, CART),
        "gbc" => (Platform::Gbc, CART),
        "gba" => (Platform::Gba, CART),
        "nes" | "famicom" | "fds" => (Platform::Nes, CART),
        "snes" | "sfam" => (Platform::Snes, CART),
        "genesis" => (Platform::Md, CART),
        "sms" => (Platform::Sms, CART),
        "gamegear" => (Platform::Gg, CART),
        "psx" => (Platform::Ps1, DISC),
        "dc" => (Platform::Dc, DISC),
        "psp" => (Platform::Psp, DISC),
        "neogeoaes" | "neogeomvs" => (Platform::NeoGeo, 256 * MIB),
        #[cfg(feature = "nds")]
        "nds" => (Platform::Nds, 512 * MIB),
        _ => return None,
    };
    Some(Target { platform, max })
}
