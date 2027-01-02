use crate::bitmaps::{alpha_rows, button_legend, ButtonLegend, SLOT_H};
use crate::draw::{Canvas, Draw, TexId, OUT_H, OUT_W};
use crate::icon::{gold_ink, CHECK_INK, Icon, WARNING_INK};
use crate::lettering;
use crate::list_parts::LabelCuts;
use crate::plate::{
    blit, old_word, pixel_footer_word, word_face, UndoFace, HINT_EDGE,
};
use crate::power_menu::{MENU_H, MENU_INK, MENU_MIN_PX, MENU_PAD, MENU_PX};
use crate::slot_chrome::{opening, MOUTH_H};
use crate::{readable, text, tone};
use slot_store::{CarouselAction, GameButton, MenuColors, Platform, Shortcut};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickRow {
    FastForward,
    FastForwardSound,
    Screen,
    Rumble,
    DateTime,
    About,
    GbaShader,
    GbShader,
    GbaColourCorrection,
    GbColourCorrection,
    Game,
    ResumePowerOn,
    Rewind,
    GbPalette,
    Theme,
    Wallpaper,
    Recents,
    ShelfMode,
    ShowTitles,
    YearReview,
    ShelfTv,
    KidMode,
    KidShelf,
    /// The list of the games the parent picks for the child.
    KidGames,
    WallpaperTint,
    GbcShader,
    GbcColourCorrection,
    Resume,
    Disc,
    PlayerOne,
    PhonePad,
    States,
    Screenshots,
    Settings,
    ExitGame,
    UndoReset,
    PlayScreen,
    PlayGameplay,
    Shader,
    ColourCorrection,
    Palette,
    ScreenGba,
    GbBezel,
    GbcBezel,
    Bezel,
    GbaBezel,
    ScreenGbc,
    ScreenGb,
    General,
    ShelfPrev,
    ShelfNext,
    ShelfFavorite,
    ShelfForget,
    CollPrev,
    CollNext,
    PlayControls,
    Shortcuts,
    GameUp,
    GameDown,
    GameLeft,
    GameRight,
    GameA,
    GameB,
    GameSelect,
    GameStart,
    GameL,
    GameR,
    GameTurboA,
    GameTurboB,
    ScSave,
    ScLoad,
    ScScreenshot,
    ScBrightUp,
    ScBrightDown,
    ScBlueDown,
    ScBlueUp,
    ScColour,
    ScPaletteBack,
    ScPaletteNext,
    ScShaderNext,
    ScShaderBack,
    ScFastForward,
    ScFastForwardToggle,
    ScRewind,
    ScReset,
    LidOff,
    FetchArt,
    ReplaceArt,
    #[cfg(feature = "nds")]
    FetchBoxArt,
    Controls,
    ControlsShelf,
    ControlsCollections,
    ControlsInGame,
    LeftStick,
    ScreenGeneral,
    Brightness,
    BlueLight,
    Saturation,
    Contrast,
    PlayBrightness,
    PlayBlueLight,
    PlaySaturation,
    PlayContrast,
    ResumeInsert,
    UndoSave,
    UndoLoad,
    GbaScale,
    GbScale,
    GbStretch,
    GbcScale,
    GbcStretch,
    Scale,
    Stretch,
    GbaBlending,
    GbcBlending,
    GbBlending,
    Blending,
    Guide,
    ScGuide,
    Network,
    Wifi,
    WifiPower,
    Networks,
    Headset,
    CheckUpdates,
    Server,
    Romm,
    Nickname,
    RommProtocol,
    RommServer,
    RommPort,
    RommSelfSigned,
    RommPair,
    RommStatus,
    NasCopy,
    RommPairedServer,
    RommDisconnect,
    Sync,
    SyncPeers,
    SyncNow,
    SyncLink,
    SyncJoin,
    SyncUnlink,
    GbaOverlay,
    GbOverlay,
    GbcOverlay,
    Overlay,
    BatteryDisplay,
    Language,
    BootScreen,
    Finished,
    SnesCore,
    Cheats,
    System,
    ShelfFinish,
    ChooseFrench,
    ChooseEnglish,
    ScreenNes,
    ScreenSnes,
    ScreenMd,
    ScreenSms,
    ScreenGg,
    ScreenPs1,
    ScreenDc,
    ScreenPsp,
    ScreenNeoGeo,
    ScreenTic80,
    ConsoleShader,
    ConsoleScale,
    ScreenThisGame,
    PlayScreenThisGame,
    GameFilter,
    GameFraming,
    RestoreGameScreen,
    GbaProfile,
    GbcProfile,
    GbProfile,
    ConsoleProfile,
    GameProfile,
    GameTuned,
    Achievements,
    NeoGeoBios,
    NeoGeoRegion,
    GameLanguage,
    Preemptive,
    Ra,
    RaAccount,
    RaSignIn,
    RaSignOut,
    RaHardcore,
    RaHardcoreInfo,
    GameHardcore,
    Search,
    Save,
    Load,
    More,
    CheckGames,
    Notes,
    SortBy,
    /// How the shelf behind the menu is shown.
    ShelfView,
    Accessibility,
    LargeText,
    HighContrast,
    ReducedMotion,
    KeptCopies,
    /// [`QuickRow::Notes`] of the game in front, on the shelf.
    GameNotes,
    /// The game's pages as pictures, only there when it has some.
    Booklet,
    /// [`QuickRow::Booklet`] of the game in front, on the shelf.
    GameBooklet,
    /// [`QuickRow::Guide`] of the game in front, on the shelf.
    GameGuide,
    /// The pictures of the box of the game in front, only there when it has some.
    GameBox,
    /// What the game in front looks like, only there when it has pictures.
    GamePreview,
    GameDescription,
    ShelfDescription,
    MysteryBox,
    Ambience,
    MenuColors,
    CartSounds,
    ButtonSounds,
    ShelfMusic,
    SilentStart,
    GameControls,
    LocalScope,
    LocalLayout,
    LocalScale,
    LocalSwitch,
    LocalTouch,
    LocalStick,
    LocalDrawing,
    LocalRumble,
    RestoreLocalControls,
    LocalUp,
    LocalDown,
    LocalLeft,
    LocalRight,
    LocalA,
    LocalB,
    LocalSelect,
    LocalStart,
    LocalL,
    LocalR,
    LocalTurboA,
    LocalTurboB,
    TurnOffMusic,
    /// Whether Check for Updates also looks for the test versions.
    TestVersions,
}

impl QuickRow {
    pub const ALL: [QuickRow; 243 + cfg!(feature = "nds") as usize] = [
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Screen,
        QuickRow::Rumble,
        QuickRow::DateTime,
        QuickRow::About,
        QuickRow::GbaShader,
        QuickRow::GbShader,
        QuickRow::GbaColourCorrection,
        QuickRow::GbColourCorrection,
        QuickRow::Game,
        QuickRow::ResumePowerOn,
        QuickRow::Rewind,
        QuickRow::GbPalette,
        QuickRow::Theme,
        QuickRow::Wallpaper,
        QuickRow::Recents,
        QuickRow::ShelfMode,
        QuickRow::ShowTitles,
        QuickRow::YearReview,
        QuickRow::ShelfTv,
        QuickRow::KidMode,
        QuickRow::KidShelf,
        QuickRow::KidGames,
        QuickRow::WallpaperTint,
        QuickRow::GbcShader,
        QuickRow::GbcColourCorrection,
        QuickRow::Resume,
        QuickRow::Disc,
        QuickRow::PlayerOne,
        QuickRow::PhonePad,
        QuickRow::States,
        QuickRow::Screenshots,
        QuickRow::Settings,
        QuickRow::ExitGame,
        QuickRow::UndoReset,
        QuickRow::PlayScreen,
        QuickRow::PlayGameplay,
        QuickRow::Shader,
        QuickRow::ColourCorrection,
        QuickRow::Palette,
        QuickRow::ScreenGba,
        QuickRow::GbBezel,
        QuickRow::GbcBezel,
        QuickRow::Bezel,
        QuickRow::GbaBezel,
        QuickRow::ScreenGbc,
        QuickRow::ScreenGb,
        QuickRow::General,
        QuickRow::ShelfPrev,
        QuickRow::ShelfNext,
        QuickRow::ShelfFavorite,
        QuickRow::ShelfForget,
        QuickRow::CollPrev,
        QuickRow::CollNext,
        QuickRow::PlayControls,
        QuickRow::Shortcuts,
        QuickRow::GameUp,
        QuickRow::GameDown,
        QuickRow::GameLeft,
        QuickRow::GameRight,
        QuickRow::GameA,
        QuickRow::GameB,
        QuickRow::GameSelect,
        QuickRow::GameStart,
        QuickRow::GameL,
        QuickRow::GameR,
        QuickRow::GameTurboA,
        QuickRow::GameTurboB,
        QuickRow::ScSave,
        QuickRow::ScLoad,
        QuickRow::ScScreenshot,
        QuickRow::ScBrightUp,
        QuickRow::ScBrightDown,
        QuickRow::ScBlueDown,
        QuickRow::ScBlueUp,
        QuickRow::ScColour,
        QuickRow::ScPaletteBack,
        QuickRow::ScPaletteNext,
        QuickRow::ScShaderNext,
        QuickRow::ScShaderBack,
        QuickRow::ScFastForward,
        QuickRow::ScFastForwardToggle,
        QuickRow::ScRewind,
        QuickRow::ScReset,
        QuickRow::LidOff,
        QuickRow::FetchArt,
        QuickRow::ReplaceArt,
        #[cfg(feature = "nds")]
        QuickRow::FetchBoxArt,
        QuickRow::Controls,
        QuickRow::ControlsShelf,
        QuickRow::ControlsCollections,
        QuickRow::ControlsInGame,
        QuickRow::LeftStick,
        QuickRow::ScreenGeneral,
        QuickRow::Brightness,
        QuickRow::BlueLight,
        QuickRow::Saturation,
        QuickRow::Contrast,
        QuickRow::PlayBrightness,
        QuickRow::PlayBlueLight,
        QuickRow::PlaySaturation,
        QuickRow::PlayContrast,
        QuickRow::ResumeInsert,
        QuickRow::UndoSave,
        QuickRow::UndoLoad,
        QuickRow::GbaScale,
        QuickRow::GbScale,
        QuickRow::GbStretch,
        QuickRow::GbcScale,
        QuickRow::GbcStretch,
        QuickRow::Scale,
        QuickRow::Stretch,
        QuickRow::GbaBlending,
        QuickRow::GbcBlending,
        QuickRow::GbBlending,
        QuickRow::Blending,
        QuickRow::Guide,
        QuickRow::ScGuide,
        QuickRow::Network,
        QuickRow::Wifi,
        QuickRow::WifiPower,
        QuickRow::Networks,
        QuickRow::Headset,
        QuickRow::CheckUpdates,
        QuickRow::Server,
        QuickRow::Romm,
        QuickRow::Nickname,
        QuickRow::RommProtocol,
        QuickRow::RommServer,
        QuickRow::RommPort,
        QuickRow::RommSelfSigned,
        QuickRow::RommPair,
        QuickRow::RommStatus,
        QuickRow::NasCopy,
        QuickRow::RommPairedServer,
        QuickRow::RommDisconnect,
        QuickRow::Sync,
        QuickRow::SyncPeers,
        QuickRow::SyncNow,
        QuickRow::SyncLink,
        QuickRow::SyncJoin,
        QuickRow::SyncUnlink,
        QuickRow::GbaOverlay,
        QuickRow::GbOverlay,
        QuickRow::GbcOverlay,
        QuickRow::Overlay,
        QuickRow::BatteryDisplay,
        QuickRow::Language,
        QuickRow::BootScreen,
        QuickRow::Finished,
        QuickRow::SnesCore,
        QuickRow::Cheats,
        QuickRow::System,
        QuickRow::ShelfFinish,
        QuickRow::ChooseFrench,
        QuickRow::ChooseEnglish,
        QuickRow::ScreenNes,
        QuickRow::ScreenSnes,
        QuickRow::ScreenMd,
        QuickRow::ScreenSms,
        QuickRow::ScreenGg,
        QuickRow::ScreenPs1,
        QuickRow::ScreenDc,
        QuickRow::ScreenPsp,
        QuickRow::ScreenNeoGeo,
        QuickRow::ScreenTic80,
        QuickRow::ConsoleShader,
        QuickRow::ConsoleScale,
        QuickRow::ScreenThisGame,
        QuickRow::PlayScreenThisGame,
        QuickRow::GameFilter,
        QuickRow::GameFraming,
        QuickRow::RestoreGameScreen,
        QuickRow::GbaProfile,
        QuickRow::GbcProfile,
        QuickRow::GbProfile,
        QuickRow::ConsoleProfile,
        QuickRow::GameProfile,
        QuickRow::GameTuned,
        QuickRow::Achievements,
        QuickRow::NeoGeoBios,
        QuickRow::NeoGeoRegion,
        QuickRow::GameLanguage,
        QuickRow::Preemptive,
        QuickRow::Ra,
        QuickRow::RaAccount,
        QuickRow::RaSignIn,
        QuickRow::RaSignOut,
        QuickRow::RaHardcore,
        QuickRow::RaHardcoreInfo,
        QuickRow::GameHardcore,
        QuickRow::Search,
        QuickRow::Save,
        QuickRow::Load,
        QuickRow::More,
        QuickRow::CheckGames,
        QuickRow::Notes,
        QuickRow::SortBy,
        QuickRow::ShelfView,
        QuickRow::Accessibility,
        QuickRow::LargeText,
        QuickRow::HighContrast,
        QuickRow::ReducedMotion,
        QuickRow::KeptCopies,
        QuickRow::GameNotes,
        QuickRow::Booklet,
        QuickRow::GameBooklet,
        QuickRow::GameGuide,
        QuickRow::GameBox,
        QuickRow::GamePreview,
        QuickRow::GameDescription,
        QuickRow::ShelfDescription,
        QuickRow::MysteryBox,
        QuickRow::Ambience,
        QuickRow::MenuColors,
        QuickRow::CartSounds,
        QuickRow::ButtonSounds,
        QuickRow::ShelfMusic,
        QuickRow::SilentStart,
        QuickRow::GameControls,
        QuickRow::LocalScope,
        QuickRow::LocalLayout,
        QuickRow::LocalScale,
        QuickRow::LocalSwitch,
        QuickRow::LocalTouch,
        QuickRow::LocalStick,
        QuickRow::LocalDrawing,
        QuickRow::LocalRumble,
        QuickRow::RestoreLocalControls,
        QuickRow::LocalUp,
        QuickRow::LocalDown,
        QuickRow::LocalLeft,
        QuickRow::LocalRight,
        QuickRow::LocalA,
        QuickRow::LocalB,
        QuickRow::LocalSelect,
        QuickRow::LocalStart,
        QuickRow::LocalL,
        QuickRow::LocalR,
        QuickRow::LocalTurboA,
        QuickRow::LocalTurboB,
        QuickRow::TurnOffMusic,
        QuickRow::TestVersions,
    ];

