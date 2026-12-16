//! A disc game's key in Floppy's own set: its file's name without the extension, exactly as it
//! is (the .m3u's for a multi-disc game, else the image's). Never a CRC: a disc image runs to
//! hundreds of megabytes.

use std::path::Path;

use slot_store::Platform;

/// The systems the set knows by file name rather than by CRC.
pub fn is_disc(platform: Platform) -> bool {
    matches!(platform, Platform::Ps1 | Platform::Psp)
}

/// The game's key: its file's stem, untouched. None when the name isn't UTF-8.
pub fn key(rom: &Path) -> Option<String> {
    rom.file_stem()?.to_str().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_playstations_are_keyed_by_name() {
        assert!(is_disc(Platform::Ps1));
        assert!(is_disc(Platform::Psp));
        for p in Platform::ALL {
            if !matches!(p, Platform::Ps1 | Platform::Psp) {
                assert!(!is_disc(p), "{p:?}");
            }
        }
    }

    #[test]
    fn the_key_is_the_stem_untouched() {
        let key = |p: &str| key(Path::new(p));
        assert_eq!(
            key("/mnt/sdcard/Roms/PS1/Final Fantasy VII (USA) (Disc 1).m3u").as_deref(),
            Some("Final Fantasy VII (USA) (Disc 1)")
        );
        assert_eq!(
            key("/mnt/sdcard/Roms/PS1/Crash Bandicoot (Europe) (En,Fr,De).chd").as_deref(),
            Some("Crash Bandicoot (Europe) (En,Fr,De)")
        );
        assert_eq!(
            key("/mnt/sdcard/Roms/PSP/Dr. Mario v1.1 (Japan).iso").as_deref(),
            Some("Dr. Mario v1.1 (Japan)")
        );
        assert_eq!(
            key("/mnt/sdcard/Roms/PSP/Ape Escape  -  Academy [x].cso").as_deref(),
            Some("Ape Escape  -  Academy [x]")
        );
        assert_eq!(key("").as_deref(), None);
    }
}
