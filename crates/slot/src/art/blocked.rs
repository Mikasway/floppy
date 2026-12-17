//! Games that take no label from any source: the pictures found for them show another game.

use slot_store::Platform;

/// (system, stem) pairs, the stem as the disc is named on the card, compared without case.
const BLOCKED: &[(Platform, &str)] = &[(
    Platform::Ps1,
    "Metal Gear Solid - Special Missions (Europe) (En,Fr,De,Es,It)",
)];

/// True when this game must get no label: neither the set, a photo, LaunchBox nor libretro.
pub fn is_blocked(platform: Platform, stem: &str) -> bool {
    BLOCKED
        .iter()
        .any(|(p, s)| *p == platform && s.eq_ignore_ascii_case(stem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_missions_is_blocked_on_the_playstation_only() {
        let stem = "Metal Gear Solid - Special Missions (Europe) (En,Fr,De,Es,It)";
        assert!(is_blocked(Platform::Ps1, stem));
        assert!(is_blocked(Platform::Ps1, &stem.to_ascii_uppercase()));
        assert!(!is_blocked(Platform::Psp, stem));
        assert!(!is_blocked(
            Platform::Ps1,
            "Metal Gear Solid (Europe) (Disc 1)"
        ));
    }
}