    pub const MAIN: [QuickRow; 8] = [
        QuickRow::Search,
        QuickRow::General,
        QuickRow::Game,
        QuickRow::Controls,
        QuickRow::Screen,
        QuickRow::Network,
        QuickRow::System,
        // There only with a track in the music player.
        QuickRow::TurnOffMusic,
    ];

    /// The Shelf page, in the order its rows show.
    pub const GENERAL: [QuickRow; 16] = [
        QuickRow::Theme,
        QuickRow::Wallpaper,
        QuickRow::WallpaperTint,
        QuickRow::ShelfMode,
        QuickRow::SortBy,
        QuickRow::ShelfView,
        QuickRow::MysteryBox,
        QuickRow::Recents,
        QuickRow::ShowTitles,
        QuickRow::YearReview,
        QuickRow::ShelfTv,
        QuickRow::Ambience,
        QuickRow::Accessibility,
        QuickRow::KidMode,
        QuickRow::KidShelf,
        QuickRow::KidGames,
    ];

    pub const AMBIENCE: [QuickRow; 5] = [
        QuickRow::MenuColors,
        QuickRow::CartSounds,
        QuickRow::ButtonSounds,
        QuickRow::ShelfMusic,
        QuickRow::SilentStart,
    ];

    pub const ACCESSIBILITY: [QuickRow; 3] = [
        QuickRow::LargeText,
        QuickRow::HighContrast,
        QuickRow::ReducedMotion,
    ];

    pub const SYSTEM: [QuickRow; 19] = [
        QuickRow::Wifi,
        QuickRow::Headset,
        QuickRow::DateTime,
        QuickRow::Nickname,
        QuickRow::Language,
        QuickRow::BootScreen,
        QuickRow::LidOff,
        QuickRow::BatteryDisplay,
        QuickRow::GameNotes,
        QuickRow::ShelfDescription,
        QuickRow::GameBox,
        QuickRow::GamePreview,
        QuickRow::GameGuide,
        QuickRow::GameBooklet,
        QuickRow::KeptCopies,
        QuickRow::CheckGames,
        QuickRow::CheckUpdates,
        QuickRow::TestVersions,
        QuickRow::About,
    ];

    pub const WIFI: [QuickRow; 2] = [QuickRow::WifiPower, QuickRow::Networks];

    pub const NETWORK: [QuickRow; 7 + cfg!(feature = "nds") as usize] = [
        QuickRow::Server,
        QuickRow::Romm,
        QuickRow::Ra,
        QuickRow::FetchArt,
        QuickRow::ReplaceArt,
        QuickRow::Sync,
        #[cfg(feature = "nds")]
        QuickRow::FetchBoxArt,
        QuickRow::NasCopy,
    ];

    pub const ROMM: [QuickRow; 8] = [
        QuickRow::RommProtocol,
        QuickRow::RommServer,
        QuickRow::RommPort,
        QuickRow::RommSelfSigned,
        QuickRow::RommPair,
        QuickRow::RommStatus,
        QuickRow::RommPairedServer,
        QuickRow::RommDisconnect,
    ];

    /// The consoles linked with this one; Linked Consoles, Sync Now and Unlink show once linked.
    pub const SYNC: [QuickRow; 5] = [
        QuickRow::SyncPeers,
        QuickRow::SyncNow,
        QuickRow::SyncLink,
        QuickRow::SyncJoin,
        QuickRow::SyncUnlink,
    ];

    pub const SYNC_LINKED: [QuickRow; 3] = [
        QuickRow::SyncPeers,
        QuickRow::SyncNow,
        QuickRow::SyncUnlink,
    ];

    pub const ROMM_SETUP: [QuickRow; 5] = [
        QuickRow::RommProtocol,
        QuickRow::RommServer,
        QuickRow::RommPort,
        QuickRow::RommSelfSigned,
        QuickRow::RommPair,
    ];

    pub const ROMM_PAIRED: [QuickRow; 3] = [
        QuickRow::RommStatus,
        QuickRow::RommPairedServer,
        QuickRow::RommDisconnect,
    ];

    /// The RetroAchievements account: Sign In until signed in, then the account and Sign Out.
    pub const RA: [QuickRow; 5] = [
        QuickRow::RaAccount,
        QuickRow::RaSignIn,
        QuickRow::RaSignOut,
        QuickRow::RaHardcore,
        QuickRow::RaHardcoreInfo,
    ];

    pub const RA_SIGNED_IN: [QuickRow; 2] = [QuickRow::RaAccount, QuickRow::RaSignOut];

    pub const CONTROL_PAGES: [QuickRow; 4] = [
        QuickRow::ControlsShelf,
        QuickRow::ControlsCollections,
        QuickRow::Shortcuts,
        QuickRow::ControlsInGame,
    ];

    pub const SHELF_KEYS: [QuickRow; 5] = [
        QuickRow::ShelfPrev,
        QuickRow::ShelfNext,
        QuickRow::ShelfFavorite,
        QuickRow::ShelfForget,
        QuickRow::ShelfFinish,
    ];

    pub const COLLECTION_KEYS: [QuickRow; 2] = [QuickRow::CollPrev, QuickRow::CollNext];

    pub const CONTROLS: [QuickRow; 12] = [
        QuickRow::GameUp,
        QuickRow::GameDown,
        QuickRow::GameLeft,
        QuickRow::GameRight,
        QuickRow::GameA,
        QuickRow::GameB,
        QuickRow::GameSelect,
        QuickRow::GameStart,
        QuickRow::GameL,
        QuickRow::GameR,
        QuickRow::GameTurboA,
        QuickRow::GameTurboB,
    ];

    pub const SHORTCUTS: [QuickRow; 17] = [
        QuickRow::ScSave,
        QuickRow::ScLoad,
        QuickRow::ScReset,
        QuickRow::ScRewind,
        QuickRow::ScFastForward,
        QuickRow::ScFastForwardToggle,
        QuickRow::ScScreenshot,
        QuickRow::ScGuide,
        QuickRow::ScBrightDown,
        QuickRow::ScBrightUp,
        QuickRow::ScBlueDown,
        QuickRow::ScBlueUp,
        QuickRow::ScColour,
        QuickRow::ScPaletteBack,
        QuickRow::ScPaletteNext,
        QuickRow::ScShaderBack,
        QuickRow::ScShaderNext,
    ];

    pub const SCREEN: [QuickRow; 15] = [
        QuickRow::ScreenGeneral,
        QuickRow::ScreenGba,
        QuickRow::ScreenGbc,
        QuickRow::ScreenGb,
        QuickRow::ScreenNes,
        QuickRow::ScreenSnes,
        QuickRow::ScreenMd,
        QuickRow::ScreenSms,
        QuickRow::ScreenGg,
        QuickRow::ScreenPs1,
        QuickRow::ScreenDc,
        QuickRow::ScreenPsp,
        QuickRow::ScreenNeoGeo,
        QuickRow::ScreenTic80,
        QuickRow::ScreenThisGame,
    ];

    pub const SCREEN_CONSOLE: [QuickRow; 3] =
        [QuickRow::ConsoleProfile, QuickRow::ConsoleShader, QuickRow::ConsoleScale];
    pub const LANGUAGE_SETUP: [QuickRow; 2] = [QuickRow::ChooseFrench, QuickRow::ChooseEnglish];

    pub fn screen_console(self) -> Option<Platform> {
        Some(match self {
            QuickRow::ScreenNes => Platform::Nes,
            QuickRow::ScreenSnes => Platform::Snes,
            QuickRow::ScreenMd => Platform::Md,
            QuickRow::ScreenSms => Platform::Sms,
            QuickRow::ScreenGg => Platform::Gg,
            QuickRow::ScreenPs1 => Platform::Ps1,
            QuickRow::ScreenDc => Platform::Dc,
            QuickRow::ScreenPsp => Platform::Psp,
            QuickRow::ScreenNeoGeo => Platform::NeoGeo,
            QuickRow::ScreenTic80 => Platform::Tic80,
            _ => return None,
        })
    }

    pub const SCREEN_GENERAL: [QuickRow; 4] = [
        QuickRow::Brightness,
        QuickRow::BlueLight,
        QuickRow::Saturation,
        QuickRow::Contrast,
    ];

    pub const SCREEN_GBA: [QuickRow; 7] = [
        QuickRow::GbaProfile,
        QuickRow::GbaShader,
        QuickRow::GbaOverlay,
        QuickRow::GbaColourCorrection,
        QuickRow::GbaBlending,
        QuickRow::GbaBezel,
        QuickRow::GbaScale,
    ];

    pub const SCREEN_GBC: [QuickRow; 8] = [
        QuickRow::GbcProfile,
        QuickRow::GbcShader,
        QuickRow::GbcOverlay,
        QuickRow::GbcColourCorrection,
        QuickRow::GbcBlending,
        QuickRow::GbcBezel,
        QuickRow::GbcScale,
        QuickRow::GbcStretch,
    ];

    pub const SCREEN_GB: [QuickRow; 9] = [
        QuickRow::GbProfile,
        QuickRow::GbShader,
        QuickRow::GbOverlay,
        QuickRow::GbColourCorrection,
        QuickRow::GbBlending,
        QuickRow::GbPalette,
        QuickRow::GbBezel,
        QuickRow::GbScale,
        QuickRow::GbStretch,
    ];

    pub const GAME: [QuickRow; 12] = [
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Rewind,
        QuickRow::Preemptive,
        QuickRow::SnesCore,
        QuickRow::NeoGeoBios,
        QuickRow::NeoGeoRegion,
        QuickRow::GameLanguage,
        QuickRow::Rumble,
        QuickRow::LeftStick,
        QuickRow::ResumeInsert,
        QuickRow::ResumePowerOn,
    ];

    /// The in-game menu's first page: the same five rows for every game, none ever hidden.
    pub const PLAY: [QuickRow; 5] = [
        QuickRow::Resume,
        QuickRow::Save,
        QuickRow::Load,
        QuickRow::More,
        QuickRow::ExitGame,
    ];

    /// Behind More: the undo while there is one, the rows every game has, then those only some have.
    pub const MORE: [QuickRow; 18] = [
        QuickRow::UndoSave,
        QuickRow::UndoLoad,
        QuickRow::UndoReset,
        QuickRow::States,
        QuickRow::Finished,
        QuickRow::Settings,
        QuickRow::Guide,
        QuickRow::Booklet,
        QuickRow::Notes,
        QuickRow::GameDescription,
        QuickRow::Cheats,
        QuickRow::Disc,
        QuickRow::PlayerOne,
        QuickRow::PhonePad,
        QuickRow::Screenshots,
        QuickRow::Achievements,
        QuickRow::GameHardcore,
        QuickRow::GameControls,
    ];

    /// The rows that stay in their place when they cannot be used, drawn hollow.
    pub const CAN_BE_OFF: [QuickRow; 6] = [
        QuickRow::Save,
        QuickRow::Load,
        QuickRow::States,
        QuickRow::Guide,
        QuickRow::Notes,
        QuickRow::Cheats,
    ];

    pub const SETTINGS: [QuickRow; 3] = [
        QuickRow::PlayScreen,
        QuickRow::PlayGameplay,
        QuickRow::PlayControls,
    ];

    pub const PLAY_SCREEN: [QuickRow; 13] = [
        QuickRow::Shader,
        QuickRow::Overlay,
        QuickRow::Bezel,
        QuickRow::Scale,
        QuickRow::Stretch,
        QuickRow::Palette,
        QuickRow::ColourCorrection,
        QuickRow::Blending,
        QuickRow::PlayBrightness,
        QuickRow::PlayBlueLight,
        QuickRow::PlaySaturation,
        QuickRow::PlayContrast,
        QuickRow::PlayScreenThisGame,
    ];

