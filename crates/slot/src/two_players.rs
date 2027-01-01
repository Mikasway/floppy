//! Two players on one home console: both sides run the same machine, the host's pad in its
//! first port and the joiner's in its second. Which cores do, and what must be the same on both.

use std::path::{Path, PathBuf};

use slot_store::{Core, Platform};

/// Raised when what the two sides say to each other changes: another number, no match.
const RULES: u8 = 1;

/// Whether `core` runs one machine for both players.
pub fn shares(core: Core) -> bool {
    matches!(
        core,
        Core::Fceumm
            | Core::Nestopia
            | Core::Snes9x
            | Core::Snes9x2005
            | Core::Geolith
            | Core::Fbneo
    )
}

/// Whether only the buttons cross a link on `core`, both sides running all of it.
pub fn buttons_only(core: Core) -> bool {
    core == Core::Mgba || shares(core)
}

/// Whether a core opened for `player` plays as the joiner of one: another's machine, its saves
/// kept off the card.
pub fn guest(core: Core, player: Option<u8>) -> bool {
    shares(core) && player.is_some_and(|p| p != 0)
}

/// The cores a game of `platform` can be linked on.
pub fn link_cores(platform: Platform) -> &'static [Core] {
    match platform {
        Platform::Nes => &[Core::Fceumm, Core::Nestopia],
        Platform::Snes => &[Core::Snes9x2005, Core::Snes9x],
        Platform::NeoGeo => &[Core::Geolith, Core::Fbneo],
        p if p.is_console() => &[],
        _ => &[Core::Mgba, Core::Gpsp, Core::Gambatte],
    }
}

/// What must be the same on both sides besides the game: the BIOS of a handheld, the core's own
/// file and its system for a home console. 0 for a core the card does not have.
pub fn match_crc(root: &Path, platform: Platform, core: Core) -> u32 {
    if !shares(core) {
        return crate::root::bios_crc(root, platform, core);
    }
    let Some(file) = crate::core::file(root, core) else {
        return 0;
    };
    let Ok(crc) = file_crc(&file) else {
        eprintln!("slot: link: could not read {}", file.display());
        return 0;
    };
    let mut all = crc32fast::Hasher::new_with_initial(crc);
    all.update(&[RULES]);
    for (key, value) in crate::core::neo_geo_options(core, &crate::root::bios_dir(root)) {
        all.update(key.as_bytes());
        all.update(value.as_bytes());
    }
    if platform == Platform::NeoGeo {
        let bios = crate::root::bios_dir(root);
        for name in ["fbneo/neogeo.zip", "neogeo.zip", "aes.zip"] {
            if name.starts_with("fbneo") && core != Core::Fbneo {
                continue;
            }
            all.update(&file_crc(&bios.join(name)).unwrap_or(0).to_le_bytes());
        }
    }
    all.finalize().max(1)
}

fn file_crc(path: &Path) -> std::io::Result<u32> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match std::io::Read::read(&mut file, &mut buf)? {
            0 => return Ok(hasher.finalize()),
            n => hasher.update(&buf[..n]),
        }
    }
}

/// Where a joiner's core writes the saves it writes by itself: they are the host's, never put
/// over the joiner's own. Emptied for each game.
pub fn guest_saves() -> PathBuf {
    let dir = std::env::temp_dir().join("slot-guest-saves");
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("slot: link: no folder for the host's saves, they are lost: {e}");
    }
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_core_of_another_build_does_not_match() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("System").join(crate::core::dylib_name(Core::Snes9x));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let crc = || match_crc(d.path(), Platform::Snes, Core::Snes9x);
        assert_eq!(crc(), 0, "a core the card lacks matched something");
        std::fs::write(&file, b"one build").unwrap();
        let one = crc();
        assert_ne!(one, 0);
        assert_eq!(one, crc());
        std::fs::write(&file, b"another build").unwrap();
        assert_ne!(one, crc());
    }

    #[test]
    fn a_neo_geo_with_another_bios_does_not_match() {
        let d = tempfile::tempdir().unwrap();
        let put = |file: std::path::PathBuf, bytes: &[u8]| {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        };
        let bios = crate::root::bios_dir(d.path()).join("neogeo.zip");
        put(d.path().join("System").join(crate::core::dylib_name(Core::Geolith)), b"core");
        put(bios.clone(), b"one");
        let one = match_crc(d.path(), Platform::NeoGeo, Core::Geolith);
        put(bios, b"two");
        assert_ne!(one, match_crc(d.path(), Platform::NeoGeo, Core::Geolith));
    }

    #[test]
    fn only_cores_of_the_platform_are_offered() {
        for platform in [Platform::Nes, Platform::Snes, Platform::NeoGeo] {
            assert!(link_cores(platform).iter().all(|c| c.runs(platform) && shares(*c)));
        }
        assert!(link_cores(Platform::Ps1).is_empty());
        assert!(link_cores(Platform::Gba).iter().all(|c| !shares(*c)));
    }
}
