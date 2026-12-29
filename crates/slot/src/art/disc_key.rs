//! The systems Floppy's own set knows by a game's file name (the .m3u's for a multi-disc game,
//! else the image's, without the extension, exactly as it is) rather than by CRC: a disc image
//! runs to hundreds of megabytes.

use slot_store::Platform;

/// The systems the set knows by file name rather than by CRC.
pub fn is_disc(platform: Platform) -> bool {
    matches!(platform, Platform::Ps1 | Platform::Dc | Platform::Psp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_discs_are_keyed_by_name() {
        assert!(is_disc(Platform::Ps1));
        assert!(is_disc(Platform::Dc));
        assert!(is_disc(Platform::Psp));
        for p in Platform::ALL {
            if !matches!(p, Platform::Ps1 | Platform::Dc | Platform::Psp) {
                assert!(!is_disc(p), "{p:?}");
            }
        }
    }
}