    pub const THIS_GAME_SCREEN: [QuickRow; 5] = [
        QuickRow::GameFilter,
        QuickRow::GameFraming,
        QuickRow::GameProfile,
        QuickRow::GameTuned,
        QuickRow::RestoreGameScreen,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    const LOCAL_BUTTONS: [QuickRow; 12] = [QuickRow::LocalUp, QuickRow::LocalDown, QuickRow::LocalLeft, QuickRow::LocalRight, QuickRow::LocalA, QuickRow::LocalB, QuickRow::LocalSelect, QuickRow::LocalStart, QuickRow::LocalL, QuickRow::LocalR, QuickRow::LocalTurboA, QuickRow::LocalTurboB];

    const LOCAL_CONTROLS: [QuickRow; 21] = [QuickRow::LocalScope,
        QuickRow::LocalLayout, QuickRow::LocalScale, QuickRow::LocalSwitch, QuickRow::LocalTouch, QuickRow::LocalStick, QuickRow::LocalDrawing,
        QuickRow::LocalUp, QuickRow::LocalDown, QuickRow::LocalLeft, QuickRow::LocalRight, QuickRow::LocalA, QuickRow::LocalB, QuickRow::LocalSelect, QuickRow::LocalStart, QuickRow::LocalL, QuickRow::LocalR, QuickRow::LocalTurboA, QuickRow::LocalTurboB, QuickRow::LocalRumble, QuickRow::RestoreLocalControls];

    pub fn local_game_button(self) -> Option<GameButton> {
        let at = Self::LOCAL_BUTTONS.iter().position(|row| *row == self)?;
        Self::CONTROLS[at].game_button()
    }

    /// A row of the game's own controls that takes a button: one of its console's, or one of the
    /// two that the screens of a DS game take.
    pub fn local_binds(self) -> bool {
        self.local_game_button().is_some()
            || matches!(self, QuickRow::LocalSwitch | QuickRow::LocalTouch)
    }

    pub fn local_controls(self) -> bool {
        Self::LOCAL_CONTROLS.contains(&self)
    }

    pub fn page(self) -> &'static [QuickRow] {
        match self {
            r if r.local_controls() => &Self::LOCAL_CONTROLS,
            QuickRow::GameFilter
            | QuickRow::GameFraming
            | QuickRow::GameProfile
            | QuickRow::GameTuned
            | QuickRow::RestoreGameScreen => &QuickRow::THIS_GAME_SCREEN,
            QuickRow::ScreenThisGame => &QuickRow::SCREEN,
            QuickRow::ChooseFrench | QuickRow::ChooseEnglish => &QuickRow::LANGUAGE_SETUP,
            QuickRow::ConsoleProfile | QuickRow::ConsoleShader | QuickRow::ConsoleScale => {
                &QuickRow::SCREEN_CONSOLE
            },
            QuickRow::ShelfFinish => &QuickRow::SHELF_KEYS,
            r if r.screen_console().is_some() => &QuickRow::SCREEN,
            QuickRow::ScreenGeneral
            | QuickRow::ScreenGba
            | QuickRow::ScreenGbc
            | QuickRow::ScreenGb => &QuickRow::SCREEN,
            QuickRow::Brightness
            | QuickRow::BlueLight
            | QuickRow::Saturation
            | QuickRow::Contrast => &QuickRow::SCREEN_GENERAL,
            QuickRow::PlayBrightness
            | QuickRow::PlayBlueLight
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast => &QuickRow::PLAY_SCREEN,
            QuickRow::GbaProfile
            | QuickRow::GbaShader
            | QuickRow::GbaOverlay
            | QuickRow::GbaColourCorrection
            | QuickRow::GbaBlending
            | QuickRow::GbaBezel
            | QuickRow::GbaScale => &QuickRow::SCREEN_GBA,
            QuickRow::GbcProfile
            | QuickRow::GbcShader
            | QuickRow::GbcOverlay
            | QuickRow::GbcColourCorrection
            | QuickRow::GbcBlending
            | QuickRow::GbcBezel
            | QuickRow::GbcScale
            | QuickRow::GbcStretch => &QuickRow::SCREEN_GBC,
            QuickRow::GbProfile
            | QuickRow::GbShader
            | QuickRow::GbOverlay
            | QuickRow::GbColourCorrection
            | QuickRow::GbBlending
            | QuickRow::GbPalette
            | QuickRow::GbBezel
            | QuickRow::GbScale
            | QuickRow::GbStretch => &QuickRow::SCREEN_GB,
            QuickRow::FastForward
            | QuickRow::FastForwardSound
            | QuickRow::Rewind
            | QuickRow::SnesCore
            | QuickRow::NeoGeoBios
            | QuickRow::NeoGeoRegion
            | QuickRow::GameLanguage
            | QuickRow::Preemptive
            | QuickRow::Rumble
            | QuickRow::LeftStick
            | QuickRow::ResumeInsert
            | QuickRow::ResumePowerOn => &QuickRow::GAME,
            QuickRow::Wallpaper
            | QuickRow::WallpaperTint
            | QuickRow::Theme
            | QuickRow::Recents
            | QuickRow::ShelfMode
            | QuickRow::SortBy
            | QuickRow::ShelfView
            | QuickRow::MysteryBox
            | QuickRow::ShowTitles
            | QuickRow::YearReview
            | QuickRow::ShelfTv
            | QuickRow::Ambience
            | QuickRow::Accessibility
            | QuickRow::KidMode
            | QuickRow::KidShelf
            | QuickRow::KidGames => &QuickRow::GENERAL,
            QuickRow::LargeText | QuickRow::HighContrast | QuickRow::ReducedMotion => &QuickRow::ACCESSIBILITY,
            QuickRow::MenuColors
            | QuickRow::CartSounds
            | QuickRow::ButtonSounds
            | QuickRow::ShelfMusic
            | QuickRow::SilentStart => &QuickRow::AMBIENCE,
            QuickRow::Wifi
            | QuickRow::Headset
            | QuickRow::DateTime
            | QuickRow::LidOff
            | QuickRow::BatteryDisplay
            | QuickRow::Language
            | QuickRow::BootScreen
            | QuickRow::GameNotes
            | QuickRow::ShelfDescription
            | QuickRow::GameBox
            | QuickRow::GamePreview
            | QuickRow::GameGuide
            | QuickRow::GameBooklet
            | QuickRow::KeptCopies
            | QuickRow::CheckGames
            | QuickRow::CheckUpdates
            | QuickRow::TestVersions
            | QuickRow::About
            | QuickRow::Nickname => &QuickRow::SYSTEM,
            QuickRow::WifiPower | QuickRow::Networks => &QuickRow::WIFI,
            QuickRow::FetchArt
            | QuickRow::ReplaceArt
            | QuickRow::Romm
            | QuickRow::NasCopy
            | QuickRow::Ra
            | QuickRow::Sync
            | QuickRow::Server => &QuickRow::NETWORK,
            QuickRow::SyncPeers
            | QuickRow::SyncNow
            | QuickRow::SyncLink
            | QuickRow::SyncJoin
            | QuickRow::SyncUnlink => &QuickRow::SYNC,
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt => &QuickRow::NETWORK,
            QuickRow::RommProtocol
            | QuickRow::RommServer
            | QuickRow::RommPort
            | QuickRow::RommSelfSigned
            | QuickRow::RommPair
            | QuickRow::RommStatus
            | QuickRow::RommPairedServer
            | QuickRow::RommDisconnect => &QuickRow::ROMM,
            QuickRow::RaAccount | QuickRow::RaSignIn | QuickRow::RaSignOut | QuickRow::RaHardcore | QuickRow::RaHardcoreInfo => &QuickRow::RA,
            QuickRow::ControlsShelf
            | QuickRow::ControlsCollections
            | QuickRow::Shortcuts
            | QuickRow::ControlsInGame => &QuickRow::CONTROL_PAGES,
            QuickRow::Resume
            | QuickRow::Save
            | QuickRow::Load
            | QuickRow::More
            | QuickRow::ExitGame => &QuickRow::PLAY,
            QuickRow::Disc
            | QuickRow::PlayerOne
            | QuickRow::PhonePad
            | QuickRow::UndoSave
            | QuickRow::UndoLoad
            | QuickRow::UndoReset
            | QuickRow::States
            | QuickRow::Screenshots
            | QuickRow::Guide
            | QuickRow::Booklet
            | QuickRow::Notes
            | QuickRow::GameDescription
            | QuickRow::Cheats
            | QuickRow::Achievements
            | QuickRow::GameHardcore
            | QuickRow::GameControls
            | QuickRow::Finished
            | QuickRow::Settings => &QuickRow::MORE,
            QuickRow::PlayScreen | QuickRow::PlayGameplay | QuickRow::PlayControls => {
                &QuickRow::SETTINGS
            }
            r if r.game_button().is_some() => &QuickRow::CONTROLS,
            r if r.shortcut().is_some() => &QuickRow::SHORTCUTS,
            QuickRow::CollPrev | QuickRow::CollNext => &QuickRow::COLLECTION_KEYS,
            r if r.carousel_action().is_some() => &QuickRow::SHELF_KEYS,
            QuickRow::Shader
            | QuickRow::PlayScreenThisGame
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::Bezel
            | QuickRow::Overlay
            | QuickRow::Scale
            | QuickRow::Stretch
            | QuickRow::Blending => &QuickRow::PLAY_SCREEN,
            _ => &QuickRow::MAIN,
        }
    }

    pub fn parent(self) -> Option<QuickRow> {
        match self.page()[0] {
            QuickRow::GameFilter => Some(QuickRow::ScreenThisGame),
            QuickRow::ScreenGeneral => Some(QuickRow::Screen),
            QuickRow::Brightness => Some(QuickRow::ScreenGeneral),
            QuickRow::GbaProfile => Some(QuickRow::ScreenGba),
            QuickRow::GbcProfile => Some(QuickRow::ScreenGbc),
            QuickRow::GbProfile => Some(QuickRow::ScreenGb),
            QuickRow::FastForward => Some(QuickRow::Game),
            QuickRow::UndoSave => Some(QuickRow::More),
            QuickRow::PlayScreen => Some(QuickRow::Settings),
            QuickRow::Shader => Some(QuickRow::PlayScreen),
            QuickRow::GameUp => Some(QuickRow::ControlsInGame),
            QuickRow::ScSave => Some(QuickRow::Shortcuts),
            QuickRow::Theme => Some(QuickRow::General),
            QuickRow::LargeText => Some(QuickRow::Accessibility),
            QuickRow::MenuColors => Some(QuickRow::Ambience),
            QuickRow::Wifi => Some(QuickRow::System),
            QuickRow::Server => Some(QuickRow::Network),
            QuickRow::RommProtocol => Some(QuickRow::Romm),
            QuickRow::RaAccount => Some(QuickRow::Ra),
            QuickRow::SyncPeers => Some(QuickRow::Sync),
            QuickRow::WifiPower => Some(QuickRow::Wifi),
            QuickRow::ControlsShelf => Some(QuickRow::Controls),
            QuickRow::ShelfPrev => Some(QuickRow::ControlsShelf),
            QuickRow::CollPrev => Some(QuickRow::ControlsCollections),
            QuickRow::ControlsCollections => Some(QuickRow::Controls),
            _ => None,
        }
    }

    pub fn parent_in_game(self) -> Option<QuickRow> {
        if self.local_controls() { return Some(Self::GameControls); }
        if self == Self::GameControls { return Some(Self::More); }
        match self.parent() {
            Some(QuickRow::ScreenThisGame) => Some(QuickRow::PlayScreenThisGame),
            Some(QuickRow::Game) => Some(QuickRow::PlayGameplay),
            Some(QuickRow::ControlsInGame) => Some(QuickRow::PlayControls),
            parent => parent,
        }
    }

    pub fn centred(self) -> bool {
        [
            &QuickRow::MAIN[..],
            &QuickRow::PLAY,
            &QuickRow::MORE,
            &QuickRow::SETTINGS,
            &QuickRow::SCREEN,
            &QuickRow::NETWORK,
            &QuickRow::CONTROL_PAGES,
            &QuickRow::SYNC,
            &QuickRow::LANGUAGE_SETUP,
            &QuickRow::THIS_GAME_SCREEN,
        ]
        .contains(&self.page())
    }

    pub fn child(self) -> Option<QuickRow> {
        match self {
            r if r.screen_console().is_some() => Some(QuickRow::SCREEN_CONSOLE[0]),
            QuickRow::Screen => Some(QuickRow::SCREEN[0]),
            QuickRow::Game => Some(QuickRow::GAME[0]),
            QuickRow::More => Some(QuickRow::MORE[0]),
            QuickRow::GameControls => Some(QuickRow::LocalScope),
            QuickRow::Settings => Some(QuickRow::SETTINGS[0]),
            QuickRow::PlayScreen => Some(QuickRow::PLAY_SCREEN[0]),
            QuickRow::ScreenThisGame | QuickRow::PlayScreenThisGame => Some(QuickRow::GameFilter),
            QuickRow::PlayGameplay => Some(QuickRow::GAME[0]),
            QuickRow::PlayControls => Some(QuickRow::CONTROLS[0]),
            QuickRow::Shortcuts => Some(QuickRow::SHORTCUTS[0]),
            QuickRow::General => Some(QuickRow::GENERAL[0]),
            QuickRow::Accessibility => Some(QuickRow::LargeText),
            QuickRow::Ambience => Some(QuickRow::AMBIENCE[0]),
            QuickRow::System => Some(QuickRow::SYSTEM[0]),
            QuickRow::Network => Some(QuickRow::NETWORK[0]),
            QuickRow::Romm => Some(QuickRow::ROMM[0]),
            QuickRow::Ra => Some(QuickRow::RA[0]),
            QuickRow::Sync => Some(QuickRow::SYNC[0]),
            QuickRow::Wifi => Some(QuickRow::WIFI[0]),
            QuickRow::Controls => Some(QuickRow::CONTROL_PAGES[0]),
            QuickRow::ControlsShelf => Some(QuickRow::SHELF_KEYS[0]),
            QuickRow::ControlsCollections => Some(QuickRow::COLLECTION_KEYS[0]),
            QuickRow::ControlsInGame => Some(QuickRow::CONTROLS[0]),
            QuickRow::ScreenGeneral => Some(QuickRow::SCREEN_GENERAL[0]),
            QuickRow::ScreenGba => Some(QuickRow::SCREEN_GBA[0]),
            QuickRow::ScreenGbc => Some(QuickRow::SCREEN_GBC[0]),
            QuickRow::ScreenGb => Some(QuickRow::SCREEN_GB[0]),
            _ => None,
        }
    }

    pub fn shown(self, hidden: &[QuickRow]) -> Vec<QuickRow> {
        self.page()
            .iter()
            .copied()
            .filter(|r| !hidden.contains(r))
            .collect()
    }

