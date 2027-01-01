use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::atomic::atomic_write;
use crate::core::Core;
use crate::gb_palette::{GbColors, GbPalette};
use crate::plain_file;
use crate::platform::Platform;
use crate::zone::Zone;

pub const BRIGHTNESS_MAX: u8 = 9;
pub const DIM_MAX: u8 = 6;
pub const BLUE_LIGHT_MAX: u8 = 9;
pub const SATURATION_MAX: u8 = 9;
pub const CONTRAST_MAX: u8 = 9;
pub const VOLUME_MAX: u8 = 100;

const UTC_OFFSET_MIN: i16 = -720;
const UTC_OFFSET_MAX: i16 = 840;

pub const FF_SPEEDS: [u8; 6] = [0, 6, 8, 12, 16, 24];

const FF_SPEED_TEXT: [&str; 6] = ["0", "1.5", "2", "3", "4", "6"];

pub const LID_OFF_MIN: [u8; 6] = [1, 3, 5, 10, 15, 30];

pub const FF_SPEED_DEFAULT: u8 = 24;

pub const RECENTS_MAX: usize = 10;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Recent {
    pub platform: Platform,
    pub stem: String,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum ShelfMode {
    #[default]
    All,
    Collections,
}

impl ShelfMode {
    pub fn key(self) -> &'static str {
        match self {
            ShelfMode::All => "all",
            ShelfMode::Collections => "collections",
        }
    }

    pub fn parse(value: &str) -> Option<ShelfMode> {
        match value {
            "all" => Some(ShelfMode::All),
            "collections" => Some(ShelfMode::Collections),
            _ => None,
        }
    }
}

/// The order of the games on the shelves of the consoles, All Games and Favorites.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum ShelfSort {
    #[default]
    Name,
    LastPlayed,
    PlayTime,
    Added,
}

impl ShelfSort {
    pub const ALL: [ShelfSort; 4] =
        [ShelfSort::Name, ShelfSort::LastPlayed, ShelfSort::PlayTime, ShelfSort::Added];

    pub fn key(self) -> &'static str {
        match self {
            ShelfSort::Name => "name",
            ShelfSort::LastPlayed => "last",
            ShelfSort::PlayTime => "time",
            ShelfSort::Added => "added",
        }
    }

    pub fn parse(value: &str) -> Option<ShelfSort> {
        ShelfSort::ALL.into_iter().find(|s| s.key() == value)
    }

    pub fn step(self, right: bool) -> ShelfSort {
        let n = ShelfSort::ALL.len();
        ShelfSort::ALL[(self as usize + if right { 1 } else { n - 1 }) % n]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum KidMode {
    #[default]
    Off,
    OneShelf,
    Shelves,
}

impl KidMode {
    pub fn key(self) -> &'static str {
        match self {
            KidMode::Off => "off",
            KidMode::OneShelf => "one",
            KidMode::Shelves => "shelves",
        }
    }

    pub fn parse(value: &str) -> Option<KidMode> {
        match value {
            "off" => Some(KidMode::Off),
            "one" => Some(KidMode::OneShelf),
            "shelves" => Some(KidMode::Shelves),
            _ => None,
        }
    }
}

