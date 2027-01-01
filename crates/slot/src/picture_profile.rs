//! Picture profiles: a screen grid, colours, an evening light and a frame chosen together, for a
//! console or for one game. With none chosen, the picture is the one the other settings make.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use slot_store::{BezelPick, Cart, Platform, Shader, BLUE_LIGHT_MAX, CONTRAST_MAX, SATURATION_MAX};

/// `{"SNES": {"": "evening", "Alpha": "off"}}`: a console's own profile is under the empty name,
/// which no game has.
pub(crate) const FILE: &str = "Config/picture_profiles.json";

/// Where a file that does not read goes when another is written in its place.
const ASIDE: &str = "Config/picture_profiles.unread.json";

const MAX_FILE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Profile {
    #[default]
    Off,
    Handheld,
    LivingRoom,
    Vivid,
    Evening,
}

impl Profile {
    const ALL: [Profile; 5] =
        [Profile::Off, Profile::Handheld, Profile::LivingRoom, Profile::Vivid, Profile::Evening];

    /// The profiles a console offers. Only `Off` where slot does not draw the picture.
    pub fn choices(platform: Platform) -> &'static [Profile] {
        match platform.hardware() {
            Platform::Port => &[Profile::Off],
            #[cfg(feature = "nds")]
            Platform::Nds => &[Profile::Off],
            Platform::Gba | Platform::Gb | Platform::Gbc | Platform::Gg | Platform::Psp | Platform::Tic80 => {
                &[Profile::Off, Profile::Handheld, Profile::Vivid, Profile::Evening]
            }
            _ => &[Profile::Off, Profile::LivingRoom, Profile::Vivid, Profile::Evening],
        }
    }

    pub fn step(self, choices: &[Profile], right: bool) -> Profile {
        let n = choices.len();
        let at = choices.iter().position(|&p| p == self).unwrap_or(0);
        choices[(at + if right { 1 } else { n - 1 }) % n]
    }

    fn name(self) -> &'static str {
        match self {
            Profile::Off => "off",
            Profile::Handheld => "handheld",
            Profile::LivingRoom => "living_room",
            Profile::Vivid => "vivid",
            Profile::Evening => "evening",
        }
    }

    fn parse(name: &str) -> Option<Profile> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    /// The screen grid, or `None` to keep the filter chosen for the console.
    pub fn shader(self, platform: Platform) -> Option<Shader> {
        let console = platform.is_console();
        match self {
            Profile::Off | Profile::Evening => None,
            Profile::Handheld if platform == Platform::Psp => Some(Shader::LcdPsp),
            Profile::Handheld if console => Some(Shader::Lcd),
            Profile::Handheld => Some(Shader::Lcd3x),
            Profile::LivingRoom => Some(Shader::OldTvMedium),
            Profile::Vivid if console => Some(Shader::Sharp),
            Profile::Vivid => Some(Shader::Off),
        }
    }

    /// The frame, among those this screen has, or `None` to keep the console's own. A home
    /// console's picture never has one.
    pub fn bezel(self, choices: &[BezelPick]) -> Option<BezelPick> {
        match self {
            Profile::Handheld => [BezelPick::Default, BezelPick::Ags102]
                .into_iter()
                .find(|frame| choices.contains(frame))
                .or(Some(BezelPick::None)),
            Profile::Vivid => Some(BezelPick::None),
            Profile::Off | Profile::LivingRoom | Profile::Evening => None,
        }
    }

    /// Blue light, saturation and contrast, on top of the player's own levels.
    pub fn grade(self, (light, saturation, contrast): (u8, u8, u8)) -> (u8, u8, u8) {
        let more = match self {
            Profile::Off => (0, 0, 0),
            Profile::Handheld => (0, 0, 2),
            Profile::LivingRoom => (0, 2, 2),
            Profile::Vivid => (0, 4, 4),
            Profile::Evening => (5, 0, 0),
        };
        (
            (light + more.0).min(BLUE_LIGHT_MAX),
            (saturation + more.1).min(SATURATION_MAX),
            (contrast + more.2).min(CONTRAST_MAX),
        )
    }
}

/// The names as the file has them: one this version does not know is kept, and reads as none.
#[derive(Default)]
pub(crate) struct Profiles(BTreeMap<String, BTreeMap<String, String>>);

impl Profiles {
    pub fn load(root: &Path) -> Self {
        Self::reload(root).unwrap_or_default()
    }