    pub fn position(self, hidden: &[QuickRow]) -> usize {
        self.shown(hidden)
            .iter()
            .position(|r| *r == self)
            .unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            QuickRow::LocalUp => QuickRow::GameUp.label(),
            QuickRow::LocalDown => QuickRow::GameDown.label(),
            QuickRow::LocalLeft => QuickRow::GameLeft.label(),
            QuickRow::LocalRight => QuickRow::GameRight.label(),
            QuickRow::LocalA => QuickRow::GameA.label(),
            QuickRow::LocalB => QuickRow::GameB.label(),
            QuickRow::LocalSelect => QuickRow::GameSelect.label(),
            QuickRow::LocalStart => QuickRow::GameStart.label(),
            QuickRow::LocalL => QuickRow::GameL.label(),
            QuickRow::LocalR => QuickRow::GameR.label(),
            QuickRow::LocalTurboA => QuickRow::GameTurboA.label(),
            QuickRow::LocalTurboB => QuickRow::GameTurboB.label(),
            QuickRow::GameControls => "Game controls",
            QuickRow::LocalScope => "Apply to",
            QuickRow::LocalLayout => "Layout",
            QuickRow::LocalSwitch => "Switch Screens",
            QuickRow::LocalTouch => "Touch (Stylus)",
            QuickRow::LocalDrawing => "Skip Stylus Drawing",
            QuickRow::LocalStick => "Move with Stick",
            QuickRow::LocalRumble => "Rumble",
            QuickRow::RestoreLocalControls => "Restore controls",
            QuickRow::FastForward => "Fast Forward",
            QuickRow::FastForwardSound => "Fast Forward Sound",
            QuickRow::Screen => "Screen",
            QuickRow::Rumble => "Rumble",
            QuickRow::LeftStick => "Left Stick as D-Pad",
            QuickRow::ScreenGeneral => "General",
            QuickRow::Brightness | QuickRow::PlayBrightness => "Brightness",
            QuickRow::BlueLight | QuickRow::PlayBlueLight => "Blue Light",
            QuickRow::Saturation | QuickRow::PlaySaturation => "Saturation",
            QuickRow::Contrast | QuickRow::PlayContrast => "Contrast",
            QuickRow::DateTime => "Date & Time",
            QuickRow::About => "About",
            QuickRow::GbaShader => "Shader",
            QuickRow::GbShader => "Shader",
            QuickRow::GbcShader => "Shader",
            QuickRow::GbaColourCorrection => "Color Correction",
            QuickRow::GbColourCorrection => "Color Correction",
            QuickRow::GbcColourCorrection => "Color Correction",
            QuickRow::Game => "Gameplay",
            QuickRow::ResumeInsert => "Resume on Insert",
            QuickRow::ResumePowerOn => "Resume on Power On",
            QuickRow::Rewind => "Rewind",
            QuickRow::GbPalette => "Palette",
            QuickRow::Theme => "Theme",
            QuickRow::Wallpaper => "Wallpaper",
            QuickRow::Recents => "Recents",
            QuickRow::MysteryBox => "Mystery Box",
            QuickRow::ShelfMode => "Shelf Mode",
            QuickRow::SortBy => "Sort By",
            QuickRow::ShelfView => "Shelf View",
            QuickRow::ShowTitles => "Game Titles",
            QuickRow::YearReview => "Year Review",
            QuickRow::ShelfTv => "Idle TV",
            QuickRow::Accessibility => "Accessibility",
            QuickRow::Ambience => "Ambience",
            QuickRow::MenuColors => "Menu Colors",
            QuickRow::CartSounds => "Cartridge Sounds",
            QuickRow::ButtonSounds => "Button Sounds",
            QuickRow::ShelfMusic => "Shelf Music",
            QuickRow::SilentStart => "Silent Start",
            QuickRow::LargeText => "Larger Text",
            QuickRow::HighContrast => "High Contrast",
            QuickRow::ReducedMotion => "Reduced Motion",
            QuickRow::WallpaperTint => "Wallpaper Tint",
            QuickRow::Resume => "Resume",
            QuickRow::Disc => "Disc",
            QuickRow::PlayerOne => "Player 1",
            QuickRow::PhonePad => "Phone as Gamepad",
            QuickRow::UndoSave => "Undo Save",
            QuickRow::UndoLoad => "Undo Load",
            QuickRow::UndoReset => "Undo Reset",
            QuickRow::States => "States",
            QuickRow::Screenshots => "Screenshots",
            QuickRow::Guide | QuickRow::GameGuide => "Guide",
            QuickRow::Notes | QuickRow::GameNotes => "Notes",
            QuickRow::GameDescription | QuickRow::ShelfDescription => "Description",
            QuickRow::Booklet | QuickRow::GameBooklet => "Booklet",
            QuickRow::GameBox => "Box",
            QuickRow::GamePreview => "Preview",
            QuickRow::Finished => "Game Status",
            QuickRow::Cheats => "Cheats",
            QuickRow::Achievements => "Achievements",
            QuickRow::Settings => "Settings",
            QuickRow::Save => "Save",
            QuickRow::Load => "Load",
            QuickRow::More => "More",
            QuickRow::ExitGame => "Eject",
            QuickRow::Search => "Search",
            QuickRow::TurnOffMusic => "Turn Off Music",
            QuickRow::KeptCopies => "Kept Copies",
            QuickRow::CheckGames => "Check Games",
            QuickRow::General => "Shelf",
            QuickRow::System => "System",
            QuickRow::BatteryDisplay => "Battery Display",
            QuickRow::Language => "Language",
            QuickRow::BootScreen => "Boot Screen",
            QuickRow::SnesCore => "SNES Core",
            QuickRow::NeoGeoBios => "Neo Geo BIOS",
            QuickRow::NeoGeoRegion => "Neo Geo Region",
            QuickRow::GameLanguage => "Game Language",
            QuickRow::Preemptive => "Preemptive Frames",
            QuickRow::Ra => "RetroAchievements",
            QuickRow::RaAccount => "Account",
            QuickRow::RaSignIn => "Sign In",
            QuickRow::RaSignOut => "Sign Out",
            QuickRow::RaHardcore | QuickRow::GameHardcore => "Local Hardcore",
            QuickRow::RaHardcoreInfo => "Casual points only",
            QuickRow::LidOff => "Lid Power Off",
            QuickRow::KidMode => "Kid Mode",
            QuickRow::KidShelf => "Kid Shelf",
            QuickRow::KidGames => "Choose Games",
            QuickRow::FetchArt => "Fetch Missing Art",
            QuickRow::ReplaceArt => "Replace All Art",
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt => "Fetch Box Art",
            QuickRow::Network => "Tools",
            QuickRow::Wifi | QuickRow::WifiPower => "Wi-Fi",
            QuickRow::Networks => "Network",
            QuickRow::Headset => "Bluetooth Headset",
            QuickRow::CheckUpdates => "Check for Updates",
            QuickRow::TestVersions => "Test Versions",
            QuickRow::Server => "Gamebit",
            QuickRow::Nickname => "Nickname",
            QuickRow::Romm => "RomM",
            QuickRow::NasCopy => "NAS copy",
            QuickRow::Sync => "Sync",
            QuickRow::SyncPeers => "Linked Consoles",
            QuickRow::SyncNow => "Sync Now",
            QuickRow::SyncLink => "Link a Console",
            QuickRow::SyncJoin => "Enter a Code",
            QuickRow::SyncUnlink => "Unlink This Console",
            QuickRow::RommProtocol => "Protocol",
            QuickRow::RommServer | QuickRow::RommPairedServer => "Server",
            QuickRow::RommPort => "Port",
            QuickRow::RommSelfSigned => "Accept Self-Signed",
            QuickRow::RommPair => "Pair",
            QuickRow::RommStatus => "Status",
            QuickRow::RommDisconnect => "Disconnect",
            QuickRow::Controls => "Controls",
            QuickRow::ControlsShelf => "Shelf",
            QuickRow::ControlsCollections => "Collections",
            QuickRow::ControlsInGame => "In-Game",
            QuickRow::PlayControls => "Controls",
            QuickRow::Shortcuts => "Shortcuts",
            // Named as buttons: "Select" alone reads as the verb.
            QuickRow::GameSelect => "Select Button",
            QuickRow::GameStart => "Start Button",
            QuickRow::GameUp
            | QuickRow::GameDown
            | QuickRow::GameLeft
            | QuickRow::GameRight
            | QuickRow::GameA
            | QuickRow::GameB
            | QuickRow::GameL
            | QuickRow::GameR
            | QuickRow::GameTurboA
            | QuickRow::GameTurboB => self.game_button().map_or("", GameButton::label),
            QuickRow::ScSave
            | QuickRow::ScLoad
            | QuickRow::ScScreenshot
            | QuickRow::ScBrightUp
            | QuickRow::ScBrightDown
            | QuickRow::ScBlueDown
            | QuickRow::ScBlueUp
            | QuickRow::ScColour
            | QuickRow::ScPaletteBack
            | QuickRow::ScPaletteNext
            | QuickRow::ScShaderNext
            | QuickRow::ScShaderBack
            | QuickRow::ScFastForward
            | QuickRow::ScFastForwardToggle
            | QuickRow::ScRewind
            | QuickRow::ScReset
            | QuickRow::ScGuide => self.shortcut().map_or("", Shortcut::label),
            QuickRow::ShelfPrev
            | QuickRow::ShelfNext
            | QuickRow::ShelfFavorite
            | QuickRow::ShelfForget
            | QuickRow::CollPrev
            | QuickRow::CollNext => self.carousel_action().map_or("", CarouselAction::label),
            QuickRow::ShelfFinish => "Status (Hold X)",
            QuickRow::ChooseFrench => "Français",
            QuickRow::ChooseEnglish => "English",
            QuickRow::ScreenNes => "NES",
            QuickRow::ScreenSnes => "Super Nintendo",
            QuickRow::ScreenMd => "Mega Drive",
            QuickRow::ScreenSms => "Master System",
            QuickRow::ScreenGg => "Game Gear",
            QuickRow::ScreenPs1 => "PlayStation",
            QuickRow::ScreenDc => "Dreamcast",
            QuickRow::ScreenPsp => "PSP",
            QuickRow::ScreenNeoGeo => "Neo Geo",
            QuickRow::ScreenTic80 => "TIC-80",
            QuickRow::ConsoleShader => "Shader",
            QuickRow::ConsoleScale | QuickRow::LocalScale => "Scale",
            QuickRow::ScreenThisGame | QuickRow::PlayScreenThisGame => "This game's screen",
            QuickRow::GbaProfile
            | QuickRow::GbcProfile
            | QuickRow::GbProfile
            | QuickRow::ConsoleProfile => "Picture profile",
            QuickRow::GameProfile => "Game profile",
            QuickRow::GameTuned => "Tuned for this game",
            QuickRow::GameFilter => "Game filter",
            QuickRow::GameFraming => "Game framing",
            QuickRow::RestoreGameScreen => "Restore console settings",
            QuickRow::PlayScreen => "Screen",
            QuickRow::PlayGameplay => "Gameplay",
            QuickRow::Shader => "Shader",
            QuickRow::ColourCorrection => "Color Correction",
            QuickRow::Palette => "Palette",
            QuickRow::ScreenGba => "Game Boy Advance",
            QuickRow::ScreenGbc => "Game Boy Color",
            QuickRow::ScreenGb => "Game Boy",
            QuickRow::GbBezel => "Bezel",
            QuickRow::GbcBezel => "Bezel",
            QuickRow::GbaScale | QuickRow::GbScale | QuickRow::GbcScale | QuickRow::Scale => {
                "Scale"
            }
            QuickRow::GbStretch | QuickRow::GbcStretch | QuickRow::Stretch => "Stretch",
            QuickRow::GbaBlending
            | QuickRow::GbcBlending
            | QuickRow::GbBlending
            | QuickRow::Blending => "Frame Blending",
            QuickRow::GbaBezel => "Bezel",
            QuickRow::Bezel => "Bezel",
            QuickRow::GbaOverlay
            | QuickRow::GbOverlay
            | QuickRow::GbcOverlay
            | QuickRow::Overlay => "Overlay",
        }
    }

    /// The in-game rows that do their thing at once and open nothing.
    pub fn acts(self) -> bool {
        matches!(
            self,
            QuickRow::Resume
                | QuickRow::Save
                | QuickRow::Load
                | QuickRow::ExitGame
                | QuickRow::UndoSave
                | QuickRow::UndoLoad
                | QuickRow::UndoReset
        )
    }

    pub fn opens(self) -> bool {
        #[cfg(feature = "nds")]
        if self == QuickRow::FetchBoxArt {
            return true;
        }
        matches!(
            self,
            QuickRow::DateTime
                | QuickRow::FetchArt
                | QuickRow::ReplaceArt
                | QuickRow::About
                | QuickRow::Screen
                | QuickRow::Game
                | QuickRow::Resume
                | QuickRow::Save
                | QuickRow::Load
                | QuickRow::More
                | QuickRow::GameControls
                | QuickRow::RestoreLocalControls
                | QuickRow::UndoSave
                | QuickRow::UndoLoad
                | QuickRow::UndoReset
                | QuickRow::States
                | QuickRow::Screenshots
                | QuickRow::Guide
                | QuickRow::Notes
                | QuickRow::GameNotes
                | QuickRow::GameDescription
                | QuickRow::PhonePad
                | QuickRow::Headset
                | QuickRow::ShelfDescription
                | QuickRow::Booklet
                | QuickRow::GameBooklet
                | QuickRow::GameGuide
                | QuickRow::GameBox
                | QuickRow::GamePreview
                | QuickRow::Cheats
                | QuickRow::Achievements
                | QuickRow::Finished
                | QuickRow::Settings
                | QuickRow::ExitGame
                | QuickRow::PlayScreen
                | QuickRow::ScreenThisGame
                | QuickRow::PlayScreenThisGame
                | QuickRow::RestoreGameScreen
                | QuickRow::PlayGameplay
                | QuickRow::Search
                | QuickRow::TurnOffMusic
                | QuickRow::KeptCopies
                | QuickRow::CheckGames
                | QuickRow::MysteryBox
                | QuickRow::KidGames
                | QuickRow::General
                | QuickRow::Accessibility
                | QuickRow::Ambience
                | QuickRow::System
                | QuickRow::Controls
                | QuickRow::ControlsShelf
                | QuickRow::ControlsCollections
                | QuickRow::ControlsInGame
                | QuickRow::PlayControls
                | QuickRow::Shortcuts
                | QuickRow::ScreenGba
                | QuickRow::ScreenGbc
                | QuickRow::ScreenGb
                | QuickRow::ScreenGeneral
                | QuickRow::Network
                | QuickRow::Wifi
                | QuickRow::Networks
                | QuickRow::CheckUpdates
                | QuickRow::Server
                | QuickRow::Romm
                | QuickRow::NasCopy
                | QuickRow::Nickname
                | QuickRow::RommServer
                | QuickRow::RommPort
                | QuickRow::RommPair
                | QuickRow::RommDisconnect
                | QuickRow::Ra
                | QuickRow::RaSignIn
                | QuickRow::RaSignOut
                | QuickRow::Sync
                | QuickRow::SyncNow
                | QuickRow::SyncLink
                | QuickRow::SyncJoin
                | QuickRow::SyncUnlink
                | QuickRow::ChooseFrench
                | QuickRow::ChooseEnglish
                | QuickRow::ScreenNes
                | QuickRow::ScreenSnes
                | QuickRow::ScreenMd
                | QuickRow::ScreenSms
                | QuickRow::ScreenGg
                | QuickRow::ScreenPs1
                | QuickRow::ScreenDc
                | QuickRow::ScreenPsp
                | QuickRow::ScreenNeoGeo
                | QuickRow::ScreenTic80
        )
    }

    pub fn game_button(self) -> Option<GameButton> {
        Some(match self {
            QuickRow::GameUp => GameButton::Up,
            QuickRow::GameDown => GameButton::Down,
            QuickRow::GameLeft => GameButton::Left,
            QuickRow::GameRight => GameButton::Right,
            QuickRow::GameA => GameButton::A,
            QuickRow::GameB => GameButton::B,
            QuickRow::GameSelect => GameButton::Select,
            QuickRow::GameStart => GameButton::Start,
            QuickRow::GameL => GameButton::L,
            QuickRow::GameR => GameButton::R,
            QuickRow::GameTurboA => GameButton::TurboA,
            QuickRow::GameTurboB => GameButton::TurboB,
            _ => return None,
        })
    }

    pub fn shortcut(self) -> Option<Shortcut> {
        Some(match self {
            QuickRow::ScSave => Shortcut::SaveState,
            QuickRow::ScLoad => Shortcut::LoadState,
            QuickRow::ScScreenshot => Shortcut::Screenshot,
            QuickRow::ScBrightUp => Shortcut::BrightnessUp,
            QuickRow::ScBrightDown => Shortcut::BrightnessDown,
            QuickRow::ScBlueDown => Shortcut::BlueLightDown,
            QuickRow::ScBlueUp => Shortcut::BlueLightUp,
            QuickRow::ScColour => Shortcut::ColorCorrection,
            QuickRow::ScPaletteBack => Shortcut::PaletteBack,
            QuickRow::ScPaletteNext => Shortcut::PaletteNext,
            QuickRow::ScShaderNext => Shortcut::ShaderNext,
            QuickRow::ScShaderBack => Shortcut::ShaderBack,
            QuickRow::ScFastForward => Shortcut::FastForward,
            QuickRow::ScFastForwardToggle => Shortcut::FastForwardToggle,
            QuickRow::ScRewind => Shortcut::Rewind,
            QuickRow::ScReset => Shortcut::Reset,
            QuickRow::ScGuide => Shortcut::Guide,
            _ => return None,
        })
    }

    pub fn carousel_action(self) -> Option<CarouselAction> {
        Some(match self {
            QuickRow::ShelfPrev => CarouselAction::PreviousShelf,
            QuickRow::ShelfNext => CarouselAction::NextShelf,
            QuickRow::ShelfFavorite => CarouselAction::Favorite,
            QuickRow::ShelfForget => CarouselAction::ForgetRecent,
            QuickRow::CollPrev => CarouselAction::PreviousCollection,
            QuickRow::CollNext => CarouselAction::NextCollection,
            _ => return None,
        })
    }

    pub fn binds(self) -> bool {
        self.game_button().is_some()
            || self.local_binds()
            || self.shortcut().is_some()
            || self.carousel_action().is_some()
    }

    pub fn up(self, hidden: &[QuickRow]) -> QuickRow {
        let rows = self.shown(hidden);
        rows[(self.position(hidden) + rows.len() - 1) % rows.len()]
    }

    pub fn down(self, hidden: &[QuickRow]) -> QuickRow {
        let rows = self.shown(hidden);
        rows[(self.position(hidden) + 1) % rows.len()]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickValue {
    Speed1_5,
    Speed2,
    Speed3,
    Speed4,
    Speed6,
    On,
    Off,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
    Shimmerless,
    Dark,
    Light,
    Show,
    Hide,
    Low,
    Medium,
    High,
    Min1,
    Min3,
    Min5,
    Min10,
    Min15,
    Min30,
    Level0,
    Level1,
    Level2,
    Level3,
    Level4,
    Level5,
    Level6,
    Level7,
    Level8,
    Level9,
    Level10,
    Level11,
    Level12,
    Level13,
    Level14,
    Level15,
    SpFrame,
    Integer,
    Fit,
    Classic,
    FullScreen,
    Mix,
    Ghosting,
    Https,
    Http,
    All,
    Collections,
    OneShelf,
    Shelves,
    Both,
    Icon,
    Percentage,
    Crisp,
    Sharp,
    Smooth,
    Scanlines,
    Crt,
    Lcd1x,
    Lcd1xPsp,
    OldTvLow,
    OldTvMedium,
    OldTvHigh,
    ClearPixelsLow,
    ClearPixelsMedium,
    ClearPixelsHigh,
    ProfileHandheld,
    ProfileLivingRoom,
    ProfileVivid,
    ProfileEvening,
    French,
    English,
    German,
    Spanish,
    Italian,
    LikeFloppy,
    Snes9x2005,
    Snes9x,
    Auto,
    Aes,
    Mvs,
    UniBios,
    Europe,
    Usa,
    Japan,
    Name,
    LastPlayed,
    PlayTime,
    RecentlyAdded,
    Cartridges,
    List,
    NoStatus,
    ToTry,
    Playing,
    OnHold,
    Finished,
    Original,
    Ocean,
    Forest,
    Ember,
    Plum,
    ControlGame,
    ControlConsole,
    TopScreen,
    BottomScreen,
    BothScreens,
    Controller,
    NoMusic,
}

impl QuickValue {
    pub const ALL: [QuickValue; 112] = [
        QuickValue::Speed1_5,
        QuickValue::Speed2,
        QuickValue::Speed3,
        QuickValue::Speed4,
        QuickValue::Speed6,
        QuickValue::On,
        QuickValue::Off,
        QuickValue::Lcd3x,
        QuickValue::Grid,
        QuickValue::Dot,
        QuickValue::Simpletex,
        QuickValue::Shimmerless,
        QuickValue::Dark,
        QuickValue::Light,
        QuickValue::Show,
        QuickValue::Hide,
        QuickValue::Low,
        QuickValue::Medium,
        QuickValue::High,
        QuickValue::Min1,
        QuickValue::Min3,
        QuickValue::Min5,
        QuickValue::Min10,
        QuickValue::Min15,
        QuickValue::Min30,
        QuickValue::Level0,
        QuickValue::Level1,
        QuickValue::Level2,
        QuickValue::Level3,
        QuickValue::Level4,
        QuickValue::Level5,
        QuickValue::Level6,
        QuickValue::Level7,
        QuickValue::Level8,
        QuickValue::Level9,
        QuickValue::Level10,
        QuickValue::Level11,
        QuickValue::Level12,
        QuickValue::Level13,
        QuickValue::Level14,
        QuickValue::Level15,
        QuickValue::SpFrame,
        QuickValue::Integer,
        QuickValue::Fit,
        QuickValue::Classic,
        QuickValue::FullScreen,
        QuickValue::Mix,
        QuickValue::Ghosting,
        QuickValue::Https,
        QuickValue::Http,
        QuickValue::All,
        QuickValue::Collections,
        QuickValue::OneShelf,
        QuickValue::Shelves,
        QuickValue::Both,
        QuickValue::Icon,
        QuickValue::Percentage,
        QuickValue::Crisp,
        QuickValue::Sharp,
        QuickValue::Smooth,
        QuickValue::Scanlines,
        QuickValue::Crt,
        QuickValue::Lcd1x,
        QuickValue::Lcd1xPsp,
        QuickValue::OldTvLow,
        QuickValue::OldTvMedium,
        QuickValue::OldTvHigh,
        QuickValue::ClearPixelsLow,
        QuickValue::ClearPixelsMedium,
        QuickValue::ClearPixelsHigh,
        QuickValue::ProfileHandheld,
        QuickValue::ProfileLivingRoom,
        QuickValue::ProfileVivid,
        QuickValue::ProfileEvening,
        QuickValue::French,
        QuickValue::English,
        QuickValue::German,
        QuickValue::Spanish,
        QuickValue::Italian,
        QuickValue::LikeFloppy,
        QuickValue::Snes9x2005,
        QuickValue::Snes9x,
        QuickValue::Auto,
        QuickValue::Aes,
        QuickValue::Mvs,
        QuickValue::UniBios,
        QuickValue::Europe,
        QuickValue::Usa,
        QuickValue::Japan,
        QuickValue::Name,
        QuickValue::LastPlayed,
        QuickValue::PlayTime,
        QuickValue::RecentlyAdded,
        QuickValue::Cartridges,
        QuickValue::List,
        QuickValue::NoStatus,
        QuickValue::ToTry,
        QuickValue::Playing,
        QuickValue::OnHold,
        QuickValue::Finished,
        QuickValue::Original,
        QuickValue::Ocean,
        QuickValue::Forest,
        QuickValue::Ember,
        QuickValue::Plum,
        QuickValue::ControlGame,
        QuickValue::ControlConsole,
        QuickValue::TopScreen,
        QuickValue::BottomScreen,
        QuickValue::BothScreens,
        QuickValue::Controller,
        QuickValue::NoMusic,
    ];

    pub const LEVELS: [QuickValue; 16] = [
        QuickValue::Level0,
        QuickValue::Level1,
        QuickValue::Level2,
        QuickValue::Level3,
        QuickValue::Level4,
        QuickValue::Level5,
        QuickValue::Level6,
        QuickValue::Level7,
        QuickValue::Level8,
        QuickValue::Level9,
        QuickValue::Level10,
        QuickValue::Level11,
        QuickValue::Level12,
        QuickValue::Level13,
        QuickValue::Level14,
        QuickValue::Level15,
    ];

    pub const LID_OFF: [QuickValue; 6] = [
        QuickValue::Min1,
        QuickValue::Min3,
        QuickValue::Min5,
        QuickValue::Min10,
        QuickValue::Min15,
        QuickValue::Min30,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            QuickValue::Speed1_5 => "1.5×",
            QuickValue::Speed2 => "2×",
            QuickValue::Speed3 => "3×",
            QuickValue::Speed4 => "4×",
            QuickValue::Speed6 => "6×",
            QuickValue::On => "On",
            QuickValue::Off => "Off",
            QuickValue::Lcd3x => "LCD",
            QuickValue::Grid => "Grid",
            QuickValue::Dot => "Dot",
            QuickValue::Simpletex => "Simpletex",
            QuickValue::Shimmerless => "Shimmerless",
            QuickValue::Crisp => "Crisp",
            QuickValue::Sharp => "Sharp",
            QuickValue::Smooth => "Smooth",
            QuickValue::Scanlines => "Scanlines",
            QuickValue::Crt => "CRT",
            QuickValue::Lcd1x => "LCD 1x",
            QuickValue::Lcd1xPsp => "LCD PSP",
            QuickValue::OldTvLow => "Old TV 1",
            QuickValue::OldTvMedium => "Old TV 2",
            QuickValue::OldTvHigh => "Old TV 3",
            QuickValue::ClearPixelsLow => "Clear pixels 1",
            QuickValue::ClearPixelsMedium => "Clear pixels 2",
            QuickValue::ClearPixelsHigh => "Clear pixels 3",
            QuickValue::ProfileHandheld => "Handheld",
            QuickValue::ProfileLivingRoom => "Living room",
            QuickValue::ProfileVivid => "Vivid",
            QuickValue::ProfileEvening => "Evening",
            QuickValue::French => "Français",
            QuickValue::English => "English",
            QuickValue::German => "Deutsch",
            QuickValue::Spanish => "Español",
            QuickValue::Italian => "Italiano",
            QuickValue::LikeFloppy => "Same as Floppy",
            QuickValue::Snes9x2005 => "Snes9x 2005",
            QuickValue::Snes9x => "Snes9x",
            QuickValue::Auto => "Auto",
            QuickValue::Aes => "AES",
            QuickValue::Mvs => "MVS",
            QuickValue::UniBios => "Universe BIOS",
            QuickValue::Europe => "Europe",
            QuickValue::Usa => "USA",
            QuickValue::Japan => "Japan",
            QuickValue::Name => "Name",
            QuickValue::LastPlayed => "Last Played",
            QuickValue::PlayTime => "Play Time",
            QuickValue::RecentlyAdded => "Recently Added",
            QuickValue::Cartridges => "Cartridges",
            QuickValue::List => "List",
            QuickValue::NoStatus => "None",
            QuickValue::ToTry => "To Try",
            QuickValue::Playing => "Playing",
            QuickValue::OnHold => "On Hold",
            QuickValue::Finished => "Finished",
            QuickValue::Original => "Original",
            QuickValue::Ocean => "Ocean",
            QuickValue::Forest => "Forest",
            QuickValue::Ember => "Ember",
            QuickValue::Plum => "Plum",
            QuickValue::ControlGame => "This game",
            QuickValue::ControlConsole => "This console",
            QuickValue::TopScreen => "Top Screen",
            QuickValue::BottomScreen => "Bottom Screen",
            QuickValue::BothScreens => "Both (70%)",
            QuickValue::Controller => "Controller",
            QuickValue::NoMusic => "No Music",
            QuickValue::Dark => "Dark",
            QuickValue::Light => "Light",
            QuickValue::Show => "Show",
            QuickValue::Hide => "Hide",
            QuickValue::All => "All",
            QuickValue::Collections => "Collections",
            QuickValue::OneShelf => "One Shelf",
            QuickValue::Shelves => "Shelves",
            QuickValue::Both => "Both",
            QuickValue::Icon => "Icon",
            QuickValue::Percentage => "Percentage",
            QuickValue::Low => "25%",
            QuickValue::Medium => "45%",
            QuickValue::High => "65%",
            QuickValue::Min1 => "1 min",
            QuickValue::Min3 => "3 min",
            QuickValue::Min5 => "5 min",
            QuickValue::Min10 => "10 min",
            QuickValue::Min15 => "15 min",
            QuickValue::Min30 => "30 min",
            QuickValue::Level0 => "0",
            QuickValue::Level1 => "1",
            QuickValue::Level2 => "2",
            QuickValue::Level3 => "3",
            QuickValue::Level4 => "4",
            QuickValue::Level5 => "5",
            QuickValue::Level6 => "6",
            QuickValue::Level7 => "7",
            QuickValue::Level8 => "8",
            QuickValue::Level9 => "9",
            QuickValue::Level10 => "10",
            QuickValue::Level11 => "11",
            QuickValue::Level12 => "12",
            QuickValue::Level13 => "13",
            QuickValue::Level14 => "14",
            QuickValue::Level15 => "15",
            QuickValue::SpFrame => "SP Screen",
            QuickValue::Integer => "Integer",
            QuickValue::Fit => "Fit",
            QuickValue::Classic => "Classic",
            QuickValue::FullScreen => "Full Screen",
            QuickValue::Mix => "Mix",
            QuickValue::Ghosting => "Ghosting",
            QuickValue::Https => "HTTPS",
            QuickValue::Http => "HTTP",
        }
    }

    pub fn level(n: u8) -> QuickValue {
        QuickValue::LEVELS[usize::from(n).min(QuickValue::LEVELS.len() - 1)]
    }

    pub fn speed(quarters: u8) -> Option<QuickValue> {
        match quarters {
            0 => Some(QuickValue::Off),
            6 => Some(QuickValue::Speed1_5),
            8 => Some(QuickValue::Speed2),
            12 => Some(QuickValue::Speed3),
            16 => Some(QuickValue::Speed4),
            24 => Some(QuickValue::Speed6),
            _ => None,
        }
    }

    pub fn colors(colors: MenuColors) -> QuickValue {
        match colors {
            MenuColors::Original => QuickValue::Original,
            MenuColors::Ocean => QuickValue::Ocean,
            MenuColors::Forest => QuickValue::Forest,
            MenuColors::Ember => QuickValue::Ember,
            MenuColors::Plum => QuickValue::Plum,
        }
    }

    /// The menu colours it names, for its word to be written in them.
    fn names_colors(self) -> Option<MenuColors> {
        MenuColors::ALL.into_iter().find(|c| QuickValue::colors(*c) == self)
    }

    pub fn minutes(self) -> Option<u8> {
        Some(match self {
            QuickValue::Min1 => 1,
            QuickValue::Min3 => 3,
            QuickValue::Min5 => 5,
            QuickValue::Min10 => 10,
            QuickValue::Min15 => 15,
            QuickValue::Min30 => 30,
            _ => return None,
        })
    }

    pub fn flag(on: bool) -> QuickValue {
        if on {
            QuickValue::On
        } else {
            QuickValue::Off
        }
    }
}