pub const KID_SHELF_ALL: &str = "all";
/// The games the parent picked one by one, kept as the collection [`KID_GAMES`]. A version of slot
/// that does not know it finds no such shelf, and opens none.
pub const KID_SHELF_PICKED: &str = "picked";
pub const KID_GAMES: &str = "Kid Games";

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Appearance {
    pub fn light(self) -> bool {
        matches!(self, Appearance::Light)
    }

    pub fn name(self) -> &'static str {
        match self {
            Appearance::Dark => "dark",
            Appearance::Light => "light",
        }
    }

    pub fn parse(name: &str) -> Option<Appearance> {
        match name {
            "dark" => Some(Appearance::Dark),
            "light" => Some(Appearance::Light),
            _ => None,
        }
    }

    pub fn toggle(self) -> Appearance {
        match self {
            Appearance::Dark => Appearance::Light,
            Appearance::Light => Appearance::Dark,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum WallpaperTint {
    #[default]
    Off,
    Low,
    Medium,
    High,
}

impl WallpaperTint {
    pub const ALL: [WallpaperTint; 4] = [
        WallpaperTint::Off,
        WallpaperTint::Low,
        WallpaperTint::Medium,
        WallpaperTint::High,
    ];

    pub fn key(self) -> &'static str {
        match self {
            WallpaperTint::Off => "off",
            WallpaperTint::Low => "low",
            WallpaperTint::Medium => "medium",
            WallpaperTint::High => "high",
        }
    }

    pub fn parse(value: &str) -> Option<WallpaperTint> {
        WallpaperTint::ALL.into_iter().find(|t| t.key() == value)
    }

    pub fn step(self, right: bool) -> WallpaperTint {
        let n = WallpaperTint::ALL.len();
        let at = WallpaperTint::ALL
            .iter()
            .position(|t| *t == self)
            .unwrap_or(0);
        WallpaperTint::ALL[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Language {
    #[default]
    French,
    English,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::French, Language::English];

    pub fn key(self) -> &'static str {
        match self {
            Language::French => "fr",
            Language::English => "en",
        }
    }

    pub fn parse(value: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.key() == value)
    }

    pub fn toggle(self) -> Language {
        match self {
            Language::French => Language::English,
            Language::English => Language::French,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum BatteryDisplay {
    #[default]
    Both,
    Icon,
    Percent,
}

impl BatteryDisplay {
    pub const ALL: [BatteryDisplay; 3] = [
        BatteryDisplay::Both,
        BatteryDisplay::Icon,
        BatteryDisplay::Percent,
    ];

    pub fn key(self) -> &'static str {
        match self {
            BatteryDisplay::Both => "both",
            BatteryDisplay::Icon => "icon",
            BatteryDisplay::Percent => "percent",
        }
    }

    pub fn parse(value: &str) -> Option<BatteryDisplay> {
        BatteryDisplay::ALL.into_iter().find(|d| d.key() == value)
    }

    pub fn icon(self) -> bool {
        self != BatteryDisplay::Percent
    }

    pub fn percent(self) -> bool {
        self != BatteryDisplay::Icon
    }

    pub fn step(self, right: bool) -> BatteryDisplay {
        let n = BatteryDisplay::ALL.len();
        let at = BatteryDisplay::ALL
            .iter()
            .position(|d| *d == self)
            .unwrap_or(0);
        BatteryDisplay::ALL[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum WallpaperPick {
    None,
    Random,
    Shelf,
    #[default]
    Default,
    Blur,
    File(String),
}

impl WallpaperPick {
    pub fn key(&self) -> String {
        match self {
            WallpaperPick::None => "none".to_string(),
            WallpaperPick::Random => "random".to_string(),
            WallpaperPick::Shelf => "shelf".to_string(),
            WallpaperPick::Default => "default".to_string(),
            WallpaperPick::Blur => "default_blur".to_string(),
            WallpaperPick::File(name) => name.clone(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            WallpaperPick::None => "None".to_string(),
            WallpaperPick::Random => "Random".to_string(),
            WallpaperPick::Shelf => "Per Shelf".to_string(),
            WallpaperPick::Default => "Floppy".to_string(),
            WallpaperPick::Blur => "Bureau flou".to_string(),
            WallpaperPick::File(name) => name
                .rsplit_once('.')
                .map(|(stem, _)| stem)
                .unwrap_or(name)
                .to_string(),
        }
    }

    pub fn parse(value: &str) -> WallpaperPick {
        match value {
            "none" => WallpaperPick::None,
            "random" => WallpaperPick::Random,
            "shelf" => WallpaperPick::Shelf,
            "" | "default" => WallpaperPick::Default,
            "default_blur" => WallpaperPick::Blur,
            other => WallpaperPick::File(other.to_string()),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum BezelPick {
    None,
    Default,
    #[default]
    Ags102,
    File(String),
}

impl BezelPick {
    pub fn key(&self) -> String {
        match self {
            BezelPick::None => "none".to_string(),
            BezelPick::Default => "default".to_string(),
            BezelPick::Ags102 => "ags-102".to_string(),
            BezelPick::File(name) => name.clone(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            BezelPick::None => "None".to_string(),
            BezelPick::Default => "Default".to_string(),
            BezelPick::Ags102 => "AGS-102".to_string(),
            BezelPick::File(name) => {
                let stem = name
                    .rsplit_once('.')
                    .map_or(name.as_str(), |(stem, _)| stem);
                match bezel_scale(name) {
                    Some(scale) => stem[..stem.len() - scale.bezel_suffix().len()].to_string(),
                    None => stem.to_string(),
                }
            }
        }
    }

    pub fn parse(value: &str) -> BezelPick {
        match value {
            "none" => BezelPick::None,
            "default" => BezelPick::Default,
            "" | "ags-102" => BezelPick::Ags102,
            other => BezelPick::File(other.to_string()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scale {
    #[default]
    SpFrame,
    Integer,
    Fit,
    FullScreen,
}

pub fn bezel_scale(name: &str) -> Option<Scale> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.to_ascii_lowercase();
    [Scale::SpFrame, Scale::Integer, Scale::Fit]
        .into_iter()
        .find(|scale| stem.ends_with(scale.bezel_suffix()))
}

pub fn bezel_for_scale(name: &str, scale: Scale) -> Option<String> {
    let from = bezel_scale(name)?;
    let (stem, ext) = name.rsplit_once('.')?;
    let base = &stem[..stem.len() - from.bezel_suffix().len()];
    Some(format!("{base}{}.{ext}", scale.bezel_suffix()))
}

impl Scale {
    pub fn bezel_suffix(self) -> &'static str {
        match self {
            Scale::SpFrame => "_spscreen",
            Scale::Integer => "_integer",
            Scale::Fit => "_fit",
            Scale::FullScreen => "_fullscreen",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scale::SpFrame => "sp-frame",
            Scale::Integer => "integer",
            Scale::Fit => "fit",
            Scale::FullScreen => "full-screen",
        }
    }

    pub fn parse(name: &str) -> Option<Scale> {
        match name {
            "sp-frame" => Some(Scale::SpFrame),
            "integer" => Some(Scale::Integer),
            "fit" => Some(Scale::Fit),
            "full-screen" => Some(Scale::FullScreen),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stretch {
    #[default]
    Classic,
    FullScreen,
}

impl Stretch {
    pub fn name(self) -> &'static str {
        match self {
            Stretch::Classic => "classic",
            Stretch::FullScreen => "full-screen",
        }
    }

    pub fn parse(name: &str) -> Option<Stretch> {
        match name {
            "classic" => Some(Stretch::Classic),
            "full-screen" => Some(Stretch::FullScreen),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Blending {
    #[default]
    Off,
    Mix,
    Ghosting,
}

impl Blending {
    pub const ALL: [Blending; 3] = [Blending::Off, Blending::Mix, Blending::Ghosting];

    pub fn choices(core: Core) -> &'static [Blending] {
        match core {
            Core::Mgba | Core::Gpsp | Core::Gambatte => &Blending::ALL,
            Core::Pcsx
            | Core::Nodosumi
            | Core::Snes9x
            | Core::Snes9x2005
            | Core::Fceumm
            | Core::Ppsspp
            | Core::GenesisPlusGx | Core::Geolith | Core::Fbneo | Core::Nestopia | Core::Tic80 => {
                &[Blending::Off]
            }
            #[cfg(feature = "nds")]
            Core::Dsperate | Core::MelonDs => &[Blending::Off],
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Blending::Off => "off",
            Blending::Mix => "mix",
            Blending::Ghosting => "ghosting",
        }
    }

    pub fn parse(value: &str) -> Option<Blending> {
        Blending::ALL.into_iter().find(|b| b.key() == value)
    }

    pub fn step(self, choices: &[Blending], right: bool) -> Blending {
        let n = choices.len();
        let at = choices.iter().position(|&b| b == self).unwrap_or(0);
        choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

/// The lists of a `SlotState` that were on the card and could not be read. They may be short, so a
/// write adds them to the card's and takes nothing off it. Goes with the lists it speaks of: whoever
/// copies one from another state copies its mark too.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct UnreadLists {
    pub recents: bool,
    pub favorites: bool,
    pub finished: bool,
}

/// A list as it was when memory and the card last agreed: read, then each time it is written.
/// `None` for a state that was not read from a card: its list is written as it is. The copies of
/// a state share it, so that one written by another thread is known here too.
#[derive(Clone, Default, Debug)]
pub struct Known(Arc<Mutex<Option<Vec<Recent>>>>);

impl Known {
    fn of(list: &[Recent]) -> Known {
        Known(Arc::new(Mutex::new(Some(list.to_vec()))))
    }

    pub(crate) fn list(&self) -> MutexGuard<'_, Option<Vec<Recent>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// No part of what a state says.
impl PartialEq for Known {
    fn eq(&self, _: &Known) -> bool {
        true
    }
}

impl Eq for Known {}

/// What tells the player's changes from those of a sync or of the page, that write these lists on
/// the card under a running shelf. Goes with the lists it speaks of, as [`UnreadLists`] does.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct KnownLists {
    pub recents: Known,
    pub favorites: Known,
    pub finished: Known,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SlotState {
    pub cart: Option<String>,
    pub cart_platform: Option<Platform>,
    pub brightness: u8,
    pub dim: u8,
    pub blue_light: u8,
    pub saturation: u8,
    pub contrast: u8,
    pub volume: u8,
    pub volume_hp: u8,
    pub muted: bool,
    pub muted_hp: bool,
    pub clock_set: bool,
    pub zone: Zone,
    pub clock_24h: bool,
    pub network_time: bool,
    pub rumble: bool,
    pub ff_speed: u8,
    pub ff_sound: bool,
    pub colour_correction_gba: bool,
    pub colour_correction_gb: bool,
    pub colour_correction_gbc: bool,
    pub shader_gba: Shader,
    pub shader_gb: Shader,
    pub shader_gbc: Shader,
    /// The scaling filter for a home console (PlayStation, Super Nintendo).
    pub shader_ps1: Shader,
    /// A home console picture stretched over the whole screen instead of kept at its shape.
    pub ps1_fill: bool,
    pub console_video: [(Option<Shader>, Option<bool>); Platform::CONSOLE_VIDEO.len()],
    pub resume_insert: bool,
    pub resume_power_on: bool,
    pub rewind: bool,
    /// Rewind on the home consoles, off unless asked: their states are large, and keeping a
    /// ring of them costs a SNES frame much of its time.
    pub rewind_console: bool,
    pub gb_palettes: bool,
    pub gb_palette: GbPalette,
    pub appearance: Appearance,
    pub wallpaper: WallpaperPick,
    pub wallpaper_tint: WallpaperTint,
    pub wallpapers_given: bool,
    pub show_recents: bool,
    pub show_titles: bool,
    pub ra_hardcore: bool,
    pub shelf_tv: bool,
    pub large_text: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub menu_colors: crate::MenuColors,
    /// The cartridges' and the printer's sounds, up to `SOUND_MAX`.
    pub cart_sounds: u8,
    /// The clicks of the buttons on the shelf and in the menus, up to `SOUND_MAX`.
    pub button_sounds: u8,
    /// The tracks of `Music/` played under the shelf, up to `SOUND_MAX`.
    pub shelf_music: u8,
    pub silent_start: bool,
    /// Check for Updates also looks for the test versions.
    pub test_versions: bool,
    pub boot_screen: String,
    pub pixel_wallpapers_given: bool,
    /// The Castlevania, Mario and Zelda collection art was copied to the card once.
    pub collection_wallpapers_given: bool,
    pub battery_display: BatteryDisplay,
    pub language: Language,
    pub language_picked: bool,
    pub wifi_off: bool,
    /// Bluetooth is on, for headphones.
    pub headset: bool,
    pub nickname: String,
    pub gb_core: Core,
    pub snes_core: Core,
    pub neogeo_bios: crate::NeoGeoBios,
    pub neogeo_region: crate::NeoGeoRegion,
    pub game_language: crate::GameLanguage,
    /// Preemptive Frames on cartridge games: 0 off, 1 or 2 frames.
    pub preemptive_frames: u8,
    pub left_stick_dpad: bool,
    pub lid_off_min: Option<u8>,
    pub bezel_gba: BezelPick,
    pub bezel_gb: BezelPick,
    pub bezel_gbc: BezelPick,
    pub overlay_gba: Option<String>,
    pub overlay_gb: Option<String>,
    pub overlay_gbc: Option<String>,
    #[cfg(feature = "nds")]
    pub overlay_nds: Option<String>,
    pub scale_gba: Scale,
    pub scale_gb: Scale,
    pub scale_gbc: Scale,
    pub stretch_gb: Stretch,
    pub stretch_gbc: Stretch,
    pub blending_gba: Blending,
    pub blending_gb: Blending,
    pub blending_gbc: Blending,
    pub recents: Vec<Recent>,
    pub favorites: Vec<Recent>,
    /// Games marked finished, drawn with a check on the shelf (`Config/finished.txt`).
    pub finished: Vec<Recent>,
    pub unread: UnreadLists,
    pub known: KnownLists,
    pub shelf: Option<String>,
    pub shelf_cart: Option<Recent>,
    pub shelf_mode: ShelfMode,
    pub shelf_sort: ShelfSort,
    pub shelf_views: crate::ShelfViews,
    pub collection: Option<String>,
    pub gba_video: bool,
    pub kid_mode: KidMode,
    pub kid_shelf: String,
}

impl SlotState {
    pub fn console_picture(&self, platform: Platform) -> (Shader, bool) {
        let (shader, fill) = Self::console_slot(platform)
            .map(|index| self.console_video[index])
            .unwrap_or_default();
        (shader.unwrap_or(self.shader_ps1), fill.unwrap_or(self.ps1_fill))
    }

    pub fn set_console_shader(&mut self, platform: Platform, shader: Shader) {
        if let Some(index) = Self::console_slot(platform) {
            self.console_video[index].0 = Some(shader);
        }
    }

    pub fn toggle_console_fill(&mut self, platform: Platform) -> bool {
        let fill = !self.console_picture(platform).1;
        if let Some(index) = Self::console_slot(platform) {
            self.console_video[index].1 = Some(fill);
        }
        fill
    }

    fn console_slot(platform: Platform) -> Option<usize> {
        Platform::CONSOLE_VIDEO.iter().position(|&p| p == platform)
    }

    pub fn gb_colors(&self) -> GbColors {
        match self.gb_palettes {
            true => GbColors::Palette(self.gb_palette),
            false => GbColors::Auto,
        }
    }

    pub fn set_gb_colors(&mut self, to: GbColors) {
        match to {
            GbColors::Auto => self.gb_palettes = false,
            GbColors::Palette(p) => {
                self.gb_palettes = true;
                self.gb_palette = p;
            }
        }
    }

    pub fn played(&mut self, platform: Platform, stem: &str) {
        self.recents
            .retain(|r| !(r.platform == platform && r.stem == stem));
        self.recents.insert(
            0,
            Recent {
                platform,
                stem: stem.to_string(),
            },
        );
        self.recents.truncate(RECENTS_MAX);
    }

    pub fn forget(&mut self, platform: Platform, stem: &str) {
        self.recents
            .retain(|r| !(r.platform == platform && r.stem == stem));
    }

    /// Held from the look at a list on the card to the end of the write that takes its place: the
    /// shelf and a sync write the same ones, each from its own thread.
    pub fn hold_lists() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_favorite(&self, platform: Platform, stem: &str) -> bool {
        self.favorites
            .iter()
            .any(|f| f.platform == platform && f.stem == stem)
    }

    pub fn toggle_favorite(&mut self, platform: Platform, stem: &str) -> bool {
        if self.is_favorite(platform, stem) {
            self.favorites
                .retain(|f| !(f.platform == platform && f.stem == stem));
            return false;
        }
        self.favorites.push(Recent {
            platform,
            stem: stem.to_string(),
        });
        true
    }

    pub fn is_finished(&self, platform: Platform, stem: &str) -> bool {
        self.finished
            .iter()
            .any(|f| f.platform == platform && f.stem == stem)
    }

    /// Marks a game finished, or takes the mark off; true when it is now finished.
    pub fn toggle_finished(&mut self, platform: Platform, stem: &str) -> bool {
        if self.is_finished(platform, stem) {
            self.finished
                .retain(|f| !(f.platform == platform && f.stem == stem));
            return false;
        }
        self.finished.push(Recent {
            platform,
            stem: stem.to_string(),
        });
        true
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Shader {
    Off,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
    Shimmerless,
    Crisp,
    Sharp,
    Smooth,
    Scanlines,
    Crt,
    Lcd,
    LcdPsp,
    OldTvLow,
    OldTvMedium,
    OldTvHigh,
    ClearPixelsLow,
    ClearPixelsMedium,
    ClearPixelsHigh,
}

impl Shader {
    // LCD 1x and LCD PSP come last: the console filters, on a handheld's picture as well.
    pub const GBA: [Shader; 7] = [
        Shader::Off,
        Shader::Lcd3x,
        Shader::Grid,
        Shader::Dot,
        Shader::Shimmerless,
        Shader::Lcd,
        Shader::LcdPsp,
    ];
    pub const GBA_3_2: [Shader; 6] = [
        Shader::Off,
        Shader::Lcd3x,
        Shader::Grid,
        Shader::Dot,
        Shader::Lcd,
        Shader::LcdPsp,
    ];
    pub const GB: [Shader; 7] = [
        Shader::Off,
        Shader::Lcd3x,
        Shader::Grid,
        Shader::Simpletex,
        Shader::Shimmerless,
        Shader::Lcd,
        Shader::LcdPsp,
    ];

    /// The scaling filters for a home console, whose picture is drawn at the core's own size.
    pub const CONSOLE: [Shader; 13] = [
        Shader::Sharp,
        Shader::Crisp,
        Shader::Smooth,
        Shader::Scanlines,
        Shader::Crt,
        Shader::Lcd,
        Shader::LcdPsp,
        Shader::OldTvLow,
        Shader::OldTvMedium,
        Shader::OldTvHigh,
        Shader::ClearPixelsLow,
        Shader::ClearPixelsMedium,
        Shader::ClearPixelsHigh,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Shader::Off => "off",
            Shader::Lcd3x => "lcd3x",
            Shader::Grid => "grid",
            Shader::Dot => "dot",
            Shader::Simpletex => "simpletex",
            Shader::Shimmerless => "shimmerless",
            Shader::Crisp => "crisp",
            Shader::Sharp => "sharp",
            Shader::Smooth => "smooth",
            Shader::Scanlines => "scanlines",
            Shader::Crt => "crt",
            Shader::Lcd => "lcd1x",
            Shader::LcdPsp => "lcd1x_psp",
            Shader::OldTvLow => "old_tv_low",
            Shader::OldTvMedium => "old_tv_medium",
            Shader::OldTvHigh => "old_tv_high",
            Shader::ClearPixelsLow => "clear_pixels_low",
            Shader::ClearPixelsMedium => "clear_pixels_medium",
            Shader::ClearPixelsHigh => "clear_pixels_high",
        }
    }

    pub fn parse(name: &str) -> Option<Shader> {
        [
            Shader::Off,
            Shader::Lcd3x,
            Shader::Grid,
            Shader::Dot,
            Shader::Simpletex,
            Shader::Shimmerless,
            Shader::Crisp,
            Shader::Sharp,
            Shader::Smooth,
            Shader::Scanlines,
            Shader::Crt,
            Shader::Lcd,
            Shader::LcdPsp,
            Shader::OldTvLow,
            Shader::OldTvMedium,
            Shader::OldTvHigh,
            Shader::ClearPixelsLow,
            Shader::ClearPixelsMedium,
            Shader::ClearPixelsHigh,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }

    pub fn step(self, choices: &[Shader], right: bool) -> Shader {
        let n = choices.len();
        let at = choices.iter().position(|&s| s == self).unwrap_or(0);
        choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

impl Default for SlotState {
    fn default() -> Self {
        SlotState {
            cart: None,
            cart_platform: None,
            brightness: 5,
            dim: 0,
            blue_light: 0,
            saturation: 0,
            contrast: 0,
            volume: 60,
            volume_hp: 60,
            muted: false,
            muted_hp: false,
            clock_set: false,
            zone: Zone::default(),
            clock_24h: true,
            network_time: true,
            rumble: true,
            ff_speed: FF_SPEED_DEFAULT,
            ff_sound: false,
            colour_correction_gba: false,
            colour_correction_gb: false,
            colour_correction_gbc: false,
            shader_gba: Shader::Grid,
            shader_gb: Shader::Simpletex,
            shader_gbc: Shader::Simpletex,
            shader_ps1: Shader::Sharp,
            ps1_fill: true,
            console_video: Default::default(),
            resume_insert: true,
            resume_power_on: true,
            rewind: true,
            rewind_console: false,
            gb_palettes: false,
            gb_palette: GbPalette::DEFAULT,
            appearance: Appearance::Dark,
            wallpaper: WallpaperPick::Default,
            wallpaper_tint: WallpaperTint::Off,
            wallpapers_given: false,
            show_recents: false,
            show_titles: false,
            ra_hardcore: false,
            shelf_tv: false,
            large_text: false,
            high_contrast: false,
            reduced_motion: false,
            menu_colors: crate::MenuColors::Original,
            cart_sounds: crate::SOUND_MAX,
            button_sounds: 0,
            shelf_music: 0,
            silent_start: false,
            test_versions: false,
            boot_screen: String::new(),
            pixel_wallpapers_given: false,
            collection_wallpapers_given: false,
            battery_display: BatteryDisplay::Both,
            language: Language::French,
            language_picked: false,
            wifi_off: false,
            headset: false,
            nickname: String::new(),
            gb_core: Core::Gambatte,
            snes_core: Core::Snes9x2005,
            neogeo_bios: crate::NeoGeoBios::Auto,
            neogeo_region: crate::NeoGeoRegion::Usa,
            game_language: crate::GameLanguage::Floppy,
            preemptive_frames: 0,
            left_stick_dpad: true,
            lid_off_min: None,
            bezel_gba: BezelPick::Ags102,
            bezel_gb: BezelPick::Ags102,
            bezel_gbc: BezelPick::Ags102,
            overlay_gba: None,
            overlay_gb: None,
            overlay_gbc: None,
            #[cfg(feature = "nds")]
            overlay_nds: None,
            scale_gba: Scale::Fit,
            scale_gb: Scale::SpFrame,
            scale_gbc: Scale::SpFrame,
            stretch_gb: Stretch::Classic,
            stretch_gbc: Stretch::Classic,
            blending_gba: Blending::Off,
            blending_gb: Blending::Off,
            blending_gbc: Blending::Off,
            recents: Vec::new(),
            favorites: Vec::new(),
            finished: Vec::new(),
            unread: UnreadLists::default(),
            known: KnownLists::default(),
            shelf: None,
            shelf_cart: None,
            shelf_mode: ShelfMode::All,
            shelf_sort: ShelfSort::Name,
            shelf_views: crate::ShelfViews::default(),
            collection: None,
            gba_video: false,
            kid_mode: KidMode::Off,
            kid_shelf: KID_SHELF_ALL.to_string(),
        }
    }
}

fn state_path(root: &Path) -> PathBuf {
    root.join("Config").join("slot.state")
}

pub fn legacy_turbo_off(root: &Path) -> bool {
    std::fs::read_to_string(state_path(root)).is_ok_and(|text| {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .any(|(key, value)| key.trim() == "turbo" && flag(value.trim()) == Some(false))
    })
}

const RECENTS_FILE: &str = "recents.txt";
const FAVORITES_FILE: &str = "favorites.txt";
const FINISHED_FILE: &str = "finished.txt";

/// Some 80 000 games, at about 50 bytes a line: no real list comes near it.
pub const LIST_MAX: u64 = 4 * 1024 * 1024;

/// The longest file name FAT takes, 255 UTF-16 units, at three bytes of UTF-8 each. A stem is that
/// name less its extension.
const STEM_MAX: usize = 255 * 3;

fn list_path(root: &Path, name: &str) -> PathBuf {
    root.join("Config").join(name)
}

pub fn read_slot_state(root: &Path) -> SlotState {
    with_lists(root, read_settings(root).unwrap_or_default())
}

/// The settings on the card, or none where `read_slot_state` would give the default ones.
pub fn known_slot_state(root: &Path) -> Option<SlotState> {
    read_settings(root).map(|s| with_lists(root, s))
}

fn read_settings(root: &Path) -> Option<SlotState> {
    parse(&String::from_utf8(std::fs::read(state_path(root)).ok()?).ok()?)
}

fn with_lists(root: &Path, mut s: SlotState) -> SlotState {
    (s.recents, s.unread.recents) = read_list(root, RECENTS_FILE);
    keep_recents(&mut s.recents);
    (s.favorites, s.unread.favorites) = read_list(root, FAVORITES_FILE);
    (s.finished, s.unread.finished) = read_list(root, FINISHED_FILE);
    let known = |list: &[Recent], unread| match unread {
        true => Known::default(),
        false => Known::of(list),
    };
    s.known = KnownLists {
        recents: known(&s.recents, s.unread.recents),
        favorites: known(&s.favorites, s.unread.favorites),
        finished: known(&s.finished, s.unread.finished),
    };
    s
}

/// The last games, less those no file can be named after: written back, one could outgrow `LIST_MAX`.
fn keep_recents(list: &mut Vec<Recent>) {
    list.retain(|r| r.stem.len() <= STEM_MAX);
    list.truncate(RECENTS_MAX);
}

/// The file's bytes, or none when there is no file. A link, a pipe, a folder or a file past
/// `LIST_MAX` is an error: something is there, and it is not read.
pub fn list_bytes(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    list_bytes_within(path, LIST_MAX)
}

/// [`list_bytes`] for a file of `max` bytes at most, none of a bigger one read.
pub(crate) fn list_bytes_within(path: &Path, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    // `plain_file` follows links, and opens a pipe before it turns it down.
    let read = std::fs::symlink_metadata(path).and_then(|there| match there.is_file() {
        true => plain_file::read(path, max),
        false => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a plain file",
        )),
    });
    match read {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether `e` is only that the recents outgrew `LIST_MAX`. Ten games at most are kept there, so
/// nothing in the file is worth holding a write back: it starts over.
fn starts_over(name: &str, e: &std::io::Error) -> bool {
    name == RECENTS_FILE && e.kind() == std::io::ErrorKind::InvalidData
}

/// The list, and whether it was there, could not be read and must be kept.
fn read_list(root: &Path, name: &str) -> (Vec<Recent>, bool) {
    let mut list = Vec::new();
    match list_bytes(&list_path(root, name)) {
        Ok(bytes) => add_lines(&mut list, &bytes.unwrap_or_default()),
        Err(e) => {
            eprintln!("slot: {name}: {e}");
            return (list, !starts_over(name, &e));
        }
    }
    (list, false)
}

/// Windows-1252: Latin-1, but for 0x80 to 0x9F. The five bytes it leaves free stay as they are.
fn ansi_char(byte: u8) -> char {
    const HIGH: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    match byte {
        0x80..=0x9F => HIGH.chars().nth(byte as usize - 0x80).unwrap_or(byte as char),
        _ => byte as char,
    }
}

/// The text of a line. One that is not UTF-8 is read as Windows-1252, what a PC set to a western
/// language leaves when it saves in ANSI: its accents come back.
pub fn list_line(line: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(line) {
        Ok(text) => text.into(),
        Err(_) => line.iter().map(|b| ansi_char(*b)).collect(),
    }
}

/// The file's games the list does not have yet. No line is lost to another that is not UTF-8.
fn add_lines(list: &mut Vec<Recent>, bytes: &[u8]) {
    // Notepad's byte order mark is not part of the first game's name.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut seen: HashSet<Recent> = list.iter().cloned().collect();
    for line in bytes.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(r) = recent_value(&list_line(line)).filter(|r| seen.insert(r.clone())) {
            list.push(r);
        }
    }
}

/// `mine` and what the `card` has now, both changed since they were `had`: what either added
/// stays, what either took away goes.
fn joined(had: &[Recent], mine: &[Recent], card: &[Recent]) -> Vec<Recent> {
    let [in_had, in_mine, in_card] = [had, mine, card].map(|l| l.iter().collect::<HashSet<_>>());
    let stays = mine
        .iter()
        .filter(|r| in_card.contains(r) || !in_had.contains(r));
    let came = card
        .iter()
        .filter(|r| !in_mine.contains(r) && !in_had.contains(r));
    stays.chain(came).cloned().collect()
}

fn list_text(list: &[Recent]) -> String {
    list.iter()
        .map(|r| format!("{}/{}\n", platform_key(r.platform), r.stem))
        .collect()
}

/// The list, with what a sync changed on the card since it was `known`.
fn write_list(
    root: &Path,
    name: &str,
    mine: &[Recent],
    unread: bool,
    known: &Known,
) -> std::io::Result<()> {
    let _one = SlotState::hold_lists();
    let path = list_path(root, name);
    let mut list = mine.to_vec();
    if name == RECENTS_FILE {
        keep_recents(&mut list);
    }
    let old = list_bytes(&path);
    let mut had = known.list();
    // A list never read is known all the same once it was written.
    let joins = !unread || had.is_some();
    let on_card = match &old {
        Ok(Some(bytes)) if joins => Some(bytes.as_slice()),
        // Gone from the card is not emptied by a sync: the one in memory is all that is left.
        _ => None,
    };
    // What memory has, not what is written: a line a sync brought is still to be read here, and
    // must not look taken off by the player at the next write.
    let now_known = (unread || had.is_some()).then(|| mine.to_vec());
    // The card has it already: nothing to join, however long it is.
    if matches!(&old, Ok(Some(bytes)) if *bytes == list_text(&list).as_bytes()) {
        *had = now_known;
        return Ok(());
    }
    if let (Some(bytes), Some(had)) = (on_card, had.as_deref()) {
        let mut card = Vec::new();
        add_lines(&mut card, bytes);
        list = joined(had, mine, &card);
    }
    let unread = unread && !old.as_ref().is_err_and(|e| starts_over(name, e));
    let old = match old {
        Ok(old) => Some(old.unwrap_or_default()),
        // Nothing to say, and what is there is not known.
        Err(_) if unread && list.is_empty() && had.as_ref().is_none_or(Vec::is_empty) => {
            return Ok(());
        }
        Err(e) if unread => return Err(e),
        // It was read whole before: the list in memory is the right one.
        Err(_) => None,
    };
    if !joins {
        add_lines(&mut list, old.as_deref().unwrap_or_default());
    }
    if name == RECENTS_FILE {
        keep_recents(&mut list);
    }
    let text = list_text(&list);
    if old.is_some_and(|old| old == text.as_bytes()) {
        *had = now_known;
        return Ok(());
    }
    // It would not be read back: the file that is there still can be.
    if text.len() as u64 > LIST_MAX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "list past its bound",
        ));
    }
    atomic_write(&path, text.as_bytes())?;
    *had = now_known;
    Ok(())
}

impl SlotState {
    /// Recents, Favorites and Finished written again where a change the card refused is still in
    /// memory alone. Whether each is on the card now: one that is not must stay in memory, with
    /// what it was `known`.
    pub fn write_refused_lists(&self, root: &Path) -> [bool; 3] {
        let (unread, known) = (self.unread, &self.known);
        [
            (RECENTS_FILE, &self.recents, unread.recents, &known.recents),
            (FAVORITES_FILE, &self.favorites, unread.favorites, &known.favorites),
            (FINISHED_FILE, &self.finished, unread.finished, &known.finished),
        ]
        .map(|(name, mine, unread, known)| {
            let waits = match known.list().as_deref() {
                Some(had) => had != mine.as_slice(),
                None => unread && !mine.is_empty(),
            };
            if !waits {
                return true;
            }
            let written = write_list(root, name, mine, unread, known);
            if let Err(e) = &written {
                eprintln!("slot: {name}: {e}");
            }
            written.is_ok()
        })
    }
}

pub fn write_slot_state(root: &Path, s: &SlotState) -> std::io::Result<()> {
    let mut text = format!(
        "cart={}\ncart_platform={}\nbrightness={}\nblue_light={}\nvolume={}\nvolume_hp={}\nmuted={}\nmuted_hp={}\nclock_set={}\nzone={}\nclock_24h={}\nnetwork_time={}\nrumble={}\nff_speed={}\nff_sound={}\ncolour_correction_gba={}\ncolour_correction_gb={}\nshader_gba={}\nshader_gb={}\nrewind={}\ngb_palettes={}\ngb_palette={}\nappearance={}\nwallpaper={}\n",
        s.cart.as_deref().unwrap_or(""),
        s.cart_platform.map_or(String::new(), platform_key),
        s.brightness,
        s.blue_light,
        s.volume,
        s.volume_hp,
        s.muted as u8,
        s.muted_hp as u8,
        s.clock_set as u8,
        s.zone.id(),
        s.clock_24h as u8,
        s.network_time as u8,
        s.rumble as u8,
        ff_speed_text(s.ff_speed),
        s.ff_sound as u8,
        s.colour_correction_gba as u8,
        s.colour_correction_gb as u8,
        s.shader_gba.name(),
        s.shader_gb.name(),
        s.rewind as u8,
        s.gb_palettes as u8,
        s.gb_palette.core_name(),
        s.appearance.name(),
        s.wallpaper.key()
    );
    text.push_str(&format!(
        "colour_correction_gbc={}\n",
        s.colour_correction_gbc as u8
    ));
    text.push_str(&format!("shader_gbc={}\n", s.shader_gbc.name()));
    text.push_str(&format!("shader_ps1={}\n", s.shader_ps1.name()));
    text.push_str(&format!("ps1_fill={}\n", s.ps1_fill as u8));
    for (platform, (shader, fill)) in Platform::CONSOLE_VIDEO.into_iter().zip(s.console_video) {
        if shader.is_some() || fill.is_some() {
            let shader = shader.map_or("", Shader::name);
            let fill = fill.map_or("", |value| if value { "1" } else { "0" });
            text.push_str(&format!("video_{}={shader},{fill}\n", platform.dir_name()));
        }
    }
    text.push_str(&format!("dim={}\n", s.dim));
    text.push_str(&format!("saturation={}\n", s.saturation));
    text.push_str(&format!("contrast={}\n", s.contrast));
    text.push_str(&format!("wallpaper_tint={}\n", s.wallpaper_tint.key()));
    text.push_str(&format!("wallpapers_given={}\n", s.wallpapers_given as u8));
    text.push_str(&format!("show_recents={}\n", s.show_recents as u8));
    text.push_str(&format!("show_titles={}\n", s.show_titles as u8));
    text.push_str(&format!("ra_hardcore={}\n", s.ra_hardcore as u8));
    text.push_str(&format!("shelf_tv={}\n", s.shelf_tv as u8));
    text.push_str(&format!("large_text={}\n", s.large_text as u8));
    text.push_str(&format!("high_contrast={}\n", s.high_contrast as u8));
    text.push_str(&format!("reduced_motion={}\n", s.reduced_motion as u8));
    if s.menu_colors != crate::MenuColors::Original {
        text.push_str(&format!("menu_colors={}\n", s.menu_colors.key()));
    }
    if s.cart_sounds != crate::SOUND_MAX {
        text.push_str(&format!("cart_sounds={}\n", s.cart_sounds));
    }
    if s.button_sounds != 0 {
        text.push_str(&format!("button_sounds={}\n", s.button_sounds));
    }
    if s.shelf_music != 0 {
        text.push_str(&format!("shelf_music={}\n", s.shelf_music));
    }
    if s.silent_start {
        text.push_str("silent_start=1\n");
    }
    if s.test_versions {
        text.push_str("test_versions=1\n");
    }
    if !s.boot_screen.is_empty() {
        text.push_str(&format!("boot_screen={}\n", s.boot_screen));
    }
    if s.pixel_wallpapers_given {
        text.push_str("pixel_wallpapers_given=1\n");
    }
    if s.collection_wallpapers_given {
        text.push_str("collection_wallpapers_given=1\n");
    }
    text.push_str(&format!("battery_display={}\n", s.battery_display.key()));
    text.push_str(&format!("language={}\n", s.language.key()));
    if s.language_picked {
        text.push_str("language_picked=1\n");
    }
    text.push_str(&format!("rewind_console={}\n", s.rewind_console as u8));
    if s.wifi_off {
        text.push_str("wifi_off=1\n");
    }
    if s.headset {
        text.push_str("headset=1\n");
    }
    if !s.nickname.is_empty() {
        text.push_str(&format!("nickname={}\n", s.nickname));
    }
    text.push_str(&format!("gb_core={}\n", s.gb_core.as_str()));
    text.push_str(&format!("snes_core={}\n", s.snes_core.as_str()));
    text.push_str(&format!("neogeo_bios={}\n", s.neogeo_bios.as_str()));
    text.push_str(&format!("neogeo_region={}\n", s.neogeo_region.as_str()));
    text.push_str(&format!("game_language={}\n", s.game_language.key()));
    text.push_str(&format!("preemptive_frames={}\n", s.preemptive_frames));
    text.push_str(&format!("left_stick_dpad={}\n", s.left_stick_dpad as u8));
    text.push_str(&format!("resume_insert={}\n", s.resume_insert as u8));
    text.push_str(&format!("resume_power_on={}\n", s.resume_power_on as u8));
    if let Some(min) = s.lid_off_min {
        text.push_str(&format!("lid_off_min={min}\n"));
    }
    text.push_str(&format!("bezel_gba={}\n", s.bezel_gba.key()));
    text.push_str(&format!("bezel_gb={}\n", s.bezel_gb.key()));
    text.push_str(&format!("bezel_gbc={}\n", s.bezel_gbc.key()));
    text.push_str(&format!(
        "overlay_gba={}\n",
        s.overlay_gba.as_deref().unwrap_or_default()
    ));
    text.push_str(&format!(
        "overlay_gb={}\n",
        s.overlay_gb.as_deref().unwrap_or_default()
    ));
    text.push_str(&format!(
        "overlay_gbc={}\n",
        s.overlay_gbc.as_deref().unwrap_or_default()
    ));
    #[cfg(feature = "nds")]
    text.push_str(&format!(
        "overlay_nds={}\n",
        s.overlay_nds.as_deref().unwrap_or_default()
    ));
    text.push_str(&format!("scale_gba={}\n", s.scale_gba.name()));
    text.push_str(&format!("scale_gb={}\n", s.scale_gb.name()));
    text.push_str(&format!("scale_gbc={}\n", s.scale_gbc.name()));
    text.push_str(&format!("stretch_gb={}\n", s.stretch_gb.name()));
    text.push_str(&format!("stretch_gbc={}\n", s.stretch_gbc.name()));
    text.push_str(&format!("blending_gba={}\n", s.blending_gba.key()));
    text.push_str(&format!("blending_gb={}\n", s.blending_gb.key()));
    text.push_str(&format!("blending_gbc={}\n", s.blending_gbc.key()));
    text.push_str(&format!("shelf={}\n", s.shelf.as_deref().unwrap_or("")));
    text.push_str(&format!(
        "shelf_cart={}\n",
        s.shelf_cart.as_ref().map_or(String::new(), |r| format!(
            "{}/{}",
            platform_key(r.platform),
            r.stem
        ))
    ));
    text.push_str(&format!("shelf_mode={}\n", s.shelf_mode.key()));
    if s.shelf_sort != ShelfSort::Name {
        text.push_str(&format!("shelf_sort={}\n", s.shelf_sort.key()));
    }
    text.push_str(&s.shelf_views.lines());
    text.push_str(&format!("kid_mode={}\n", s.kid_mode.key()));
    text.push_str(&format!("kid_shelf={}\n", s.kid_shelf));
    text.push_str(&format!(
        "collection={}\n",
        s.collection.as_deref().unwrap_or("")
    ));
    text.push_str(&format!("gba_video={}\n", s.gba_video as u8));
    atomic_write(&state_path(root), text.as_bytes())?;
    // All three, even when one fails.
    [
        write_list(
            root,
            RECENTS_FILE,
            &s.recents,
            s.unread.recents,
            &s.known.recents,
        ),
        write_list(
            root,
            FAVORITES_FILE,
            &s.favorites,
            s.unread.favorites,
            &s.known.favorites,
        ),
        write_list(
            root,
            FINISHED_FILE,
            &s.finished,
            s.unread.finished,
            &s.known.finished,
        ),
    ]
    .into_iter()
    .collect()
}

fn auto_load_value(value: &str) -> Option<(bool, bool)> {
    match value {
        "1" => Some((true, true)),
        "power" => Some((false, true)),
        "0" => Some((false, false)),
        _ => None,
    }
}

fn parse(text: &str) -> Option<SlotState> {
    let mut cart = None;
    let mut cart_platform = None;
    let mut brightness = None;
    let mut blue_light = None;
    let mut dim = None;
    let mut saturation = None;
    let mut contrast = None;
    let mut volume = None;
    let mut volume_hp = None;
    let mut muted = None;
    let mut muted_hp = None;
    let mut clock_set = None;
    let mut utc_offset_min = None;
    let mut zone = None;
    let mut clock_24h = None;
    let mut network_time = None;
    let mut rumble = None;
    let mut ff_speed = None;
    let mut ff_sound = None;
    let mut colour_correction = None;
    let mut colour_correction_gba = None;
    let mut colour_correction_gb = None;
    let mut colour_correction_gbc = None;
    let mut shader_gba = None;
    let mut shader_gb = None;
    let mut shader_gbc = None;
    let mut shader_ps1 = None;
    let mut ps1_fill = None;
    let mut console_video = [(None, None); Platform::CONSOLE_VIDEO.len()];
    let mut auto_load = None;
    let mut resume_insert = None;
    let mut resume_power_on = None;
    let mut wallpapers_given = None;
    let mut rewind = None;
    let mut rewind_console = None;
    let mut gb_palettes = None;
    let mut gb_palette = None;
    let mut appearance = None;
    let mut wallpaper = None;
    let mut wallpaper_tint = None;
    let mut show_recents = None;
    let mut show_titles = None;
    let mut ra_hardcore = false;
    let mut shelf_tv = None;
    let mut large_text = None;
    let mut high_contrast = None;
    let mut reduced_motion = None;
    let mut menu_colors = None;
    let mut cart_sounds = None;
    let mut button_sounds = None;
    let mut shelf_music = None;
    let mut silent_start = None;
    let mut test_versions = None;
    let mut boot_screen = None;
    let mut pixel_wallpapers_given = None;
    let mut collection_wallpapers_given = None;
    let mut battery_display = None;
    let mut language = None;
    let mut language_picked = false;
    let mut wifi_off = None;
    let mut headset = None;
    let mut nickname = None;
    let mut gb_core = None;
    let mut snes_core = None;
    let mut neogeo_bios = None;
    let mut neogeo_region = None;
    let mut game_language = None;
    let mut preemptive_frames = None;
    let mut left_stick_dpad = None;
    let mut lid_off_min = None;
    let mut bezel_gba = None;
    let mut bezel_gb = None;
    let mut bezel_gbc = None;
    let mut overlay_gba = None;
    let mut overlay_gb = None;
    let mut overlay_gbc = None;
    #[cfg(feature = "nds")]
    let mut overlay_nds = None;
    let mut scale_gba = None;
    let mut scale_gb = None;
    let mut scale_gbc = None;
    let mut stretch_gb = None;
    let mut stretch_gbc = None;
    let mut blending_gba = None;
    let mut blending_gb = None;
    let mut blending_gbc = None;
    let mut shelf = None;
    let mut shelf_cart = None;
    let mut shelf_mode = None;
    let mut shelf_sort = None;
    let mut shelf_views = crate::ShelfViews::default();
    let mut kid_mode = None;
    let mut kid_shelf = None;
    let mut collection = None;
    let mut gba_video = None;
    for line in text.lines().filter(|l| !l.is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "cart" => cart = Some(value.to_string()),
            "cart_platform" => cart_platform = platform_value(value),
            "brightness" => brightness = Some(level(value, BRIGHTNESS_MAX)?),
            "blue_light" => blue_light = Some(level(value, BLUE_LIGHT_MAX)?),
            "dim" => dim = level(value, DIM_MAX),
            "saturation" => saturation = level(value, SATURATION_MAX),
            "contrast" => contrast = level(value, CONTRAST_MAX),
            "volume" => volume = Some(level(value, VOLUME_MAX)?),
            "volume_hp" => volume_hp = Some(level(value, VOLUME_MAX)?),
            "muted" => muted = Some(level(value, 1)? == 1),
            "muted_hp" => muted_hp = Some(level(value, 1)? == 1),
            "clock_set" => clock_set = Some(level(value, 1)? == 1),
            "utc_offset_min" => utc_offset_min = Some(offset(value)?),
            "zone" => zone = Zone::parse(value),
            "clock_24h" => clock_24h = flag(value),
            "network_time" => network_time = flag(value),
            "rumble" => rumble = flag(value),
            "ff_speed" => ff_speed = ff_speed_value(value),
            "ff_sound" => ff_sound = flag(value),
            "colour_correction" => colour_correction = flag(value),
            "colour_correction_gba" => colour_correction_gba = flag(value),
            "colour_correction_gb" => colour_correction_gb = flag(value),
            "colour_correction_gbc" => colour_correction_gbc = flag(value),
            "shader_gba" => shader_gba = Shader::parse(value).filter(|s| Shader::GBA.contains(s)),
            "auto_load" => auto_load = auto_load_value(value),
            "resume_insert" => resume_insert = flag(value),
            "resume_power_on" => resume_power_on = flag(value),
            "wallpapers_given" => wallpapers_given = flag(value),
            "rewind" => rewind = flag(value),
            "rewind_console" => rewind_console = flag(value),
            "gb_palettes" => gb_palettes = flag(value),
            "gb_palette" => gb_palette = GbPalette::parse(value),
            "appearance" => appearance = Appearance::parse(value),
            "wallpaper" => wallpaper = Some(WallpaperPick::parse(value)),
            "wallpaper_tint" => wallpaper_tint = WallpaperTint::parse(value),
            "show_recents" => show_recents = flag(value),
            "show_titles" => show_titles = flag(value),
            "ra_hardcore" => ra_hardcore = flag(value).unwrap_or_default(),
            "shelf_tv" => shelf_tv = flag(value),
            "large_text" => large_text = flag(value),
            "high_contrast" => high_contrast = flag(value),
            "reduced_motion" => reduced_motion = flag(value),
            "menu_colors" => menu_colors = crate::MenuColors::parse(value),
            "cart_sounds" => cart_sounds = level(value, crate::SOUND_MAX),
            "button_sounds" => button_sounds = level(value, crate::SOUND_MAX),
            "shelf_music" => shelf_music = level(value, crate::SOUND_MAX),
            "silent_start" => silent_start = flag(value),
            "test_versions" => test_versions = flag(value),
            "boot_screen" => boot_screen = Some(value.to_string()),
            "pixel_wallpapers_given" => pixel_wallpapers_given = flag(value),
            "collection_wallpapers_given" => collection_wallpapers_given = flag(value),
            "battery_display" => battery_display = BatteryDisplay::parse(value),
            "language" => language = Language::parse(value),
            "language_picked" => language_picked = flag(value).unwrap_or(false),
            "wifi_off" => wifi_off = flag(value),
            "headset" => headset = flag(value),
            "nickname" => nickname = Some(value.to_string()),
            "gb_core" => gb_core = Core::parse(value).filter(|c| c.runs(Platform::Gb)),
            "snes_core" => snes_core = Core::parse(value).filter(|c| c.runs(Platform::Snes)),
            "neogeo_bios" => neogeo_bios = crate::NeoGeoBios::parse(value),
            "neogeo_region" => neogeo_region = crate::NeoGeoRegion::parse(value),
            "game_language" => game_language = crate::GameLanguage::parse(value),
            "preemptive_frames" => preemptive_frames = value.trim().parse::<u8>().ok().filter(|n| *n <= 2),
            "left_stick_dpad" => left_stick_dpad = flag(value),
            "lid_off_min" => lid_off_min = value.parse().ok().filter(|m| LID_OFF_MIN.contains(m)),
            "bezel_gba" => bezel_gba = Some(BezelPick::parse(value)),
            "bezel_gb" => bezel_gb = Some(BezelPick::parse(value)),
            "bezel_gbc" => bezel_gbc = Some(BezelPick::parse(value)),
            "overlay_gba" => overlay_gba = overlay_name(value),
            "overlay_gb" => overlay_gb = overlay_name(value),
            "overlay_gbc" => overlay_gbc = overlay_name(value),
            #[cfg(feature = "nds")]
            "overlay_nds" => overlay_nds = overlay_name(value),
            "scale_gba" => scale_gba = Scale::parse(value),
            "scale_gb" => scale_gb = Scale::parse(value),
            "scale_gbc" => scale_gbc = Scale::parse(value),
            "stretch_gb" => stretch_gb = Stretch::parse(value),
            "stretch_gbc" => stretch_gbc = Stretch::parse(value),
            "blending_gba" => blending_gba = Blending::parse(value),
            "blending_gb" => blending_gb = Blending::parse(value),
            "blending_gbc" => blending_gbc = Blending::parse(value),
            "shelf" => shelf = Some(value.to_string()).filter(|v| !v.is_empty()),
            "shelf_cart" => shelf_cart = recent_value(value),
            "shelf_mode" => shelf_mode = ShelfMode::parse(value),
            "shelf_sort" => shelf_sort = ShelfSort::parse(value),
            "shelf_view" => shelf_views.read(value),
            "kid_mode" => kid_mode = KidMode::parse(value),
            "kid_shelf" => kid_shelf = Some(value.to_string()).filter(|v| !v.is_empty()),
            "collection" => collection = Some(value.to_string()).filter(|v| !v.is_empty()),
            "gba_video" => gba_video = flag(value),
            "shader_gb" => shader_gb = Shader::parse(value).filter(|s| Shader::GB.contains(s)),
            "shader_gbc" => shader_gbc = Shader::parse(value).filter(|s| Shader::GB.contains(s)),
            "shader_ps1" => {
                shader_ps1 = Shader::parse(value).filter(|s| Shader::CONSOLE.contains(s))
            }
            "ps1_fill" => ps1_fill = flag(value),
            _ => {
                if let Some((tag, (shader, fill))) = key
                    .strip_prefix("video_")
                    .zip(value.split_once(','))
                {
                    if let Some(index) = Platform::CONSOLE_VIDEO.iter().position(|p| p.dir_name() == tag) {
                        console_video[index] = (Shader::parse(shader).filter(|s| Shader::CONSOLE.contains(s)), flag(fill));
                    }
                }
            }
        }
    }
    let cart = cart?;
    let fallback = SlotState::default();
    Some(SlotState {
        cart: (!cart.is_empty()).then_some(cart),
        cart_platform,
        brightness: brightness?,
        dim: dim.unwrap_or(fallback.dim),
        blue_light: blue_light?,
        saturation: saturation.unwrap_or(fallback.saturation),
        contrast: contrast.unwrap_or(fallback.contrast),
        volume: volume?,
        volume_hp: volume_hp.or(volume)?,
        muted: muted?,
        muted_hp: muted_hp.or(muted)?,
        clock_set: clock_set?,
        zone: zone.or_else(|| utc_offset_min.map(|m| Zone::for_offset(i64::from(m), now())))?,
        clock_24h: clock_24h.unwrap_or(fallback.clock_24h),
        network_time: network_time.unwrap_or(fallback.network_time),
        rumble: rumble.unwrap_or(fallback.rumble),
        ff_speed: ff_speed.unwrap_or(fallback.ff_speed),
        ff_sound: ff_sound.unwrap_or(fallback.ff_sound),
        colour_correction_gba: colour_correction_gba
            .or(colour_correction)
            .unwrap_or(fallback.colour_correction_gba),
        colour_correction_gb: colour_correction_gb
            .or(colour_correction)
            .unwrap_or(fallback.colour_correction_gb),
        colour_correction_gbc: colour_correction_gbc
            .or(colour_correction_gb)
            .or(colour_correction)
            .unwrap_or(fallback.colour_correction_gbc),
        shader_gba: shader_gba.unwrap_or(fallback.shader_gba),
        shader_gb: shader_gb.unwrap_or(fallback.shader_gb),
        shader_gbc: shader_gbc.or(shader_gb).unwrap_or(fallback.shader_gbc),
        shader_ps1: shader_ps1.unwrap_or(fallback.shader_ps1),
        ps1_fill: ps1_fill.unwrap_or(fallback.ps1_fill),
        console_video,
        resume_insert: resume_insert
            .or(auto_load.map(|(insert, _)| insert))
            .unwrap_or(fallback.resume_insert),
        resume_power_on: resume_power_on
            .or(auto_load.map(|(_, power_on)| power_on))
            .unwrap_or(fallback.resume_power_on),
        rewind: rewind.unwrap_or(fallback.rewind),
        rewind_console: rewind_console.unwrap_or(fallback.rewind_console),
        gb_palettes: gb_palettes.unwrap_or(fallback.gb_palettes),
        gb_palette: gb_palette.unwrap_or(fallback.gb_palette),
        appearance: appearance.unwrap_or(fallback.appearance),
        wallpaper: wallpaper.unwrap_or(fallback.wallpaper),
        wallpaper_tint: wallpaper_tint.unwrap_or(fallback.wallpaper_tint),
        wallpapers_given: wallpapers_given.unwrap_or(fallback.wallpapers_given),
        show_recents: show_recents.unwrap_or(fallback.show_recents),
        show_titles: show_titles.unwrap_or(fallback.show_titles),
        ra_hardcore,
        shelf_tv: shelf_tv.unwrap_or_default(),
        large_text: large_text.unwrap_or(fallback.large_text),
        high_contrast: high_contrast.unwrap_or(fallback.high_contrast),
        reduced_motion: reduced_motion.unwrap_or(fallback.reduced_motion),
        menu_colors: menu_colors.unwrap_or(fallback.menu_colors),
        cart_sounds: cart_sounds.unwrap_or(fallback.cart_sounds),
        button_sounds: button_sounds.unwrap_or(fallback.button_sounds),
        shelf_music: shelf_music.unwrap_or(fallback.shelf_music),
        silent_start: silent_start.unwrap_or(fallback.silent_start),
        test_versions: test_versions.unwrap_or(fallback.test_versions),
        boot_screen: boot_screen.unwrap_or_default(),
        pixel_wallpapers_given: pixel_wallpapers_given.unwrap_or(false),
        collection_wallpapers_given: collection_wallpapers_given.unwrap_or(false),
        battery_display: battery_display.unwrap_or(fallback.battery_display),
        language: language.unwrap_or(fallback.language),
        language_picked,
        wifi_off: wifi_off.unwrap_or(fallback.wifi_off),
        headset: headset.unwrap_or(fallback.headset),
        nickname: nickname.unwrap_or_default(),
        gb_core: gb_core.unwrap_or(Core::Mgba),
        snes_core: snes_core.unwrap_or(fallback.snes_core),
        neogeo_bios: neogeo_bios.unwrap_or(fallback.neogeo_bios),
        neogeo_region: neogeo_region.unwrap_or(fallback.neogeo_region),
        game_language: game_language.unwrap_or(fallback.game_language),
        preemptive_frames: preemptive_frames.unwrap_or(fallback.preemptive_frames),
        left_stick_dpad: left_stick_dpad.unwrap_or(fallback.left_stick_dpad),
        lid_off_min,
        bezel_gba: bezel_gba.unwrap_or(fallback.bezel_gba),
        bezel_gb: bezel_gb.unwrap_or(fallback.bezel_gb),
        bezel_gbc: bezel_gbc.unwrap_or(fallback.bezel_gbc),
        overlay_gba,
        overlay_gb,
        overlay_gbc,
        #[cfg(feature = "nds")]
        overlay_nds,
        scale_gba: scale_gba.unwrap_or(fallback.scale_gba),
        scale_gb: scale_gb.unwrap_or(fallback.scale_gb),
        scale_gbc: scale_gbc.unwrap_or(fallback.scale_gbc),
        stretch_gb: stretch_gb.unwrap_or(fallback.stretch_gb),
        stretch_gbc: stretch_gbc.unwrap_or(fallback.stretch_gbc),
        blending_gba: blending_gba.unwrap_or(fallback.blending_gba),
        blending_gb: blending_gb.unwrap_or(fallback.blending_gb),
        blending_gbc: blending_gbc.unwrap_or(fallback.blending_gbc),
        recents: Vec::new(),
        favorites: Vec::new(),
        finished: Vec::new(),
        unread: UnreadLists::default(),
        known: KnownLists::default(),
        shelf,
        shelf_cart,
        shelf_mode: shelf_mode.unwrap_or(fallback.shelf_mode),
        shelf_sort: shelf_sort.unwrap_or(fallback.shelf_sort),
        shelf_views,
        kid_mode: kid_mode.unwrap_or(KidMode::Off),
        kid_shelf: kid_shelf.unwrap_or_else(|| KID_SHELF_ALL.to_string()),
        collection,
        gba_video: gba_video.unwrap_or(false),
    })
}

pub(crate) fn platform_key(platform: Platform) -> String {
    platform.dir_name().to_ascii_lowercase()
}

pub(crate) fn recent_value(value: &str) -> Option<Recent> {
    let (platform, stem) = value.split_once('/')?;
    Some(Recent {
        platform: platform_value(platform)?,
        stem: stem.to_string(),
    })
    .filter(|r| !r.stem.is_empty())
}

fn platform_value(value: &str) -> Option<Platform> {
    Platform::ALL
        .into_iter()
        .find(|p| value.eq_ignore_ascii_case(p.dir_name()))
}

fn offset(value: &str) -> Option<i16> {
    value
        .parse()
        .ok()
        .filter(|n| (UTC_OFFSET_MIN..=UTC_OFFSET_MAX).contains(n))
}

fn ff_speed_value(value: &str) -> Option<u8> {
    FF_SPEED_TEXT
        .iter()
        .position(|t| *t == value)
        .map(|i| FF_SPEEDS[i])
}

fn ff_speed_text(speed: u8) -> &'static str {
    let at = |speed| FF_SPEEDS.iter().position(|s| *s == speed);
    FF_SPEED_TEXT[at(speed).or(at(FF_SPEED_DEFAULT)).unwrap_or(0)]
}

fn level(value: &str, max: u8) -> Option<u8> {
    value.parse().ok().filter(|n| *n <= max)
}

fn overlay_name(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

fn flag(value: &str) -> Option<bool> {
    level(value, 1).map(|n| n == 1)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