    /// `None` when the file is there and does not read.
    pub fn reload(root: &Path) -> Option<Self> {
        match slot_store::plain_file::read(&root.join(FILE), MAX_FILE) {
            Ok(body) => serde_json::from_slice(&body).ok().map(Self),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Self::default()),
            Err(_) => None,
        }
    }

    fn find(&self, platform: Platform, stem: &str) -> Option<Profile> {
        let profile = Profile::parse(self.0.get(platform.dir_name())?.get(stem)?)?;
        Profile::choices(platform).contains(&profile).then_some(profile)
    }

    pub fn console(&self, platform: Platform) -> Profile {
        self.find(platform.hardware(), "").unwrap_or_default()
    }

    /// The game's own choice; `Off` is one too, against the console's.
    pub fn own(&self, cart: &Cart) -> Option<Profile> {
        self.find(cart.platform, &cart.stem)
    }

    pub fn game(&self, cart: &Cart) -> Profile {
        self.own(cart).unwrap_or_else(|| self.console(cart.platform))
    }

    pub fn set_console(&mut self, root: Option<&Path>, platform: Platform, to: Profile) -> io::Result<()> {
        self.write(root, platform.hardware(), "", Some(to).filter(|&p| p != Profile::Off))
    }

    pub fn set_game(&mut self, root: Option<&Path>, cart: &Cart, to: Option<Profile>) -> io::Result<()> {
        self.write(root, cart.platform, &cart.stem, to)
    }

    fn write(&mut self, root: Option<&Path>, platform: Platform, stem: &str, to: Option<Profile>) -> io::Result<()> {
        let mut updated = self.0.clone();
        let games = updated.entry(platform.dir_name().to_owned()).or_default();
        match to {
            Some(profile) => games.insert(stem.to_owned(), profile.name().to_owned()),
            None => games.remove(stem),
        };
        updated.retain(|_, games| !games.is_empty());
        if updated == self.0 {
            return Ok(());
        }
        if let Some(root) = root {
            // One that does not read was taken for none: it is put aside, not written over.
            if Self::reload(root).is_none() {
                eprintln!("slot: picture profile: {FILE} does not read, kept as {ASIDE}");
                std::fs::rename(root.join(FILE), root.join(ASIDE))?;
            }
            let body = serde_json::to_vec_pretty(&updated).map_err(io::Error::other)?;
            slot_store::atomic_write(&root.join(FILE), &body)?;
        }
        self.0 = updated;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_profile_leaves_the_picture_alone() {
        let off = Profile::Off;
        assert_eq!(off.grade((3, 4, 5)), (3, 4, 5));
        assert_eq!(off.bezel(&[BezelPick::None, BezelPick::Default]), None);
        for platform in Platform::ALL {
            assert_eq!(off.shader(platform), None);
            assert_eq!(Profile::choices(platform)[0], off);
        }
    }

    #[test]
    fn a_profile_only_asks_for_a_filter_its_console_has() {
        for platform in Platform::ALL {
            let filters: Vec<&[Shader]> = match platform.hardware() {
                Platform::Gba => vec![&Shader::GBA, &Shader::GBA_3_2],
                Platform::Gb | Platform::Gbc => vec![&Shader::GB],
                _ => vec![&Shader::CONSOLE],
            };
            for profile in Profile::choices(platform) {
                if let Some(shader) = profile.shader(platform) {
                    assert!(filters.iter().all(|f| f.contains(&shader)), "{profile:?} on {platform:?}");
                }
            }
        }
    }

    #[test]
    fn the_player_s_own_levels_stay_under_the_profile_s_and_stop_at_the_top() {
        assert_eq!(Profile::Evening.grade((1, 2, 3)), (6, 2, 3));
        assert_eq!(Profile::Vivid.grade((9, 8, 9)), (9, 9, 9));
    }

    #[test]
    fn the_frame_is_one_the_screen_has() {
        let (none, plain, sp) = (BezelPick::None, BezelPick::Default, BezelPick::Ags102);
        let pick = |choices: &[BezelPick]| Profile::Handheld.bezel(choices);
        assert_eq!(pick(&[none.clone(), plain.clone(), sp.clone()]), Some(plain));
        assert_eq!(pick(&[none.clone(), sp.clone()]), Some(sp));
        assert_eq!(pick(std::slice::from_ref(&none)), Some(none));
    }

    #[test]
    fn a_file_that_does_not_read_is_kept_aside() {
        let card = tempfile::tempdir().unwrap();
        std::fs::create_dir(card.path().join("Config")).unwrap();
        let broken = r#"{"GBA":{"Alpha":3}}"#;
        std::fs::write(card.path().join(FILE), broken).unwrap();
        let mut profiles = Profiles::load(card.path());
        profiles.set_console(Some(card.path()), Platform::Snes, Profile::Evening).unwrap();
        assert_eq!(std::fs::read_to_string(card.path().join(ASIDE)).unwrap(), broken);
        assert_eq!(Profiles::load(card.path()).console(Platform::Snes), Profile::Evening);
    }

    #[test]
    fn a_name_from_a_later_version_reads_as_none_and_stays_in_the_file() {
        let card = tempfile::tempdir().unwrap();
        std::fs::create_dir(card.path().join("Config")).unwrap();
        let path = card.path().join(FILE);
        std::fs::write(&path, r#"{"SNES":{"":"sepia","Alpha":"evening"}}"#).unwrap();
        let mut profiles = Profiles::load(card.path());
        assert_eq!(profiles.console(Platform::Snes), Profile::Off);
        profiles.set_console(Some(card.path()), Platform::Gba, Profile::Vivid).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("sepia") && text.contains("evening") && text.contains("vivid"), "{text}");
    }
}