pub const QUICK_PITCH: f32 = 52.0;
pub const QUICK_EDGE: f32 = 32.0;
pub const QUICK_LABEL_X: f32 = 53.0;
pub const QUICK_VALUE_GAP: f32 = 24.0;
/// The least a row's name keeps beside a long value.
const LABEL_MIN_W: f32 = 64.0;
pub(crate) const POINTER_GAP: f32 = 17.0;
pub(crate) const POINTER_BLEED: u32 = 4;
const GAME_SCRIM: f32 = 0.8;
pub(crate) const TYPE_DROP: f32 = 4.0;
pub(crate) const LEGEND_Y: f32 = 427.0;
pub(crate) const DIM_INK: [u8; 3] = [0x9a, 0x9a, 0xa4];

/// The ink of a row: [`plain_row_ink`], and for the chosen one the menu colours' when they are
/// not the original ones.
pub(crate) fn row_ink(lit: bool) -> [u8; 3] {
    match lit {
        true => tone::lit_ink(tone::current()),
        false => DIM_INK,
    }
}

/// Grey, and for the chosen row the finished check's gold.
pub(crate) fn plain_row_ink(lit: bool) -> [u8; 3] {
    match lit {
        true => CHECK_INK,
        false => DIM_INK,
    }
}
const DESCRIPTION_PX: f32 = 16.0;
const DESCRIPTION_GAP: f32 = 8.0;
const PANEL_GAP: f32 = 12.0;
const WARNING_PX: f32 = 22.0;
const WARNING_GAP: u32 = 10;

/// A value in pixel mode: T2 x2, 16 px capitals, against the labels' T3 x2 (20 px).
pub(crate) const PIXEL_VALUE: lettering::Size = lettering::Size::T2X2;

/// A value's one line, in T2 x2.
fn value_layout(_font: &fontdue::Font, s: &str, verbatim: bool) -> text::Layout {
    let max_w = OUT_W as f32;
    match verbatim {
        false => pixel_value_layout(&crate::i18n::tr(s)),
        true => lettering::fit_verbatim_at(s, max_w, PIXEL_VALUE),
    }
}

fn pixel_value_layout(s: &str) -> text::Layout {
    // Reserve room for a readable label on the narrowest supported screen. Ordinary menu
    // values and bindings fit. Player-supplied filenames and names can require shortening.
    // The face is drawn before the screen is known, so a 720 px screen keeps the same bound.
    const VALUE_MAX_WIDTH: f32 = 640.0 - QUICK_EDGE - QUICK_LABEL_X - QUICK_VALUE_GAP - LABEL_MIN_W;
    lettering::fit_ellipsized(s, VALUE_MAX_WIDTH, PIXEL_VALUE)
}

pub fn quick_label_face(row: QuickRow, lit: bool) -> UndoFace {
    let Some(font) = text::label_font() else {
        return quick_text_face("", MENU_INK);
    };
    quick_layout_face(font, &label_layout(font, row), row_ink(lit))
}

/// A page label on its one line. One too long for the narrowest screen's margins is lettered
/// smaller rather than cut.
pub(crate) fn label_layout(font: &fontdue::Font, row: QuickRow) -> text::Layout {
    const LABEL_MAX_WIDTH: f32 = 640.0 - QUICK_LABEL_X - QUICK_EDGE;
    lettering::fit(font, row.label(), LABEL_MAX_WIDTH, 1, MENU_PX, MENU_MIN_PX)
}

/// The name column of a list whose other column uses `quick_value_face`.
pub fn quick_list_label_face(label: &str, lit: bool) -> UndoFace {
    let Some(font) = text::label_font() else {
        return quick_text_face("", MENU_INK);
    };
    quick_layout_face(font, &list_label_layout(label), row_ink(lit))
}

/// Where [`quick_list_label_face`]'s name may be cut short.
pub fn quick_list_label_cuts(label: &str) -> LabelCuts {
    LabelCuts::of(&list_label_layout(label))
}

fn list_label_layout(label: &str) -> text::Layout {
    // The full label scrolls in the selected row. Bound the texture size even for labels
    // supplied by a cheat file or an external achievements service.
    lettering::fit_ellipsized(
        &crate::i18n::tr(label), OUT_W as f32 * 4.0, lettering::Size::T3X2,
    )
}

/// Where [`quick_label_face`]'s label may be cut short beside a long value.
pub fn quick_label_cuts(row: QuickRow) -> LabelCuts {
    text::label_font().map_or_else(LabelCuts::default, |font| {
        LabelCuts::of(&label_layout(font, row))
    })
}

/// Where [`quick_value_face`]'s words may be cut short.
pub fn quick_value_cuts(text: &str) -> LabelCuts {
    text::label_font().map_or_else(LabelCuts::default, |font| {
        LabelCuts::of(&value_layout(font, text, false))
    })
}

/// Where [`quick_name_face`]'s name may be cut short.
pub fn quick_name_cuts(name: &str) -> LabelCuts {
    text::label_font().map_or_else(LabelCuts::default, |font| {
        LabelCuts::of(&value_layout(font, name, true))
    })
}

fn cap_centre(_label: &fontdue::Font, h: u32, size: lettering::Size) -> f32 {
    lettering::cap_centre(size, h)
}

/// The pointer beside a row of the menus.
pub fn quick_pointer_face() -> UndoFace {
    lettering::pointer(lettering::size_for(MENU_PX), MENU_H, POINTER_BLEED)
}

/// The pointer beside a list whose names are drawn at a value's size: the networks and the
/// collections.
pub fn quick_name_pointer_face() -> UndoFace {
    lettering::pointer(PIXEL_VALUE, MENU_H, POINTER_BLEED)
}

pub fn quick_value_face(text: &str, lit: bool) -> UndoFace {
    quick_value_face_ink(text, row_ink(lit))
}

/// [`quick_value_face`] of one of the menu's own values. The name of menu colours, chosen, wears
/// them: the ground changes at once, and the other rows only when slot starts again.
pub fn quick_choice_face(value: QuickValue, lit: bool) -> UndoFace {
    match value.names_colors().filter(|_| lit) {
        Some(colors) => quick_value_face_ink(value.text(), tone::lit_ink(colors)),
        None => quick_value_face(value.text(), lit),
    }
}

/// A value the player typed (an account's name): drawn as it is, never translated.
pub fn quick_name_face(name: &str, lit: bool) -> UndoFace {
    quick_name_face_at(name, MENU_PX, row_ink(lit))
}

/// [`quick_name_face`] in another size and ink. The pixel style has the one size.
pub(crate) fn quick_name_face_at(name: &str, _px: f32, colour: [u8; 3]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return quick_text_face("", MENU_INK);
    };
    let layout = value_layout(font, name, true);
    quick_layout_face(font, &layout, colour)
}

pub(crate) const FAINT_INK: [u8; 3] = [0x6c, 0x6c, 0x76];

/// A value still to be set. The pixel style draws it like any other: the fainter grey is lost on
/// the ground, and the chosen row is gold from end to end.
pub fn quick_placeholder_face(text: &str, lit: bool) -> UndoFace {
    quick_value_face(text, lit)
}

pub fn quick_warning_value_face(text: &str, lit: bool) -> UndoFace {
    let words = quick_value_face(text, lit);
    let (Some((cov, iw, ih)), Some(label)) = (
        crate::icon::icon_coverage(Icon::Alert, WARNING_PX),
        text::label_font(),
    ) else {
        return words;
    };
    let (w, h) = (iw + WARNING_GAP + words.w, words.h);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let top = (cap_centre(label, h, PIXEL_VALUE) - ih as f32 / 2.0)
        .round()
        .max(0.0) as u32;
    blit(
        &mut rgba,
        w,
        &words.rgba,
        words.w,
        words.h,
        iw + WARNING_GAP,
        0,
    );
    let warning = gold_ink(WARNING_INK);
    for gy in 0..ih.min(h.saturating_sub(top)) {
        for gx in 0..iw {
            let a = cov[(gy * iw + gx) as usize];
            if a == 0 {
                continue;
            }
            let at = (((top + gy) * w + MENU_PAD + gx) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&[warning[0], warning[1], warning[2], a]);
        }
    }
    UndoFace { rgba, w, h }
}

pub(crate) fn quick_text_face(label: &str, colour: [u8; 3]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    quick_layout_face(font, &text_layout(font, label), colour)
}

fn text_layout(font: &fontdue::Font, label: &str) -> text::Layout {
    lettering::fit(font, label, OUT_W as f32, 1, MENU_PX, MENU_PX)
}

fn quick_value_face_ink(label: &str, colour: [u8; 3]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = value_layout(font, label, false);
    quick_layout_face(font, &layout, colour)
}

pub(crate) fn quick_layout_face(font: &fontdue::Font, layout: &text::Layout, colour: [u8; 3]) -> UndoFace {
    let set = layout
        .lines
        .iter()
        .map(|l| lettering::width(font, layout, l))
        .fold(0.0, f32::max);
    let w = set.ceil() as u32 + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    text::draw_centred(&mut rgba, w, MENU_H, layout, colour);
    UndoFace { rgba, w, h: MENU_H }
}

pub fn quick_legend_faces(ink: [u8; 3]) -> [UndoFace; 8] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::B), "Back", hint, true),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Change",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "Open", hint, false),
        with_hint(button_face(ButtonLegend::B), "Resume", hint, true),
        with_hint(button_face(ButtonLegend::X), "Restart", hint, false),
        with_hint(button_face(ButtonLegend::A), "Set", hint, false),
        with_hint(button_face(ButtonLegend::X), "Clear", hint, false),
        with_hint(button_face(ButtonLegend::Y), reset_word(), hint, true),
    ]
}

pub fn capture_cancel_legend(ink: [u8; 3]) -> UndoFace {
    with_hint(button_face(ButtonLegend::Menu), "Cancel", Some(ink), true)
}

/// The way out of a screen that has a second legend on its left: Retour leaves no room for one.
pub fn leave_word() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::En => "Back",
        crate::i18n::Lang::Fr => "End",
    }
}

/// Puts back what the console came with, beside another legend. The French of Reset is too long.
pub fn reset_word() -> &'static str {
    match crate::i18n::lang() {
        crate::i18n::Lang::En => "Reset",
        crate::i18n::Lang::Fr => "Restore",
    }
}

/// Picking games on the shelf: leave, check, uncheck, Visible. Then Visibility's own: hide, show,
/// shelf. All it does is done at once: leaving cancels nothing.
pub fn picking_legend_faces(ink: [u8; 3]) -> [UndoFace; 7] {
    let hint = Some(ink);
    let [check, uncheck, show] = match crate::i18n::lang() {
        crate::i18n::Lang::En => ["Pick", "Drop", "Show"],
        crate::i18n::Lang::Fr => ["Check", "Uncheck", "Reveal"],
    };
    [
        with_hint(button_face(ButtonLegend::B), leave_word(), hint, true),
        with_hint(button_face(ButtonLegend::A), check, hint, true),
        with_hint(button_face(ButtonLegend::A), uncheck, hint, true),
        with_hint(button_face(ButtonLegend::Select), "Visible", hint, false),
        with_hint(button_face(ButtonLegend::X), "Hide", hint, false),
        with_hint(button_face(ButtonLegend::Y), show, hint, false),
        with_hint(button_face(ButtonLegend::Start), "Shelf", hint, false),
    ]
}

pub fn quick_description_face(lines: &[&str]) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let line_h = (DESCRIPTION_PX * 1.4).ceil() as u32;
    let faces: Vec<(Vec<u8>, u32)> = lines
        .iter()
        .map(|line| {
            let layout =
                lettering::fit(font, line, OUT_W as f32, 1, DESCRIPTION_PX, DESCRIPTION_PX);
            let w = lettering::width(font, &layout, &layout.lines[0]).ceil() as u32 + 2;
            let mut rgba = vec![0u8; (w * line_h * 4) as usize];
            text::draw_centred(&mut rgba, w, line_h, &layout, DIM_INK);
            (rgba, w)
        })
        .collect();
    let w = faces.iter().map(|(_, w)| *w).max().unwrap_or(0);
    let h = line_h * faces.len() as u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, (face, fw)) in faces.iter().enumerate() {
        crate::plate::blit(
            &mut rgba,
            w,
            face,
            *fw,
            line_h,
            (w - fw) / 2,
            i as u32 * line_h,
        );
    }
    UndoFace { rgba, w, h }
}

/// Cancel, the pad that changes the core, OK.
pub fn core_button_legends(ink: [u8; 3]) -> Vec<UndoFace> {
    let hint = Some(ink);
    vec![
        with_hint(button_face(ButtonLegend::B), "Cancel", hint, true),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Core",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "OK", hint, false),
    ]
}

/// Cancel, Mode, Swap, Link, OK, Back, Unlink.
pub fn link_button_legends(ink: [u8; 3]) -> Vec<UndoFace> {
    let hint = Some(ink);
    vec![
        with_hint(button_face(ButtonLegend::B), "Cancel", hint, true),
        with_hint(button_face(ButtonLegend::Select), "Mode", hint, false),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Swap",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "Link", hint, false),
        with_hint(button_face(ButtonLegend::A), "OK", hint, false),
        with_hint(button_face(ButtonLegend::B), "Back", hint, true),
        with_hint(button_face(ButtonLegend::A), "Unlink", hint, false),
    ]
}

/// OK (a part set, a city chosen), the pad that turns a part, Page, Change, and B that ends the
/// first setting of the clock.
pub fn clock_legend_faces(ink: [u8; 3]) -> [UndoFace; 5] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::A), "OK", hint, false),
        with_hint(up_down_pair(), "+/-", hint, false),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Page",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "Change", hint, false),
        with_hint(button_face(ButtonLegend::B), "Done", hint, true),
    ]
}

pub fn repair_legends(ink: [u8; 3]) -> [UndoFace; 2] {
    prompt_legends(ink, "Not now", "Repair")
}

pub fn update_legends(ink: [u8; 3]) -> [UndoFace; 3] {
    let [cancel, install] = prompt_legends(ink, "Cancel", "Install");
    [
        cancel,
        install,
        with_hint(button_face(ButtonLegend::B), "Back", Some(ink), true),
    ]
}

pub fn delete_legends(ink: [u8; 3]) -> [UndoFace; 2] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::B), "Keep", hint, true),
        with_hint(button_face(ButtonLegend::X), "Delete", hint, false),
    ]
}

/// Cancel, the pad that picks between the two kinds of art, and A that starts the fetch. The pad
/// has no word: it stands between the two names it picks from.
pub fn fetch_choice_legends(ink: [u8; 3]) -> [UndoFace; 3] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::B), "Cancel", hint, true),
        button_pair(ButtonLegend::Left, ButtonLegend::Right),
        with_hint(button_face(ButtonLegend::A), "Start", hint, false),
    ]
}

pub fn fetch_legends(ink: [u8; 3]) -> UndoFace {
    with_hint(button_face(ButtonLegend::B), "Stop", Some(ink), true)
}

fn small_button(which: ButtonLegend) -> UndoFace {
    let (src, w, h) = button_legend(which);
    // The V3 glyph keeps its whole two-pixel grid: cropped to its ink, never resampled.
    let rows = alpha_rows(src, w).unwrap_or(0..h);
    let stride = (w * 4) as usize;
    UndoFace {
        rgba: src[rows.start as usize * stride..rows.end as usize * stride].to_vec(),
        w,
        h: rows.end - rows.start,
    }
}

pub fn print_stop_legend(ink: [u8; 3]) -> UndoFace {
    with_hint(small_button(ButtonLegend::B), "Stop", Some(ink), true)
}

pub fn small_prompt_legends(ink: [u8; 3], no: &str, yes: &str) -> [UndoFace; 2] {
    [
        with_hint(small_button(ButtonLegend::B), no, Some(ink), true),
        with_hint(small_button(ButtonLegend::A), yes, Some(ink), true),
    ]
}

pub fn fetch_skip_legend(ink: [u8; 3]) -> UndoFace {
    with_hint(button_face(ButtonLegend::X), "Skip", Some(ink), false)
}

/// The row a footer button's ink is centred on, in a face [`SLOT_H`] tall.
pub const LEGEND_INK_MID: f32 = 29.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioGlyph {
    A,
    B,
    X,
    Y,
    LeftRight,
}

pub fn studio_legend(
    glyph: StudioGlyph,
    word: &str,
    ink: [u8; 3],
    hint_on_right: bool,
) -> UndoFace {
    let button = match glyph {
        StudioGlyph::A => button_face(ButtonLegend::A),
        StudioGlyph::B => button_face(ButtonLegend::B),
        StudioGlyph::X => button_face(ButtonLegend::X),
        StudioGlyph::Y => button_face(ButtonLegend::Y),
        StudioGlyph::LeftRight => button_pair(ButtonLegend::Left, ButtonLegend::Right),
    };
    with_hint(button, word, Some(ink), hint_on_right)
}

pub fn prompt_legends(ink: [u8; 3], no: &str, yes: &str) -> [UndoFace; 2] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::B), no, hint, true),
        with_hint(button_face(ButtonLegend::A), yes, hint, false),
    ]
}

/// `hint_on_right` puts the word after the button, for a legend parked on the left of the footer.
pub(crate) fn with_hint(
    button: UndoFace,
    label: &str,
    ink: Option<[u8; 3]>,
    hint_on_right: bool,
) -> UndoFace {
    let word = match (button.h, ink) {
        (SLOT_H, Some(ink)) => pixel_footer_word(&crate::i18n::tr(label).to_uppercase(), ink),
        (_, Some(ink)) => old_word(&crate::i18n::tr(label).to_uppercase(), ink),
        (_, None) => word_face(label),
    };
    let gap = crate::plate::footer_gap(button.h);
    let w = button.w + gap + word.w + HINT_EDGE;
    let h = button.h;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let (button_x, text_x) = match hint_on_right {
        true => (0, button.w + gap),
        false => (word.w + gap, 0),
    };
    blit(&mut rgba, w, &button.rgba, button.w, button.h, button_x, 0);
    let text_y = h.saturating_sub(word.h) / 2;
    blit(&mut rgba, w, &word.rgba, word.w, word.h, text_x, text_y);
    UndoFace { rgba, w, h }
}

pub(crate) fn button_face(which: ButtonLegend) -> UndoFace {
    let (rgba, w, h) = button_legend(which);
    UndoFace {
        rgba: rgba.to_vec(),
        w,
        h,
    }
}

pub(crate) fn up_down_pair() -> UndoFace {
    button_pair(ButtonLegend::Up, ButtonLegend::Down)
}

pub(crate) fn button_pair(left: ButtonLegend, right: ButtonLegend) -> UndoFace {
    let (a, aw, ah) = button_legend(left);
    let (b, bw, bh) = button_legend(right);
    join((a, aw, ah), (b, bw, bh))
}

pub(crate) fn join_faces(a: &UndoFace, b: &UndoFace) -> UndoFace {
    join((&a.rgba, a.w, a.h), (&b.rgba, b.w, b.h))
}

fn join((a, aw, ah): (&[u8], u32, u32), (b, bw, bh): (&[u8], u32, u32)) -> UndoFace {
    let opaque =
        |px: &[u8], w: u32, h: u32, x: u32| px[(((h / 2) * w + x) * 4 + 3) as usize] == 255;
    let keep_a = (0..aw)
        .rev()
        .find(|&x| opaque(a, aw, ah, x))
        .map_or(aw, |x| x + 1);
    let skip_b = (0..bw).find(|&x| opaque(b, bw, bh, x)).unwrap_or(0);
    let (w, h) = (keep_a + bw - skip_b, ah.max(bh));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let row = (y * w * 4) as usize;
        if y < ah {
            let from = (y * aw * 4) as usize;
            rgba[row..row + (keep_a * 4) as usize]
                .copy_from_slice(&a[from..from + (keep_a * 4) as usize]);
        }
        if y < bh {
            let from = ((y * bw + skip_b) * 4) as usize;
            let to = row + (keep_a * 4) as usize;
            let n = ((bw - skip_b) * 4) as usize;
            rgba[to..to + n].copy_from_slice(&b[from..from + n]);
        }
    }
    UndoFace { rgba, w, h }
}

pub type FacePair = [(TexId, u32, u32); 2];

pub struct QuickMenuFaces {
    pub labels: Vec<[(TexId, u32, u32); 2]>,
    /// Where each label may be cut short beside a long value ([`quick_label_cuts`]).
    pub label_cuts: Vec<LabelCuts>,
    pub pointer: (TexId, u32, u32),
    pub values: Vec<[(TexId, u32, u32); 2]>,
    pub legend: [(TexId, u32); 8],
    pub legend_light: [(TexId, u32); 8],
    pub descriptions: [(TexId, u32, u32); 2],
    /// The heading over the first choice of a language, never a row: `heading_face("Language")`.
    pub language_heading: (TexId, u32, u32),
    /// The pointer of the networks and the collections: [`quick_name_pointer_face`].
    pub name_pointer: (TexId, u32, u32),
}

pub struct QuickMenu<'a> {
    pub row: QuickRow,
    pub hidden: &'a [QuickRow],
    /// The rows that are off, each with its hollow word ([`crate::quick_hollow_face`]).
    pub off: &'a [(QuickRow, (TexId, u32, u32))],
    pub values: [Option<QuickValue>; QuickRow::ALL.len()],
    pub clock: Option<[(TexId, u32, u32); 2]>,
    pub wallpaper: Option<[(TexId, u32, u32); 2]>,
    pub networks: Option<[(TexId, u32, u32); 2]>,
    pub romm: [Option<[(TexId, u32, u32); 2]>; 4],
    /// Link a Console (the code), Linked Consoles, Sync Now (when it last went through).
    pub sync: [Option<[(TexId, u32, u32); 2]>; 3],
    pub kid_shelf: Option<[(TexId, u32, u32); 2]>,
    pub nickname: Option<[(TexId, u32, u32); 2]>,
    /// The RetroAchievements account's name, or that none is signed in.
    pub ra: Option<[(TexId, u32, u32); 2]>,
    pub boot_screen: Option<[(TexId, u32, u32); 2]>,
    pub faces: Option<&'a QuickMenuFaces>,
    pub ground: Option<MenuGround>,
    pub palette: Option<[(TexId, u32, u32); 2]>,
    pub gba_bezel: Option<[(TexId, u32, u32); 2]>,
    pub gb_bezel: Option<[(TexId, u32, u32); 2]>,
    pub gbc_bezel: Option<[(TexId, u32, u32); 2]>,
    pub bezel: Option<[(TexId, u32, u32); 2]>,
    pub gba_overlay: Option<[(TexId, u32, u32); 2]>,
    pub gb_overlay: Option<[(TexId, u32, u32); 2]>,
    pub gbc_overlay: Option<[(TexId, u32, u32); 2]>,
    pub overlay: Option<[(TexId, u32, u32); 2]>,
    pub bound: Option<&'a [Option<FacePair>]>,
    pub description: Option<(TexId, u32, u32)>,
    pub over_game: bool,
    /// Where the sliding footer starts. The scrim stops there so it does not darken the strip.
    pub footer_top: f32,
    pub canvas: Canvas,
}

impl QuickMenu<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        self.draw_with_large_text(false, out);
    }

    pub fn draw_with_large_text(&self, large_text: bool, out: &mut Vec<Draw>) {
        self.draw_with_accessibility(large_text, false, out);
    }

    pub fn draw_with_accessibility(&self, large_text: bool, high_contrast: bool, out: &mut Vec<Draw>) {
        let pitch = if large_text { readable::LARGE_PITCH } else { pitch_of(self.canvas, self.row, self.hidden) };
        let row_top = |row| quick_row_top_with_pitch(self.canvas, row, self.row, self.hidden, pitch);
        match (self.over_game, self.row.page() == QuickRow::PLAY_SCREEN) {
            (false, _) if high_contrast => out.push(Draw::Rect {
                x: 0.0, y: 0.0, w: self.canvas.w, h: self.footer_top.clamp(0.0, self.canvas.h),
                colour: [0.0, 0.0, 0.0, 1.0],
            }),
            (false, _) => draw_menu_ground(self.canvas, self.ground, out),
            (true, panel) => {
                let y = match panel {
                    true if large_text => {
                        let (start, _) = quick_window_with_pitch(self.canvas, self.row, self.hidden, pitch);
                        row_top(self.row.shown(self.hidden)[start]) - PANEL_GAP
                    }
                    true => quick_row_top(self.canvas, self.row.page()[0], self.hidden) - PANEL_GAP,
                    false => 0.0,
                };
                let bottom = self.footer_top.max(y);
                out.push(Draw::Rect {
                    x: 0.0,
                    y,
                    w: self.canvas.w,
                    h: bottom - y,
                    colour: if high_contrast { [0.0, 0.0, 0.0, 1.0] } else { tone::veil(GAME_SCRIM) },
                });
            }
        }
        let Some(faces) = self.faces else {
            return;
        };
        if self.row.page() == QuickRow::LANGUAGE_SETUP {
            let (tex, w, h) = faces.language_heading;
            let top = row_top(self.row.page()[0]) - pitch;
            push(out, tex, self.canvas.centred(w as f32), top, w, h);
        }
        let pad = MENU_PAD as f32;
        let shown = self.row.shown(self.hidden);
        let (left, right) = self.columns(faces, &shown);
        let room = right - left - QUICK_VALUE_GAP;
        let (start, len) = quick_window_with_pitch(self.canvas, self.row, self.hidden, pitch);
        for row in shown.into_iter().skip(start).take(len) {
            let y = row_top(row) + TYPE_DROP + readable::lead(pitch);
            let lit = row == self.row;
            let hollow = self.off.iter().find(|(r, _)| *r == row).map(|&(_, face)| face);
            let label = hollow.or(faces.labels.get(row.index()).map(|l| l[lit as usize]));
            let value = self.value(faces, row, lit);
            let ink = |face: Option<(TexId, u32, u32)>| {
                face.map_or(0.0, |(_, w, _)| (w as f32 - 2.0 * pad).max(0.0))
            };
            let available = if value.is_some() { room } else { right - left };
            let max_h = label.into_iter().chain(value).map(|(_, _, h)| h).max().unwrap_or(0) as f32;
            let grown = |w: f32, room: f32| match large_text {
                true => readable::grown(w, max_h, room, readable::row_room(pitch)),
                false => 1.0,
            };
            let scale = grown(ink(label) + ink(value), available);
            // Too long together, the name still grows alone.
            let label_scale = grown(ink(label), available - ink(value) * scale);
            let label_w = ink(label) * label_scale;
            let mut label_room = f32::INFINITY;
            if let Some((tex, w, h)) = value {
                let ink = w as f32 - 2.0 * pad;
                let s = scale;
                // A value longer than its smallest size allows ends where the label's least
                // room starts.
                let shown = (ink * s).min(room - LABEL_MIN_W);
                label_room = room - shown;
                let (sw, sh) = (w as f32 * s, h as f32 * s);
                let y = (y + (h as f32 - sh) / 2.0).round();
                match shown < ink * s {
                    true => out.push(Draw::Part {
                        x: (right - shown - pad * s).round(),
                        y,
                        w: shown + pad * s,
                        h: sh,
                        tex,
                        alpha: 1.0,
                        uv: [0.0, 0.0, (shown + pad * s) / sw, 1.0],
                    }),
                    false => out.push(Draw::Tex {
                        x: (right - (w as f32 - pad) * s).round(),
                        y,
                        w: sw,
                        h: sh,
                        tex,
                        alpha: 1.0,
                    }),
                }
            }
            let Some((tex, w, h)) = label else {
                continue;
            };
            if label_w > label_room {
                let none = LabelCuts::default();
                let cuts = faces.label_cuts.get(row.index()).unwrap_or(&none);
                crate::list_parts::draw_fitted_label(
                    out, (tex, w, h), cuts, left, y, label_room, lit,
                );
            } else {
                let x = left - pad * label_scale;
                crate::list_parts::draw_grown(out, (tex, w, h), x, y, label_scale);
            }
            if lit {
                let (tex, pw, ph) = faces.pointer;
                let px = left - POINTER_GAP - pw as f32;
                push(out, tex, px, y - POINTER_BLEED as f32, pw, ph);
            }
        }
        if let Some(bar) = quick_scroll_with_pitch(self.canvas, self.row, self.hidden, pitch) {
            let x = self.canvas.w - SCROLL_INSET - SCROLL_W;
            let ink = DIM_INK.map(|c| f32::from(c) / 255.0);
            out.push(Draw::Rect {
                x,
                y: bar.y,
                w: SCROLL_W,
                h: bar.h,
                colour: [ink[0], ink[1], ink[2], 0.3],
            });
            let lit = crate::hud::HUD_INK.map(|c| f32::from(c) / 255.0);
            out.push(Draw::Rect {
                x,
                y: bar.thumb_y,
                w: SCROLL_W,
                h: bar.thumb_h,
                colour: [lit[0], lit[1], lit[2], 1.0],
            });
        }
        if let Some((tex, w, h)) = self.description {
            let (w, h) = (w as f32, h as f32);
            // Under the rows of the panel over a game, there is no room for more.
            let s = match large_text && self.row.page() != QuickRow::PLAY_SCREEN {
                true => readable::grown(w, h, self.canvas.w - 2.0 * DESCRIPTION_GAP, f32::INFINITY),
                false => 1.0,
            };
            out.push(Draw::Tex {
                x: self.canvas.centred(w * s).round(),
                y: (self.canvas.h - MOUTH_H - h * s - DESCRIPTION_GAP).round(),
                w: w * s,
                h: h * s,
                tex,
                alpha: 1.0,
            });
        }
    }

    /// Where the page's names start and its values end: one line down the page for each. A
    /// centred page whose longest rows would not hold their value starts at the left edge
    /// instead, all of it.
    fn columns(&self, faces: &QuickMenuFaces, shown: &[QuickRow]) -> (f32, f32) {
        let pad = MENU_PAD as f32;
        let edges = (QUICK_LABEL_X, self.canvas.w - QUICK_EDGE);
        if !self.row.centred() {
            return edges;
        }
        let ink = |face: Option<(TexId, u32, u32)>| face.map(|(_, w, _)| w as f32 - 2.0 * pad);
        let label_w = |row: &QuickRow| ink(faces.labels.get(row.index()).map(|l| l[1]));
        let value_w = |row: &QuickRow| ink(self.value(faces, *row, true));
        let sync = self.row.page() == QuickRow::SYNC;
        // An undo is the longest name of More and rarely there: it takes no room while it is not.
        let named = match sync || self.row.page() == QuickRow::MORE {
            true => shown,
            false => self.row.page(),
        };
        let names = named.iter().filter_map(label_w).fold(0.0, f32::max);
        // The Sync page is centred with its values beside its names.
        let values = match sync {
            true => shown.iter().filter_map(value_w).fold(0.0, f32::max),
            false => 0.0,
        };
        let group = names + if values > 0.0 { values + QUICK_VALUE_GAP } else { 0.0 };
        let left = self.canvas.centred(group + 2.0 * pad).round() + pad;
        let right = if values > 0.0 { left + group } else { edges.1 };
        let holds = |row: &QuickRow| {
            let (Some(name), Some(value)) = (label_w(row), value_w(row)) else {
                return true;
            };
            left + name + QUICK_VALUE_GAP + value <= right
        };
        match left >= edges.0 && shown.iter().all(holds) {
            true => (left, right),
            false => edges,
        }
    }

    /// What `row` says on its right.
    fn value(&self, faces: &QuickMenuFaces, row: QuickRow, lit: bool) -> Option<(TexId, u32, u32)> {
        match row {
            QuickRow::DateTime => self.clock.map(|c| c[lit as usize]),
            QuickRow::Wallpaper => self.wallpaper.map(|c| c[lit as usize]),
            QuickRow::Wifi | QuickRow::Networks => self.networks.map(|c| c[lit as usize]),
            QuickRow::Romm => self.romm[0].map(|c| c[lit as usize]),
            QuickRow::RommServer | QuickRow::RommPairedServer => {
                self.romm[1].map(|c| c[lit as usize])
            }
            QuickRow::RommPort => self.romm[2].map(|c| c[lit as usize]),
            QuickRow::RommStatus => self.romm[3].map(|c| c[lit as usize]),
            QuickRow::SyncLink => self.sync[0].map(|c| c[lit as usize]),
            QuickRow::SyncPeers => self.sync[1].map(|c| c[lit as usize]),
            QuickRow::SyncNow => self.sync[2].map(|c| c[lit as usize]),
            QuickRow::KidShelf => self.kid_shelf.map(|c| c[lit as usize]),
            QuickRow::Nickname => self.nickname.map(|c| c[lit as usize]),
            QuickRow::Ra | QuickRow::RaAccount => self.ra.map(|c| c[lit as usize]),
            QuickRow::BootScreen => self.boot_screen.map(|c| c[lit as usize]),
            QuickRow::Palette | QuickRow::GbPalette => self.palette.map(|c| c[lit as usize]),
            QuickRow::GbaBezel => self.gba_bezel.map(|c| c[lit as usize]),
            QuickRow::GbBezel => self.gb_bezel.map(|c| c[lit as usize]),
            QuickRow::GbcBezel => self.gbc_bezel.map(|c| c[lit as usize]),
            QuickRow::Bezel => self.bezel.map(|c| c[lit as usize]),
            QuickRow::GbaOverlay => self.gba_overlay.map(|c| c[lit as usize]),
            QuickRow::GbOverlay => self.gb_overlay.map(|c| c[lit as usize]),
            QuickRow::GbcOverlay => self.gbc_overlay.map(|c| c[lit as usize]),
            QuickRow::Overlay => self.overlay.map(|c| c[lit as usize]),
            _ if row.binds() => self
                .bound
                .and_then(|b| b.get(row.index()).copied().flatten())
                .map(|c| c[lit as usize]),
            _ => self.values[row.index()]
                .and_then(|v| faces.values.get(v.index()))
                .map(|v| v[lit as usize]),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MenuGround {
    pub tex: TexId,
    pub w: u32,
    pub tint: f32,
}

pub fn draw_menu_ground(canvas: Canvas, ground: Option<MenuGround>, out: &mut Vec<Draw>) {
    let (w, h) = (canvas.w, canvas.h);
    if readable::opaque() {
        return out.push(Draw::Rect { x: 0.0, y: 0.0, w, h, colour: [0.0, 0.0, 0.0, 1.0] });
    }
    // As dark as over a game in the pixel style, whose grey rows shade down to a fainter grey:
    // on a white wallpaper they keep 3.4 to 1 over the letter, 4.5 on its top row.
    let scrim = GAME_SCRIM;
    match ground {
        Some(ground) => {
            out.push(Draw::Part {
                x: 0.0,
                y: 0.0,
                w,
                h,
                tex: ground.tex,
                alpha: 1.0,
                uv: canvas.cover(ground.w as f32),
            });
            if ground.tint > 0.0 {
                out.push(Draw::Rect {
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                    colour: [0.0, 0.0, 0.0, ground.tint],
                });
            }
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                colour: tone::veil(scrim),
            });
        }
        None => out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            colour: tone::bare(opening()),
        }),
    }
}

pub const QUICK_VISIBLE: usize = 6;

const PANEL_VISIBLE: usize = 3;

pub(crate) const SCROLL_INSET: f32 = 12.0;

pub(crate) const SCROLL_W: f32 = 4.0;

#[derive(Copy, Clone, PartialEq, Debug)]
pub struct QuickScroll {
    pub y: f32,
    pub h: f32,
    pub thumb_y: f32,
    pub thumb_h: f32,
}

pub fn visible_rows(canvas: Canvas) -> usize {
    QUICK_VISIBLE + (canvas.inset_y() * 2.0 / QUICK_PITCH).max(0.0) as usize
}

pub fn legend_y(canvas: Canvas) -> f32 {
    LEGEND_Y + canvas.h - OUT_H as f32
}

fn visible(canvas: Canvas, page: &[QuickRow]) -> usize {
    match page {
        _ if page == QuickRow::PLAY_SCREEN => PANEL_VISIBLE,
        // The first page shows whole: its rows have no value, so the status leaves them room.
        _ if page == QuickRow::MAIN => visible_rows(canvas).max(page.len()),
        _ => visible_rows(canvas),
    }
}

/// The first page with the music's row holds one more than there is room for: closer together,
/// they keep clear of the legend over the bar.
fn pitch_of(canvas: Canvas, selected: QuickRow, hidden: &[QuickRow]) -> f32 {
    const CLOSE_PITCH: f32 = 46.0;
    let main = selected.page() == QuickRow::MAIN;
    match main && selected.shown(hidden).len() > visible_rows(canvas) + 1 {
        true => CLOSE_PITCH,
        false => QUICK_PITCH,
    }
}

pub fn quick_window(canvas: Canvas, selected: QuickRow, hidden: &[QuickRow]) -> (usize, usize) {
    quick_window_with_pitch(canvas, selected, hidden, pitch_of(canvas, selected, hidden))
}

fn quick_window_with_pitch(canvas: Canvas, selected: QuickRow, hidden: &[QuickRow], pitch: f32) -> (usize, usize) {
    let count = selected.shown(hidden).len();
    let standard = visible(canvas, selected.page());
    let fits = if pitch == QUICK_PITCH { standard } else { (standard as f32 * QUICK_PITCH / pitch) as usize }.max(1);
    if count <= fits {
        return (0, count);
    }
    let at = selected.position(hidden);
    let start = at.saturating_sub(fits / 2).min(count - fits);
    (start, fits)
}

pub fn quick_scroll(
    canvas: Canvas,
    selected: QuickRow,
    hidden: &[QuickRow],
) -> Option<QuickScroll> {
    quick_scroll_with_pitch(canvas, selected, hidden, pitch_of(canvas, selected, hidden))
}

fn quick_scroll_with_pitch(canvas: Canvas, selected: QuickRow, hidden: &[QuickRow], pitch: f32) -> Option<QuickScroll> {
    let shown = selected.shown(hidden);
    let (start, len) = quick_window_with_pitch(canvas, selected, hidden, pitch);
    if len >= shown.len() {
        return None;
    }
    let y = quick_row_top_with_pitch(canvas, shown[start], selected, hidden, pitch);
    let h = pitch * len as f32;
    let thumb_h = h / shown.len() as f32;
    let along = selected.position(hidden) as f32 / (shown.len() - 1) as f32;
    Some(QuickScroll {
        y,
        h,
        thumb_y: y + (h - thumb_h) * along,
        thumb_h,
    })
}

pub fn quick_row_top_at(
    canvas: Canvas,
    row: QuickRow,
    selected: QuickRow,
    hidden: &[QuickRow],
) -> f32 {
    quick_row_top_with_pitch(canvas, row, selected, hidden, pitch_of(canvas, selected, hidden))
}

fn quick_row_top_with_pitch(canvas: Canvas, row: QuickRow, selected: QuickRow, hidden: &[QuickRow], pitch: f32) -> f32 {
    let (start, len) = quick_window_with_pitch(canvas, selected, hidden, pitch);
    let held = match row.page() == QuickRow::WIFI {
        true => QuickRow::WIFI.len(),
        false => len,
    };
    let rows = pitch * held as f32;
    let top = match row.page() == QuickRow::PLAY_SCREEN {
        true => canvas.h - MOUTH_H - PANEL_GAP - rows,
        false => (legend_y(canvas) - rows) / 2.0,
    };
    top + pitch * (row.position(hidden) as f32 - start as f32)
}

pub fn quick_row_top(canvas: Canvas, row: QuickRow, hidden: &[QuickRow]) -> f32 {
    quick_row_top_at(canvas, row, row, hidden)
}

fn push(out: &mut Vec<Draw>, tex: TexId, x: f32, y: f32, w: u32, h: u32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}
