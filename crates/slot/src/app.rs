use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use slot_gfx::{Canvas, GameLayout, Sizing, OUT_H, OUT_W, WHOLE_TEXTURE};
use slot_input::{
    Action, Btn, Chord, Contexts, Entry, Mod, RawEvent, MENU_DOUBLE_TAP_MS, MUTE_CHORD_MS,
};
use slot_power::{Battery, Charge, LedState, LidPolicy, Power, RepairResult};
use slot_retro::LinkChannel;
use slot_store::{
    format_stamp, parse_stamp, read_slot_state, scan, write_slot_state, BatteryDisplay, BezelPick,
    Language,
    Arrivals, Blending, Cart, Core, GameStatuses, GbColors, KidMode, Platform, Recent, Scale, Shader,
    ShelfMode, ShelfSort, ShotDir, ShotEntry, SlotState, StateEntry, StateRing, Stretch, WallpaperPick,
    WallpaperTint, BLUE_LIGHT_MAX, BRIGHTNESS_MAX, CONTRAST_MAX, DIM_MAX, FF_SPEEDS,
    SATURATION_MAX, VOLUME_MAX,
};
use slot_ui::{
    board_from_shaped, draw_empty_slot, draw_footer, draw_ground, draw_sticker, ease,
    footer_ink, grown, lid_at, lid_from_boxed, lid_from_shaped, lift_of, repeat_gap, seats,
    shelf_cart_boxed, shelf_cart_shaped, BezelArt,
    ClockFaces, ClockPicker, ClockRow, ClockScreen, Draw, FfState, GbShell, Guide, Hud, HudKind,
    Icon, LinkBadge, Millis, Placed, Polaroids, PowerChoice, QuickMenu, QuickMenuFaces, QuickRow,
    QuickValue, Refusal, Seats, Shelf, ShotMode, ShotViewer, SlotChrome, TexId, Toast, CART_W,
    HOP_LIFT, MOUTH_H, REPEAT_DELAY_MS, SHADOW_H, SHADOW_W, TURN_PAD,
};

use crate::art::jobs::{no_art_jobs, ArtEvent, ArtJob, ArtJobs};
use crate::art::make::Kind as ArtKind;
use crate::audio::Sfx;
use crate::ble::{Ble, BleWant, Heard};
use crate::collection_shelves::collection_key;
use crate::copies_screen::CopiesScreen;
use crate::core_picker::{Chip, CorePicker, Outcome, Press};
use crate::core_file::CoreFile;
use crate::status_list::{Mark, StatusList};
use crate::empty_shelf::EmptyShelf;
use crate::fetch_art::{
    stage_at, FetchArt, FetchTex, Landed as ArtLanded, Run as ArtRun, Scene as ArtScene, Stage,
};
use crate::habit_line::{habit_line, Habit};
use crate::held_saves::{HeldSaves, Job, Resume};
use crate::last_copy::{LastCopy, Stop};
use crate::buttons_here::{buttons_here, Here, InGame, Line, OnShelf};
use crate::held_states::{Evicted, Kept, QuickState};
use crate::save_backup::daily::DayCopy;
use crate::save_choice::settle::Pick;
use crate::invite::{best_host, worth_a_look, Advert, Spot};
use crate::invite_card::{InviteCard, InviteFaces};
use crate::link_kind::{link_carried, link_dual, link_kind, serial_option, LinkKind};
use crate::link_radio::{radio_jobs, HostAp, LinkRole, RadioJob, RadioJobs, RadioRole};
use crate::link_save::{self, LINK_AUTOSAVE_MS};
use crate::link_screen::LinkSprites;
use crate::link_start::{link_port, LinkFail, LinkProgress, LinkStarter, LinkStep};
use crate::loading_mark::LoadingMark;
use crate::own_saves::Writer;
use crate::persist::Snapshot;
use crate::print_scene::{print_draws, Cue, PrintArtState, PrintFrame, PrintTextures};
use crate::romm::{no_romm_jobs, PairFail, RommEvent, RommJob, RommJobs};
use crate::server::{ServerNet, ServerPaper, ServerSession};
use crate::unwrap_scene::{unwrap_draws, UnwrapScene, UnwrapTextures};
use crate::update::{
    no_update_jobs, Kind, Release, UpdateEvent, UpdateFail, UpdateJob, UpdateJobs,
};
use crate::video_mode::{self, VideoMode};
use crate::game_screen::{Framing, GameScreen, GameScreens};
use crate::picture_profile::{Profile, Profiles};

#[path = "game_controls_menu.rs"]
mod game_controls_menu;
#[path = "ds_play.rs"]
mod ds_play;
use slow_state::StateWork;
use slot_store::{
    read_carousel, read_controls, read_shortcuts, write_carousel, write_controls, write_shortcuts,
    Binding, CarouselKeys, Controls, Device, GameButton, Modifier, ShortcutKeys, LID_OFF_MIN,
};

pub const RECORDING: &str = "Recording";
pub const CLASH_MARK: &str = "!";

/// How far L1 and R1 jump in a long cheat list.
const CHEAT_PAGE: usize = 6;

/// The game's cheats, open over its in-game menu.
struct CheatList {
    path: PathBuf,
    cheats: Vec<slot_store::Cheat>,
    selected: usize,
    focused_since: Millis,
}

/// PPSSPP plays the PSP's games outside slot, and the Dreamcast's, the DS's and
/// TIC-80's cores keep no cheats.
fn cheats_run_on(platform: Platform) -> bool {
    match platform {
        Platform::Psp | Platform::Dc | Platform::Tic80 => false,
        #[cfg(feature = "nds")]
        Platform::Nds => false,
        _ => true,
    }
}

#[derive(Copy, Clone, Debug)]
struct BindCapture {
    row: QuickRow,
    menu: bool,
    first: Option<Device>,
}

pub const INSERT_S: f32 = 0.73;
const INSERT_HOLD_S: f32 = 0.28;

pub const SEATED_AT: f32 = INSERT_S - INSERT_HOLD_S;

pub const EJECT_S: f32 = SEATED_AT;

const EJECT_HOLD_S: f32 = 0.35;
const DS_INSERT_FLY_S: f32 = 1.8;
const DS_PART_S: f32 = 0.3;
const DS_EJECT_FLY_S: f32 = 1.8;
const DS_CLICK_GAP_S: f32 = 0.53;
/// The longest step of a PC game's CD case: a slow frame (the card read as it goes in, the faces
/// drawn as slot comes back) slows it down rather than have it jump.
const CASE_STEP_S: f32 = 0.05;

pub const POWER_ON_S: f32 = 0.22;

const POWER_OFF_S: f32 = 0.16;

const FOOTER_SLIDE_S: f32 = POWER_ON_S;
const GIFT_REACH: i32 = 4;

const BLANK_WARM_S: f32 = 1.5;
const BLANK_DIM: f32 = 0.1;

pub(crate) const VOLUME_STEP: u8 = 5;

const AUTOSAVE_MS: Millis = 60_000;
const PEEK_IN_MS: Millis = 120;
const PEEK_HOLD_MS: Millis = 680;
const PEEK_OUT_MS: Millis = 200;
const RESUME_MS: Millis = 300_000;
/// How long a save the card refused waits before it is tried again.
const RETRY_SAVES_MS: Millis = 10_000;
/// A file a bad card cannot give may take seconds to say so: not often.
const READ_AGAIN_MS: Millis = 30_000;
/// How long the alarm says that a save of an earlier run is missing: nothing will mend it.
const MISSING_MS: Millis = 15_000;
/// Minutes in a row with a new save before the game counts as one that saves without end.
const SAVE_CHURNS: u8 = 2;
const SETTLED_MS: Millis = 10_000;
const BLE_WARM_MS: Millis = 5_000;
const CARD_CHECK_MS: Millis = 2_000;

const BATTERY_CRITICAL: u8 = 5;

const REPAIR_BATTERY_MIN: u8 = 20;

const BATTERY_POLL_MS: Millis = 10_000;
const MENU_REVEAL_MS: Millis = 180;

const CHARGE_POLL_MS: Millis = 1_000;
pub(crate) const HEADPHONES_POLL_MS: Millis = 500;

const BATTERY_LOW: u8 = 20;

pub const UNDO_GRACE_MS: Millis = 30_000;

pub const LINK_LOST_MS: Millis = 2000;

const PLAY_HOLD_MS: Millis = 500;

const SHUTDOWN_SHOW_MS: Millis = 250;

/// From the bar to the middle of the legend over it.
const BUTTONS_LEGEND_UP: f32 = 20.0;
const REPAIR_GAP: u32 = 12;

const CORE_PICKER_RECEDE: f32 = 0.26;

const SLOT_NAME_IN_MS: Millis = 200;
const SLOT_NAME_HOLD_MS: Millis = 1400;
/// The game's title comes in once the shelf's name is gone: the two share one line.
const SLOT_NAME_ALPHA: f32 = 1.0;
const CORE_PICKER_DIM: f32 = 0.25 / (1.0 - CORE_PICKER_RECEDE);
const LINK_TEXT_Y: f32 = 44.0;
const PICK_DIM_ALPHA: f32 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub struct StudioTex {
    pub faces: Vec<(crate::studio::LabelKind, TexId)>,
    /// Each face's label well, on its own mould (a fetched scan's is not the name's).
    pub wells: Vec<(crate::studio::LabelKind, [u32; 4])>,
    pub bare: TexId,
    pub under: Option<[TexId; 2]>,
    pub w: u32,
    pub h: u32,
    pub hand: Option<HandTex>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandTex {
    pub blank: TexId,
    pub atlas: TexId,
    pub cap: TexId,
    pub body: TexId,
    pub cap_glow: TexId,
    pub body_glow: TexId,
    pub cell: (u32, u32),
    pub size: (u32, u32),
    pub pens: Vec<[f32; 2]>,
}

const WIFI_SETTLE_MS: Millis = 2_000;
const STUDIO_SLIDE_MS: f32 = 240.0;
const WIFI_SAMPLE_MS: Millis = 5000;
const WIFI_RETRY_MS: Millis = 60_000;
const WIFI_PROBE_MS: Millis = 1_000;
const SUMMARY_WAIT_MS: f64 = 1500.0;
const SLIP_SHUFFLE_PX: f32 = 28.0;
const WRITE_LEAD: f32 = 0.10;
const MARKER_GLOW: f32 = 0.45;
const WRITE_SPAN: f32 = 0.80;
pub const LINK_SCRIM: [f32; 4] = [0.0, 0.0, 0.0, 0.5];
const LID_SHADOW_W: f32 = 168.0;
const LID_SHADOW_H: f32 = 18.0;
const LID_SHADOW_DROP: f32 = 27.1;
const LID_SHADOW_ALPHA: f32 = 0.8;
const FACES_WAIT_MS: Millis = 1500;

const ALERT_HOLD: f32 = 0.45;
const ALERT_GONE: f32 = 0.9;

/// 2020-01-01: a clock before it was never set, and a save made before it has no date to show.
const CLOCK_FLOOR: i64 = 1_577_836_800;

pub enum PendingUndo {
    Save {
        stamp: String,
        evicted: Option<Evicted>,
    },
    Load {
        prior: Vec<u8>,
        /// `prior` is also the moment this load wrote to the card, kept before a load.
        kept: bool,
    },
    Reset {
        prior: Vec<u8>,
    },
}

struct LinkSession {
    client_id: u16,
    lost_at: Option<Millis>,
    /// The save on the card when the link began.
    sav_before: Option<Vec<u8>>,
}

struct LinkStarting {
    starter: LinkStarter,
    client_id: u16,
}

struct Prejoin {
    session: u16,
    ap: HostAp,
    starter: Option<LinkStarter>,
    accepted_at: Option<Millis>,
    go_since: Option<Millis>,
}

type GameKnown = (u32, Vec<(Core, u32)>);

struct GameFacts {
    rom: PathBuf,
    rx: std::sync::mpsc::Receiver<Option<GameKnown>>,
    known: Option<GameKnown>,
}

type LinkSpawn = Box<dyn FnMut(RadioRole, u16, bool) -> LinkStarter + Send>;

type BiosList = Vec<(Platform, Core, u32)>;

struct KidBios {
    rx: std::sync::mpsc::Receiver<BiosList>,
    known: Option<BiosList>,
}

struct Reload {
    stem: String,
    role: LinkRow,
    cancelled: bool,
    from: LinkKind,
    from_serial: &'static str,
    fallback: bool,
    join: Option<HostAp>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GameMenu {
    Pick(LinkRow),
    Working {
        role: LinkRow,
        step: LinkStep,
        since: Millis,
    },
    Linked {
        role: LinkRow,
        worked: Millis,
        since: Millis,
        opened: bool,
    },
    Failed {
        role: LinkRow,
        fail: LinkFail,
        worked: Millis,
        since: Millis,
    },
    Unplug {
        role: LinkRow,
        since: Millis,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LinkRow {
    Host,
    Join,
    /// Joins a game hosted by RetroArch, on a computer of the home network.
    RetroArch,
    RetroArchHost,
    /// Joins RetroArch at the address the player wrote on the card.
    Friend,
}

impl LinkRow {
    pub const ALL: [LinkRow; 5] = [
        LinkRow::Host,
        LinkRow::Join,
        LinkRow::RetroArch,
        LinkRow::RetroArchHost,
        LinkRow::Friend,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            LinkRow::Host => "Host",
            LinkRow::Join => "Join",
            LinkRow::RetroArch => "RetroArch",
            LinkRow::RetroArchHost => "Host for RetroArch",
            LinkRow::Friend => "Remote Friend",
        }
    }

    pub fn role(self) -> LinkRole {
        match self {
            LinkRow::Host | LinkRow::RetroArchHost => LinkRole::Host,
            LinkRow::Join | LinkRow::RetroArch | LinkRow::Friend => LinkRole::Join,
        }
    }

    pub fn client_id(self) -> u16 {
        match self {
            LinkRow::Host | LinkRow::RetroArchHost => 0,
            LinkRow::Join | LinkRow::RetroArch | LinkRow::Friend => 1,
        }
    }

    /// The other end of the link.
    pub fn other(self) -> LinkRow {
        match self {
            LinkRow::Host | LinkRow::RetroArchHost => LinkRow::Join,
            LinkRow::Join | LinkRow::RetroArch | LinkRow::Friend => LinkRow::Host,
        }
    }

    fn is_retroarch(self) -> bool {
        matches!(self, Self::RetroArch | Self::RetroArchHost | Self::Friend)
    }

    pub fn from_client_id(id: u16) -> LinkRow {
        if id == 0 {
            LinkRow::Host
        } else {
            LinkRow::Join
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LinkLegend {
    Cancel,
    Mode,
    Swap,
    Link,
    Ok,
    Back,
    EndLink,
}

impl LinkLegend {
    pub const ALL: [LinkLegend; 7] = [
        LinkLegend::Cancel,
        LinkLegend::Mode,
        LinkLegend::Swap,
        LinkLegend::Link,
        LinkLegend::Ok,
        LinkLegend::Back,
        LinkLegend::EndLink,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

const ROMM_HOST_SHOWN: usize = 28;
const ROMM_POLL_MS: Millis = 30_000;
const ROMM_SAVES_MS: Millis = 5 * 60_000;

pub const LINKED_HOLD_MS: Millis = 1000;

pub const UNPLUG_HOLD_MS: Millis = slot_ui::HUD_MS;

pub const RADIO_BYE_MS: Millis = 250;


#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoxArtFaces {
    pub boxed: Option<(TexId, u32, u32)>,
    pub logo: Option<(TexId, u32, u32)>,
    pub stem: String,
    pub platform: Platform,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BottomSource {
    DsScreen,
    Compositor,
    Black,
}

#[derive(Debug)]
pub enum Phase {
    SetClock {
        picker: ClockPicker,
        seed: i64,
        from_menu: bool,
    },
    Shelf,
    QuickMenu {
        row: QuickRow,
    },
    Inserting {
        cart: String,
        t: f32,
        core_ready: bool,
        resumed: bool,
        clean: bool,
    },
    Playing {
        cart: String,
    },
    Ejecting {
        cart: String,
        t: f32,
    },
    Polaroids {
        cart: String,
    },
    About,
    Doze {
        cart: Option<String>,
    },
    Headset {
        pick: crate::headset::Row,
        /// The line lit on the page of the headphones picked, when it is open.
        page: Option<usize>,
    },
    Networks {
        pick: crate::networks::NetPick,
    },
    NetworkScan {
        pick: crate::networks::NetPick,
    },
    NetworkPage {
        ssid: String,
        row: usize,
    },
    RommPair,
    Unwrap {
        stem: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PairScreen {
    Starting,
    Show { url: String, code: String },
    Failed(PairFail),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairView {
    pub url: Option<String>,
    pub lines: Vec<(slot_ui::PairSlot, String)>,
}

pub struct PairFaces {
    pub qr: Option<slot_ui::NetFace>,
    pub lines: Vec<(slot_ui::PairSlot, slot_ui::NetFace)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyboardFor {
    Password { ssid: String, hidden: bool },
    NetworkName,
    /// A game looked for by its title.
    Search,
    RommServer,
    RommPort,
    Nickname,
    SyncCode,
    /// The RetroAchievements sign-in: the username, then the password (masked).
    RaUsername,
    RaPassword { username: String },
    /// A note of the game played or in front: the one picked in the list, or a new one.
    Note,
    /// The name of a new collection, for the game in front.
    Collection,
    /// Where the computer that runs RetroArch is.
    RetroArch,
}

pub struct NetLegends {
    pub join: [(TexId, u32); 2],
    pub scan: [(TexId, u32); 2],
    pub cancel: [(TexId, u32); 2],
    pub connect: [(TexId, u32); 2],
    pub retry: [(TexId, u32); 2],
    pub disconnect: [(TexId, u32); 2],
    pub forget: [(TexId, u32); 2],
    pub turn_off: [(TexId, u32); 2],
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Rack {
    Recents,
    Favorites,
    /// The shelf of a collection of the player's.
    Collection(usize),
    /// The wall of collections, which has no game of its own.
    Wall,
    Of(Platform),
    AllGames,
    /// The music player, which has no game.
    Music,
}

impl Rack {
    /// The shelves Sort By puts in order.
    fn follows_habits(self) -> bool {
        matches!(self, Rack::Of(_) | Rack::AllGames | Rack::Favorites)
    }

    fn platform(self) -> Option<Platform> {
        match self {
            Rack::Of(p) => Some(p),
            Rack::Recents
            | Rack::Favorites
            | Rack::Collection(_)
            | Rack::Wall
            | Rack::AllGames
            | Rack::Music => None,
        }
    }

    fn part(self) -> crate::collection_shelves::WallPart {
        use crate::collection_shelves::WallPart;
        match self {
            Rack::Recents => WallPart::Recents,
            Rack::Favorites => WallPart::Favorites,
            Rack::Collection(_) => WallPart::Collections,
            Rack::Wall => WallPart::Wall,
            Rack::Of(_) | Rack::AllGames => WallPart::Consoles,
            Rack::Music => WallPart::Music,
        }
    }

    fn key(self) -> String {
        match self {
            Rack::Recents => "recents".into(),
            Rack::Favorites => "favorites".into(),
            Rack::Collection(i) => format!("collection/{i}"),
            Rack::Wall => collection_wall::WALL_KEY.into(),
            Rack::Of(p) => p.dir_name().to_ascii_lowercase(),
            Rack::AllGames => slot_store::KID_SHELF_ALL.into(),
            Rack::Music => "music".into(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Rack::Recents => "Recents",
            Rack::Favorites => "Favorites",
            Rack::Collection(_) => "",
            Rack::Wall => "Collections",
            Rack::Of(p) => p.name(),
            Rack::AllGames => "All Games",
            Rack::Music => "Music",
        }
    }
}

const RECENTS_AT: usize = 0;
const FAVORITES_AT: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
enum UpdateState {
    Checking,
    Available(Vec<Release>, usize),
    Battery(Release),
    /// An older version was picked: what that costs is said before anything is downloaded.
    Return(Release),
    UpToDate,
    Downloading(Release, u64),
    Cancelling(Release, u64),
    Closing(Release),
    Failed(UpdateFail),
    CheckFailed,
    Notice(NetNotice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NetNotice {
    NasCopy,
    Password,
    ServerFailed,
    NoNetwork,
    RommNoServer,
    RommPort,
    RommNotSaved,
    SigningIn,
    SignedIn,
    SignInRefused,
    SignInOffline,
    SignInFailed,
    SigningOut,
    SignOutFailed,
}

/// Width of the update progress track, as a share of the cart picture.
pub const UPDATE_TRACK_WIDTH: f32 = 0.56;
/// Top of the update progress track, as a share of the cart picture height.
pub const UPDATE_TRACK_TOP: f32 = 0.76;

#[derive(Debug, Clone, Copy)]
pub struct UpdateCart {
    pub cart: TexId,
    pub interior: TexId,
    pub face: TexId,
}

#[derive(Debug, Clone, Copy)]
pub struct UpdateScene {
    pub carts: [UpdateCart; 2],
    pub chip: TexId,
    pub board: TexId,
    pub logo: (TexId, u32, u32),
    pub logo_ground: [f32; 4],
}

pub fn update_cart() -> Cart {
    shelled([0x7b, 0x3f, 0xe4], slot_store::ShellFinish::Clear)
}

/// What the pixel style's core names were drawn for: the pair, and the board they lie on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoreNamesFor {
    pub pair: [Core; 2],
    pub seats: Seats,
    pub zoom: f32,
    pub turned: bool,
}

pub type CoreNameFace = (TexId, u32, u32);

pub struct CoreNames {
    pub made_for: CoreNamesFor,
    pub sockets: [CoreNameFace; 2],
    pub chips: [CoreNameFace; 2],
}

impl CoreNames {
    /// `core`'s name of `faces` over its part at `at`, turned as the part is.
    fn over(
        &self,
        faces: &[CoreNameFace; 2],
        core: Core,
        at: (f32, f32),
        zoom: f32,
        (turn, alpha): (f32, f32),
    ) -> Option<Draw> {
        let i = self.made_for.pair.iter().position(|c| *c == core)?;
        let (tex, w, h) = faces[i];
        let k = zoom / self.made_for.zoom;
        Some(Draw::Turned {
            x: at.0.round(),
            y: at.1.round(),
            w: w as f32 * k,
            h: h as f32 * k,
            tex,
            alpha,
            turn,
        })
    }
}

/// A part of the pixel style's backing paper at its own size, from `top` pixels down it.
fn liner_part([x, y, w, h]: [f32; 4], top: f32, tex: TexId) -> Draw {
    let side = slot_ui::liner::PIXEL_SIDE as f32;
    Draw::Part {
        x,
        y,
        w,
        h,
        tex,
        alpha: 1.0,
        uv: [0.0, top / side, w / side, h / side],
    }
}

/// A DS card, not a GBA cart's shape.
fn is_card(platform: Platform) -> bool {
    #[cfg(feature = "nds")]
    if platform == Platform::Nds {
        return true;
    }
    let _ = platform;
    false
}

pub fn baseos_cart() -> Cart {
    shelled([0x1b, 0x1b, 0x1e], slot_store::ShellFinish::Solid)
}

pub fn cart_for(kind: Kind) -> Cart {
    match kind {
        Kind::Slot => update_cart(),
        Kind::BaseOs => baseos_cart(),
    }
}

fn shelled(colour: [u8; 3], finish: slot_store::ShellFinish) -> Cart {
    Cart {
        platform: Platform::Gba,
        stem: String::new(),
        rom: PathBuf::new(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: Some(slot_store::ShellChoice {
            outline: slot_store::Outline::Auto,
            colour,
            finish,
        }),
        tags: Vec::new(),
    }
}

const UPDATE_DROP_MS: Millis = 500;
/// On the shelf with Wi-Fi up, slot looks for a newer release by itself: soon after it starts,
/// then every few hours, sooner again after a failed look. Each version is offered once a boot.
pub const AUTO_UPDATE_FIRST_MS: Millis = 20_000;
pub const AUTO_UPDATE_EVERY_MS: Millis = 6 * 60 * 60 * 1000;
pub const AUTO_UPDATE_RETRY_MS: Millis = 15 * 60 * 1000;
const UPDATE_OVERSHOOT: f32 = 1.2;
const UPDATE_CHECK_Y: f32 = 170.0;
/// Between two marks' boxes in the pixel style: each mark fills the middle of its own.
const UPDATE_MARK_GAP: f32 = -96.0;

const UPDATE_BACK_MS: f32 = 350.0;
const UPDATE_TITLE_Y: f32 = 30.0;
const TARNISH: [f32; 3] = [0.24, 0.22, 0.16];
const TARNISH_ALPHA: f32 = 0.68;
const UPDATE_HOLD_MS: Millis = 300;
const UPDATE_SWAP_PAUSE_MS: Millis = 1000;
const UPDATE_BLINK_MS: Millis = 400;

pub struct App {
    phase: Phase,
    shelves: Vec<(Rack, Shelf)>,
    shelf_at: usize,
    orphaned: Vec<TexId>,
    play_held: Option<Millis>,
    /// B is down, and since when: known at the first tick after the press. The press itself is
    /// read with the clock of the frame before, which can be a second old.
    draw_held: Option<Option<Millis>>,
    held_dir: Option<(Btn, Millis, usize)>,
    refusal: Option<Refusal>,
    refused_from: Option<f32>,
    launch_notice: Option<slot_ui::LaunchNotice>,
    /// What slot gave up for this game to keep up (`keeping_up`).
    eased: u8,
    alert_face: Option<TexId>,
    shutdown_faces: Vec<(TexId, u32, u32)>,
    repair_faces: Vec<(TexId, u32, u32)>,
    core_picker: Option<CorePicker>,
    edit: Option<crate::editing::Edit>,
    visibility: slot_store::Visibility,
    editing_visibility: bool,
    /// Whether the last scan found a game, hidden ones included.
    card_has_games: bool,
    empty_shelf_face: Option<(TexId, u32, u32)>,
    picking_faces: Option<[[(TexId, u32); 7]; 2]>,
    core_board_face: Option<TexId>,
    core_interior_face: Option<TexId>,
    core_lid_face: Option<TexId>,
    core_faces_for: Option<(Platform, String)>,
    core_socket_faces: Vec<TexId>,
    core_chip_faces: Vec<TexId>,
    core_blank_chip_face: Option<TexId>,
    core_gb_socket_faces: Vec<TexId>,
    core_gb_chip_faces: Vec<TexId>,
    core_gb_blank_chip_face: Option<TexId>,
    core_chip_shadow_face: Option<TexId>,
    core_names: Option<CoreNames>,
    core_legend_faces: [Vec<(TexId, u32)>; 2],
    game_menu: Option<GameMenu>,
    link_sprites: Option<LinkSprites>,
    link_shot: Option<TexId>,
    link_hardware: LinkKind,
    last_role: LinkRow,
    link_choices: HashMap<String, LinkKind>,
    link_loaded: Option<&'static str>,
    link_reload: Option<(String, &'static str)>,
    reload: Option<Reload>,
    link_core: Option<Core>,
    link_kind_once: Option<LinkKind>,
    invite_return: Option<crate::editing::Seat>,
    join_later: Option<Heard>,
    switch_back: bool,
    reloading_back: bool,
    joined_link: bool,
    radio_bye: Option<Millis>,
    link_menu_faces: Vec<(TexId, u32, u32)>,
    link_linked_face: Option<(TexId, u32, u32)>,
    link_step_faces: Vec<(TexId, u32, u32)>,
    ra_host_face: Option<(TexId, u32, u32)>,
    link_fail_faces: Vec<(TexId, u32, u32)>,
    link_fail_wireless_faces: Vec<Option<(TexId, u32, u32)>>,
    link_fail_hint_faces: Vec<Option<(TexId, u32, u32)>>,
    link_legend_faces: Vec<(TexId, u32)>,
    starting: Option<LinkStarting>,
    link_transport: Option<(u16, Box<dyn LinkChannel>)>,
    restarting: bool,
    relaunching: bool,
    /// The menu colours the faces were drawn in.
    drawn_colors: slot_store::MenuColors,
    /// Started without sound, as Silent Start asks, and nobody asked for any since.
    quiet: bool,
    bag_start: crate::bag_reload::NewStart,
    /// The shelf place of a PSP game going in to be handed to PPSSPP once it is seated.
    outside_at: Option<usize>,
    outside_saves: crate::outside_saves::OutsideSaves,
    /// The copy made while a game played outside goes in.
    day_copy: Option<DayCopy>,
    nas_copy: crate::nas::Scheduler,
    last_copy: LastCopy,
    repairing: bool,
    repair_prompt: bool,
    reset_prompt: Option<QuickRow>,
    reset_faces: Vec<(TexId, u32, u32)>,
    delete_prompt: bool,
    delete_faces: Vec<(TexId, u32, u32)>,
    act_at: Millis,
    pub(crate) root: Option<PathBuf>,
    state: SlotState,
    left_stick: bool,
    right_stick: bool,
    controls: Controls,
    game_controls: crate::game_controls::GameControls,
    local_controls_console: bool,
    ds_play: ds_play::DsPlay,
    capture: Option<BindCapture>,
    capture_legend: Option<[(TexId, u32); 2]>,
    binding_faces: HashMap<String, [(TexId, u32, u32); 2]>,
    carousel: CarouselKeys,
    shortcuts: ShortcutKeys,
    vol_before: Vec<(u8, bool, Millis)>,
    snapshot: Option<Box<dyn Snapshot>>,
    core: Core,
    colour_pending: Option<bool>,
    palette_live: bool,
    discs: Option<(u32, u32)>,
    disc_wanted: Option<u32>,
    second_pad: crate::second_pad::SecondPad,
    tv: bool,
    phone: phone_pad_menu::PhoneMenu,
    /// None on a console with no Bluetooth radio.
    headset: Option<crate::headset::Headset>,
    /// The codes the playing game's core should run, once the session hands them over.
    cheats_wanted: Option<Vec<String>>,
    /// The cheat list open over the in-game menu.
    cheats: Option<CheatList>,
    cheat_faces: Vec<slot_ui::NetLine>,
    has_cheats: bool,
    hardcore: crate::hardcore::Hardcore,
    /// The list of notes open over the in-game menu, or from the shelf's.
    notes: Option<crate::notes::Notes>,
    /// The list of statuses open over the in-game menu, or over the shelf.
    status_list: Option<StatusList>,
    collections: Vec<slot_store::Collection>,
    collection_list: Option<crate::collection_list::CollectionList>,
    kid_games: Option<kid_games::KidGames>,
    collection_faces: crate::collection_shelves::TickListFaces,
    collection_options: Option<(TexId, u32)>,
    delete_collection_faces: Vec<(TexId, u32, u32)>,
    moving_faces: Option<[[(TexId, u32); 2]; 2]>,
    /// `Config/status.txt` as last read.
    statuses: GameStatuses,
    tick_boxes: Option<[[slot_ui::NetFace; 2]; 2]>,
    /// RetroAchievements: the service, the shelf's trophy plate, popups and the open sheet.
    ach: crate::achievements::Achievements,
    /// The RetroAchievements account and the sign-in typed on the console.
    ra: crate::ra_signin::RaSignIn,
    palette_pending: Option<GbColors>,
    link_player: Option<u8>,
    join_target: Option<HostAp>,
    ble: Box<dyn Ble>,
    ble_clock: Box<dyn Fn() -> Millis + Send>,
    ble_on: bool,
    ble_warm: bool,
    ble_warm_at: Option<Millis>,
    heard: HashMap<u16, Heard>,
    first_heard: HashMap<u16, Millis>,
    session: Option<u16>,
    hosted: Option<HostAp>,
    join_wait: Option<Millis>,
    ra_join: Option<ra_join::RaJoin>,
    ra_refused: bool,
    /// The friend's address as the card gave it when the link screen opened.
    friend: Option<Result<std::net::SocketAddrV4, crate::friend_address::Refused>>,
    friend_faces: Vec<(TexId, u32, u32)>,
    /// Until when the home Wi-Fi stays up for the goodbye to leave.
    ra_bye: Option<Millis>,
    ra_reach: std::sync::Arc<ra_join::RaReach>,
    ra_host: std::sync::Arc<ra_join::RaHost>,
    facts: Option<GameFacts>,
    link_spawn: LinkSpawn,
    prejoin: Option<Prejoin>,
    invite: Option<InviteCard>,
    ignored: HashSet<u16>,
    finder: Option<crate::invite_find::GameFinder>,
    looked: HashMap<u16, Option<String>>,
    finding: Option<(u16, u32)>,
    kid_listening: bool,
    kid_bios: Option<KidBios>,
    invite_faces: Option<InviteFaces>,
    platform: Platform,
    named_core: bool,
    video_mode: VideoMode,
    game_screens: GameScreens,
    profiles: Profiles,
    tuned_table: &'static [crate::tuned::Tuned],
    tuned: crate::tuned::Front,
    link: Option<LinkSession>,
    sfx: Option<Sfx>,
    polaroids: Option<Polaroids>,
    pending: Option<(PendingUndo, Millis)>,
    /// When the moment before a load was last written to the card.
    kept_before_load_at: Option<Millis>,
    legend_faces: Vec<(TexId, u32)>,
    protect_faces: Option<[(TexId, u32, u32); 2]>,
    undo_face: Option<(TexId, u32)>,
    clock_faces: Option<ClockFaces>,
    clock_legends: Option<[[(TexId, u32); 5]; 2]>,
    clock_title: Option<(TexId, u32, u32)>,
    quick_menu_faces: Option<QuickMenuFaces>,
    hollow_faces: Vec<(QuickRow, (TexId, u32, u32))>,
    quick_clock_faces: Option<[(TexId, u32, u32); 2]>,
    quick_wallpaper_faces: Option<[(TexId, u32, u32); 2]>,
    quick_network_faces: Option<[(TexId, u32, u32); 2]>,
    quick_romm_faces: [Option<[(TexId, u32, u32); 2]>; 4],
    quick_sync_faces: [Option<[(TexId, u32, u32); 2]>; 3],
    screen_console: QuickRow,
    /// Sync with the other consoles of the player (crate::sync): runs once linked.
    sync: Option<crate::sync::Syncer>,
    /// The code Link a Console shows while another console may type it.
    sync_code: Option<String>,
    sync_peers: Vec<crate::sync::conf::Peer>,
    sync_running: bool,
    sync_failed: bool,
    sync_was_playing: bool,
    /// What was hidden before a sync the shelves do not show yet: a game is out of them.
    unshown_sync: Option<slot_store::Visibility>,
    quick_kid_shelf_faces: Option<[(TexId, u32, u32); 2]>,
    quick_nickname_faces: Option<[(TexId, u32, u32); 2]>,
    quick_ra_faces: Option<[(TexId, u32, u32); 2]>,
    quick_boot_screen_faces: Option<[(TexId, u32, u32); 2]>,
    kid_faces: Vec<(TexId, u32, u32)>,
    kid_prompt: Option<KidMode>,
    save_question: Option<crate::save_question::SaveQuestion>,
    save_question_faces: Vec<(TexId, u32, u32)>,
    copies: Option<CopiesScreen>,
    copies_faces: Vec<(TexId, u32, u32)>,
    kid_unlocked: bool,
    kid_toast_due: bool,
    /// The game in the slot at start, off the child's one shelf.
    parents_game: Option<(Platform, String)>,
    kid_lock_on_close: bool,
    seated_platform: Option<Platform>,
    kid_icon_faces: Option<[(TexId, u32, u32); 2]>,
    pub romm: crate::romm::RommConf,
    quick_palette_faces: Option<[(TexId, u32, u32); 2]>,
    quick_bezel_faces: [Option<[(TexId, u32, u32); 2]>; 3],
    quick_overlay_faces: [Option<[(TexId, u32, u32); 2]>; 4],
    overlay_cache: std::sync::Mutex<Vec<OverlayScan>>,
    pub(crate) gamebit_theme_revision: u64,
    wallpaper_listing: std::sync::Mutex<crate::wallpaper::Listing>,
    game_bezel: Option<TexId>,
    bezel_column: Vec<u8>,
    in_game_menu: Option<QuickRow>,
    footer: f32,
    footer_row: Option<QuickRow>,
    states_from_menu: bool,
    menu_tap: Option<(Millis, Option<QuickRow>)>,
    tint_peek: Option<Millis>,
    sticker_face: Option<(TexId, u32, u32)>,
    ground: Option<TexId>,
    ground_w: u32,
    blur: Option<TexId>,
    wallpaper: Option<TexId>,
    random_wallpaper: Option<Option<String>>,
    shelf_wallpaper: Option<String>,
    collection_wallpaper: Option<String>,
    collection_pngs: Vec<String>,
    collection_shelves: crate::collection_shelves::CollectionShelves,
    collection_wall: collection_wall::CollectionWall,
    search: crate::search::Search,
    check: crate::check_games::CheckGames,
    /// A rescan came during an edit: the collections' shelves wait for its end.
    collections_stale: bool,
    battery_percent: slot_ui::Printed,
    bolt: Option<TexId>,
    hud_bolt: Option<TexId>,
    pub(crate) slot_faces: Option<(TexId, TexId)>,
    pub(crate) console_slot: slot_ui::ConsoleSlot,
    shelf_platform: slot_ui::Printed,
    shelf_title: slot_ui::Printed,
    /// The heights of the two faces above: a title in pixel mode can take two lines.
    shelf_platform_h: u32,
    shelf_title_h: u32,
    /// Why the game is where it is, under the title: none by name.
    shelf_reason: Option<(slot_ui::Printed, u32)>,
    shelf_header: Option<(TexId, u32, u32)>,
    shelf_list: Box<slot_ui::ShelfListFaces>,
    /// Boxed: the app is moved whole, on a stack it nearly fills.
    pub(crate) music: Box<crate::music::Music>,
    pub(crate) music_face: Option<TexId>,
    pub(crate) under_lid: crate::music::under_lid::UnderLid,
    name_pending: bool,
    slot_letter: Option<char>,
    shelf_named: Option<Millis>,
    shelf_clock: slot_ui::Printed,
    hud: Hud,
    screen: f32,
    blank_s: f32,
    lift: f32,
    sp_strip: Option<TexId>,
    eject_overlay: f32,
    panel: (u32, u32),
    /// BaseOS's name for the device (BASEOS_TARGET), when slot runs on one: `rg35xxh`...
    device: Option<String>,
    game_ready: bool,
    clock: f64,
    pub(crate) power: Option<Power>,
    pub(crate) lid: crate::lid_watch::LidWatch,
    pub(crate) lid_log: crate::lid_log::LidLog,
    dozed_at: Millis,
    woke_on_press: bool,
    autosave_at: Millis,
    habits: crate::habits::Habits,
    arrivals: Arrivals,
    habits_at: Millis,
    resume_at: Millis,
    loading: Option<LoadingMark>,
    marked: bool,
    playing_since: Option<Millis>,
    pending_save: Option<std::thread::JoinHandle<SaveTurn>>,
    slow_state: slow_state::SlowState,
    /// Minutes in a row the game's save changed.
    save_churns: u8,
    held_saves: Arc<HeldSaves>,
    held_states: Arc<crate::held_states::HeldStates>,
    /// The files the alarm named since it came on, already in the card log.
    alarm_files: Vec<String>,
    /// Since when the alarm says that a save is missing.
    missing_since: Option<Millis>,
    retry_saves_at: Millis,
    read_again_at: Millis,
    reading: Option<std::thread::JoinHandle<()>>,
    eject_write: Option<std::thread::JoinHandle<bool>>,
    /// What a core saved as it closed: written once the eject is, that has an older one.
    core_save_left: Vec<(CoreFile, Job)>,
    two_panels: bool,
    bottom_lit: Option<bool>,
    box_art: Option<BoxArtFaces>,
    ds_landed: Option<f64>,
    card_writes: Arc<crate::card_log::CardWrites>,
    resume_unread: bool,
    pub(crate) card_read_only: bool,
    pub(crate) card_out: bool,
    failing_names: crate::failing_names::FailingNames,
    card_check_at: Millis,
    battery_at: Millis,
    charge_at: Millis,
    headphones: bool,
    headphones_at: Millis,
    battery: Option<Battery>,
    last_led: Option<LedState>,
    powering_off: bool,
    radio: Box<dyn RadioJobs>,
    update_jobs: Box<dyn UpdateJobs>,
    art_jobs: Box<dyn ArtJobs>,
    romm_jobs: Box<dyn RommJobs>,
    romm_poll_at: Millis,
    romm_saves_at: Millis,
    romm_open: bool,
    romm_carts: Option<Vec<Cart>>,
    romm_gifts: Vec<(Platform, String)>,
    gifts: crate::romm::Gifts,
    mystery: mystery::Mystery,
    mystery_faces: [Vec<(TexId, u32, u32)>; 2],
    first_step: Option<first_steps::FirstStep>,
    first_step_deaf: Millis,
    first_step_faces: [Vec<(TexId, u32, u32)>; 2],
    unwrap_scene: Option<UnwrapScene>,
    unwrap_tex: Option<UnwrapTextures>,
    romm_note: Option<String>,
    /// Whether saves go to the server, once it said so.
    romm_saves: Option<bool>,
    romm_online: bool,
    /// An answer to the pairing is still wanted: neither here yet nor cancelled.
    romm_pairing: bool,
    /// The settings were not saved, and nobody was told yet.
    romm_unsaved: bool,
    pair_screen: PairScreen,
    pair_faces: Option<PairFaces>,
    fetch_art: Option<FetchArt>,
    pub(crate) wifi_held: bool,
    wifi_boot_blocked: bool,
    wifi_probe: Option<(PathBuf, Millis)>,
    core_stale: bool,
    studio_saving: Option<String>,
    studio_write: Option<(std::thread::JoinHandle<bool>, Box<crate::studio::Studio>)>,
    studio_hex: Option<(String, crate::studio_view::Style)>,
    wifi_wanted_at: Option<Millis>,
    wifi: Option<(crate::wifi::Wifi, std::time::Instant, Millis)>,
    joined_hidden: Option<(String, bool)>,
    wifi_bars: u8,
    wifi_faces: Option<[[slot_ui::NetFace; 4]; 2]>,
    wifi_sampled: Millis,
    wifi_scanning: bool,
    keyboard: Option<(slot_ui::Keyboard, KeyboardFor)>,
    keyboard_tex: Option<slot_ui::KeyboardTex>,
    net_lines: Vec<slot_ui::NetLine>,
    net_message: Option<slot_ui::NetFace>,
    net_icons: Option<slot_ui::NetIcons>,
    net_legends: Option<NetLegends>,
    forget_prompt: bool,
    forget_faces: Vec<(TexId, u32, u32)>,
    forgotten: Option<String>,
    collection_said: Option<(u64, String)>,
    studio_art: Option<crate::art::jobs::StudioArt>,
    studio_fetched: bool,
    studio_stale: usize,
    studio_session: u64,
    studio_tex: Option<StudioTex>,
    studio_chips: Option<(TexId, u32, u32)>,
    studio_text: std::collections::HashMap<(String, crate::studio_view::Style), (TexId, u32, u32)>,
    studio_legends: std::collections::HashMap<(crate::studio::Legend, bool, bool), (TexId, u32)>,
    studio_opened: Millis,
    studio_closing: Option<Millis>,
    studio_shelf_face: Option<TexId>,
    studio_shelf_under: [Option<TexId>; 2],
    studio_from: [f32; 4],
    studio_liner: Option<TexId>,
    studio_disc: Option<TexId>,
    studio_printer: Option<TexId>,
    studio_scene: Option<crate::studio::ApplyScene>,
    studio_writing: Option<f64>,
    studio_marker: Option<(bool, f64)>,
    studio_slips: Vec<crate::studio::Slip>,
    studio_prints: u32,
    studio_shuffled: f64,
    studio_picked: Option<(crate::studio::LabelKind, f64)>,
    studio_repeat: (Option<Btn>, Millis, u32),
    studio_applied: bool,
    studio: Option<crate::studio::Studio>,
    server: Option<ServerSession>,
    server_net: ServerNet,
    print_cues: Vec<Cue>,
    rescanned: bool,
    stale_labels: Vec<Cart>,
    fetch_landed: Vec<ArtLanded>,
    fetch_relabeled: usize,
    art_pending: usize,
    fetch_faces_required: bool,
    fetch_tex: Vec<(Platform, String, FetchTex)>,
    fetch_example_tex: Option<[(TexId, u32, u32); 2]>,
    fetch_legends: Option<[[(TexId, u32); 6]; 2]>,
    fetch_text: Vec<(TexId, u32, u32)>,
    fetch_paper: Option<TexId>,
    update: Option<UpdateState>,
    update_busy: bool,
    auto_update_at: Option<Millis>,
    auto_checking: bool,
    auto_offered: Vec<(Kind, String)>,
    update_at: Millis,
    update_sounded: bool,
    update_faces: Vec<(TexId, u32, u32)>,
    update_legends: Option<[[(TexId, u32); 3]; 2]>,
    update_scene: Option<UpdateScene>,
    update_picker: Option<CorePicker>,
    update_seat_at: Option<Millis>,
    update_offers: Vec<Release>,
    update_back: bool,
    update_sockets: Vec<TexId>,
    update_chips: Vec<TexId>,
    state_writer: crate::state_writer::StateWriter,
    shot_writer: crate::shot_writer::ShotWriter,
    shot_wanted: bool,
    last_shot: Option<i64>,
    shot_listing: Option<std::sync::mpsc::Receiver<Vec<ShotEntry>>>,
    has_states: bool,
    /// The ring holds a state: [`App::has_states`] without the moments slot keeps by itself.
    has_saves: bool,
    session_start: crate::session_start::SessionStart,
    has_shots: bool,
    shot_viewer: Option<ShotViewer>,
    delete_shot_faces: Vec<(TexId, u32, u32)>,
    shot_hint_faces: Vec<(TexId, u32)>,
    shot_opens: u64,
    shot_tick_face: Option<(TexId, u32, u32)>,
    delete_shot_text: Option<[(TexId, u32, u32); 2]>,
    has_guide: bool,
    /// Whether the game in front had one as the shelf's menu opened.
    shelf_has_guide: bool,
    guide_load: Option<guide_open::GuideLoad>,
    below: Option<guide_below::Below>,
    below_stamp: u64,
    guide_desk: guide_below::Desk,
    has_booklet: bool,
    /// Whether the game in front had one as the shelf's menu opened.
    shelf_has_booklet: bool,
    shelf_has_preview: bool,
    idle_tv: crate::idle_tv::IdleTv,
    has_description: bool,
    shelf_has_description: bool,
    /// The booklet open over the in-game menu, or from the shelf's, with its pages and their
    /// folder. A box has no booklet folder and opens with its first picture or instructions.
    booklet: Option<(slot_ui::Booklet, Vec<PathBuf>, Option<PathBuf>)>,
    /// The page of the buttons' sheet, over the menu of the game or of the shelf.
    button_sheet: Option<usize>,
    /// How to come back from the game in front, when slot is off while it runs.
    way_out: Option<Line>,
    button_sheet_faces: Option<crate::buttons_sheet::SheetFaces>,
    /// START and its word, over the bar.
    buttons_legend: Option<(TexId, u32)>,
    guide: Option<(Guide, Option<PathBuf>)>,
    guide_hint_faces: Vec<(TexId, u32)>,
    guide_help_face: Option<((TexId, u32, u32), TexId)>,
}

const FACE_AHEAD: i32 = 8;
const LETTER_REPEAT_MS: Option<Millis> = None;
const FACE_KEEP: i32 = 12;
/// What a CD case holds takes the room of four faces and a half.
const CASE_KEEP: i32 = FACE_KEEP - 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FaceWant {
    pub shelf: usize,
    pub index: usize,
    pub on_screen: bool,
    /// Its CD case may open: what it holds is wanted too.
    pub opens: bool,
}

/// A list to look every cart up in: as a `Vec`, a long one is gone through once a cart.
fn game_set(list: &[Recent]) -> HashSet<(Platform, &str)> {
    list.iter().map(|r| (r.platform, r.stem.as_str())).collect()
}

/// The label a cart leaves the studio with: its own, else the one a patched cart takes from
/// its original.
fn worn_label(root: &Path, cart: &Cart) -> Option<PathBuf> {
    let own = Some(crate::art::make::label_path(root, cart)).filter(|p| p.is_file());
    own.or_else(|| crate::patch::shelf::borrowed_label(cart).map(Path::to_path_buf))
}

fn retain_headers(carts: &[Cart]) {
    let roms: Vec<std::path::PathBuf> = carts.iter().map(|c| c.rom.clone()).collect();
    slot_store::header_index::retain(&roms);
}

fn shelves_of(carts: Vec<Cart>) -> Vec<(Rack, Shelf)> {
    let mut rows: Vec<(Rack, Vec<Cart>)> = [Rack::Recents, Rack::Favorites, Rack::Wall]
        .into_iter()
        .chain(Platform::ALL.iter().map(|p| Rack::Of(*p)))
        .chain([Rack::AllGames, Rack::Music])
        .map(|r| (r, Vec::new()))
        .collect();
    for cart in carts {
        if let Some((_, row)) = rows.iter_mut().find(|(r, _)| *r == Rack::Of(cart.platform)) {
            row.push(cart);
        }
    }
    rows.into_iter()
        .map(|(rack, carts)| (rack, Shelf::new(carts)))
        .collect()
}

/// The shelves in the wall's order (`collection_shelves::WALL_ORDER`), each part keeping its own.
fn sort_wall(shelves: &mut [(Rack, Shelf)]) {
    shelves.sort_by_key(|(rack, _)| crate::collection_shelves::wall_rank(rack.part()));
}

const SHELF_FALLBACK_WALLPAPER: &str = "default";

fn wallpaper_of_rack(rack: Rack, files: &[String]) -> Option<String> {
    std::iter::once(rack)
        .chain(rack.platform().map(|p| Rack::Of(p.hardware())))
        .map(|rack| rack.key())
        .chain(std::iter::once(SHELF_FALLBACK_WALLPAPER.to_owned()))
        .find_map(|key| {
            files
                .iter()
                .find(|file| {
                    file.rsplit_once('.')
                        .is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(&key))
                })
                .cloned()
        })
}

const PLACEHOLDER_BEZEL: [f32; 4] = [50.0 / 255.0, 205.0 / 255.0, 50.0 / 255.0, 1.0];

pub(crate) fn shift_down(draws: &mut [Draw], dy: f32) {
    if dy == 0.0 {
        return;
    }
    for draw in draws {
        match draw {
            Draw::Rect { y, .. }
            | Draw::Tex { y, .. }
            | Draw::Part { y, .. }
            | Draw::Turned { y, .. } => *y += dy,
            Draw::Quad { corners, .. } => {
                for c in corners {
                    c[1] += dy;
                }
            }
            Draw::Paper { pivot, .. } => pivot[1] += dy,
            Draw::Screen { rect, .. } => rect[1] += dy,
            Draw::Game | Draw::Shot { .. } | Draw::Capture => {}
        }
    }
}

/// When a save was made, as the console says a time. `None` from a clock that was never set.
fn save_date(utc: u64, zone: slot_store::Zone, clock_24h: bool) -> Option<String> {
    let utc = i64::try_from(utc).ok().filter(|t| *t >= CLOCK_FLOOR)?;
    let local = zone.local(utc);
    Some(format!("{} {}", &format_stamp(local)[..10], slot_ui::time_text(local, clock_24h)))
}

impl App {
    pub fn new(carts: Vec<Cart>) -> Self {
        let card_has_games = !carts.is_empty();
        let shelves = shelves_of(carts);
        let shelf_at = shelves
            .iter()
            .position(|(_, s)| !s.carts.is_empty())
            .unwrap_or(0);
        let held_saves: Arc<HeldSaves> = Arc::default();
        let state_writer = crate::state_writer::StateWriter::spawn_for(held_saves.clone());
        let card_writes = state_writer.card_writes();
        App {
            radio: radio_jobs(),
            update_jobs: no_update_jobs(),
            art_jobs: no_art_jobs(),
            romm_jobs: no_romm_jobs(),
            romm_poll_at: 0,
            romm_saves_at: 0,
            romm_open: false,
            romm_carts: None,
            romm_gifts: Vec::new(),
            gifts: crate::romm::Gifts::default(),
            mystery: mystery::Mystery::default(),
            mystery_faces: Default::default(),
            first_step: None,
            first_step_deaf: 0,
            first_step_faces: Default::default(),
            unwrap_scene: None,
            unwrap_tex: None,
            romm_note: None,
            romm_saves: None,
            romm_online: false,
            romm_pairing: false,
            romm_unsaved: false,
            pair_screen: PairScreen::Starting,
            pair_faces: None,
            fetch_art: None,
            wifi_held: false,
            wifi_boot_blocked: false,
            wifi_probe: None,
            core_stale: false,
            studio_saving: None,
            studio_write: None,
            studio_hex: None,
            wifi_wanted_at: None,
            wifi: None,
            joined_hidden: None,
            wifi_bars: 3,
            wifi_faces: None,
            wifi_sampled: 0,
            wifi_scanning: false,
            keyboard: None,
            keyboard_tex: None,
            net_lines: Vec::new(),
            net_message: None,
            net_icons: None,
            net_legends: None,
            forget_prompt: false,
            forget_faces: Vec::new(),
            forgotten: None,
            collection_said: None,
            studio_art: None,
            studio_fetched: false,
            studio_stale: 0,
            studio_session: 0,
            studio_tex: None,
            studio_chips: None,
            studio_text: Default::default(),
            studio_legends: Default::default(),
            studio_opened: 0,
            studio_closing: None,
            studio_shelf_face: None,
            studio_shelf_under: [None; 2],
            studio_from: [0.0; 4],
            studio_liner: None,
            studio_disc: None,
            studio_printer: None,
            studio_scene: None,
            studio_writing: None,
            studio_marker: None,
            studio_slips: Vec::new(),
            studio_prints: 0,
            studio_shuffled: f64::NEG_INFINITY,
            studio_picked: None,
            studio_repeat: (None, 0, 0),
            studio_applied: false,
            studio: None,
            server: None,
            server_net: ServerNet::default(),
            print_cues: Vec::new(),
            rescanned: false,
            stale_labels: Vec::new(),
            fetch_landed: Vec::new(),
            fetch_relabeled: 0,
            art_pending: 0,
            fetch_faces_required: false,
            fetch_tex: Vec::new(),
            fetch_example_tex: None,
            fetch_legends: None,
            fetch_text: Vec::new(),
            fetch_paper: None,
            update: None,
            update_busy: false,
            auto_update_at: None,
            auto_checking: false,
            auto_offered: Vec::new(),
            update_at: 0,
            update_sounded: false,
            update_faces: Vec::new(),
            update_legends: None,
            update_scene: None,
            update_picker: None,
            update_seat_at: None,
            update_offers: Vec::new(),
            update_back: false,
            update_sockets: Vec::new(),
            update_chips: Vec::new(),
            state_writer,
            shot_writer: crate::shot_writer::ShotWriter::spawn(card_writes.clone()),
            shot_wanted: false,
            last_shot: None,
            shot_listing: None,
            has_states: false,
            session_start: Default::default(),
            has_saves: false,
            has_shots: false,
            shot_viewer: None,
            delete_shot_faces: Vec::new(),
            shot_hint_faces: Vec::new(),
            has_guide: false,
            shelf_has_guide: false,
            guide_load: None,
            below: None,
            below_stamp: 0,
            guide_desk: Default::default(),
            has_booklet: false,
            shelf_has_booklet: false,
            shelf_has_preview: false,
            idle_tv: crate::idle_tv::IdleTv::default(),
            has_description: false,
            shelf_has_description: false,
            booklet: None,
            button_sheet: None,
            way_out: None,
            button_sheet_faces: None,
            buttons_legend: None,
            guide: None,
            guide_hint_faces: Vec::new(),
            guide_help_face: None,
            shot_opens: 0,
            shot_tick_face: None,
            delete_shot_text: None,
            phase: Phase::Shelf,
            shelves,
            shelf_at,
            orphaned: Vec::new(),
            play_held: None,
            draw_held: None,
            held_dir: None,
            refusal: None,
            refused_from: None,
            launch_notice: None,
            eased: 0,
            alert_face: None,
            shutdown_faces: Vec::new(),
            repair_faces: Vec::new(),
            core_picker: None,
            edit: None,
            visibility: slot_store::Visibility::default(),
            editing_visibility: false,
            card_has_games,
            empty_shelf_face: None,
            picking_faces: None,
            core_board_face: None,
            core_interior_face: None,
            core_lid_face: None,
            core_faces_for: None,
            core_socket_faces: Vec::new(),
            core_chip_faces: Vec::new(),
            core_blank_chip_face: None,
            core_gb_socket_faces: Vec::new(),
            core_gb_chip_faces: Vec::new(),
            core_gb_blank_chip_face: None,
            core_names: None,
            core_chip_shadow_face: None,
            core_legend_faces: [Vec::new(), Vec::new()],
            game_menu: None,
            link_sprites: None,
            link_shot: None,
            link_hardware: LinkKind::Cable,
            last_role: LinkRow::Host,
            link_choices: HashMap::new(),
            link_loaded: None,
            link_reload: None,
            reload: None,
            link_core: None,
            link_kind_once: None,
            invite_return: None,
            join_later: None,
            switch_back: false,
            reloading_back: false,
            joined_link: false,
            radio_bye: None,
            link_menu_faces: Vec::new(),
            link_linked_face: None,
            link_step_faces: Vec::new(),
            ra_host_face: None,
            link_fail_faces: Vec::new(),
            link_fail_wireless_faces: Vec::new(),
            link_fail_hint_faces: Vec::new(),
            link_legend_faces: Vec::new(),
            starting: None,
            link_transport: None,
            restarting: false,
            relaunching: false,
            drawn_colors: Default::default(),
            quiet: false,
            bag_start: Default::default(),
            outside_at: None,
            outside_saves: Default::default(),
            day_copy: None,
            nas_copy: Default::default(),
            last_copy: LastCopy::default(),
            repairing: false,
            repair_prompt: false,
            reset_prompt: None,
            reset_faces: Vec::new(),
            delete_prompt: false,
            delete_faces: Vec::new(),
            act_at: 0,
            root: None,
            state: SlotState::default(),
            left_stick: false,
            right_stick: false,
            controls: Controls::default(),
            game_controls: Default::default(),
            local_controls_console: false,
            ds_play: Default::default(),
            capture: None,
            capture_legend: None,
            binding_faces: HashMap::new(),
            carousel: CarouselKeys::default(),
            shortcuts: ShortcutKeys::default(),
            vol_before: Vec::new(),
            snapshot: None,
            core: Core::default(),
            colour_pending: None,
            palette_live: false,
            discs: None,
            disc_wanted: None,
            second_pad: Default::default(),
            tv: false,
            phone: Default::default(),
            headset: None,
            cheats_wanted: None,
            cheats: None,
            cheat_faces: Vec::new(),
            has_cheats: false,
            hardcore: Default::default(),
            notes: None,
            status_list: None,
            collections: Vec::new(),
            collection_list: None,
            kid_games: None,
            collection_faces: Default::default(),
            collection_options: None,
            delete_collection_faces: Vec::new(),
            moving_faces: None,
            statuses: GameStatuses::default(),
            tick_boxes: None,
            ach: Default::default(),
            ra: Default::default(),
            palette_pending: None,
            link_player: None,
            join_target: None,
            ble: crate::ble::ble(),
            ble_clock: Box::new(crate::ble::clock),
            ble_on: false,
            ble_warm: false,
            ble_warm_at: None,
            heard: HashMap::new(),
            first_heard: HashMap::new(),
            session: None,
            hosted: None,
            join_wait: None,
            ra_join: None,
            ra_refused: false,
            friend: None,
            friend_faces: Vec::new(),
            ra_bye: None,
            ra_reach: ra_join::reach(),
            ra_host: ra_join::serve(),
            facts: None,
            link_spawn: Box::new(LinkStarter::spawn_held),
            prejoin: None,
            invite: None,
            ignored: HashSet::new(),
            finder: None,
            looked: HashMap::new(),
            finding: None,
            kid_listening: false,
            kid_bios: None,
            invite_faces: None,
            platform: Platform::default(),
            named_core: false,
            video_mode: VideoMode::default(),
            game_screens: GameScreens::default(),
            profiles: Profiles::default(),
            tuned_table: crate::tuned::SHIPPED,
            tuned: Default::default(),
            link: None,
            sfx: None,
            polaroids: None,
            pending: None,
            kept_before_load_at: None,
            legend_faces: Vec::new(),
            protect_faces: None,
            undo_face: None,
            clock_faces: None,
            clock_legends: None,
            clock_title: None,
            quick_menu_faces: None,
            hollow_faces: Vec::new(),
            quick_clock_faces: None,
            quick_wallpaper_faces: None,
            quick_network_faces: None,
            quick_romm_faces: [None; 4],
            quick_sync_faces: [None; 3],
            screen_console: QuickRow::ScreenNes,
            sync: None,
            sync_code: None,
            sync_peers: Vec::new(),
            sync_running: false,
            sync_failed: false,
            sync_was_playing: false,
            unshown_sync: None,
            quick_kid_shelf_faces: None,
            quick_nickname_faces: None,
            quick_ra_faces: None,
            quick_boot_screen_faces: None,
            kid_faces: Vec::new(),
            kid_prompt: None,
            save_question: None,
            save_question_faces: Vec::new(),
            copies: None,
            copies_faces: Vec::new(),
            kid_unlocked: false,
            kid_toast_due: false,
            parents_game: None,
            kid_lock_on_close: false,
            seated_platform: None,
            kid_icon_faces: None,
            romm: crate::romm::RommConf::default(),
            quick_palette_faces: None,
            quick_bezel_faces: [None, None, None],
            quick_overlay_faces: [None; 4],
            overlay_cache: std::sync::Mutex::new(Vec::new()),
            gamebit_theme_revision: 0,
            wallpaper_listing: std::sync::Mutex::default(),
            game_bezel: None,
            bezel_column: Vec::new(),
            in_game_menu: None,
            footer: 0.0,
            footer_row: None,
            states_from_menu: false,
            menu_tap: None,
            tint_peek: None,
            sticker_face: None,
            ground: None,
            ground_w: OUT_W,
            blur: None,
            wallpaper: None,
            random_wallpaper: None,
            shelf_wallpaper: None,
            collection_wallpaper: None,
            collection_pngs: Vec::new(),
            collection_shelves: Default::default(),
            collection_wall: Default::default(),
            search: crate::search::Search::default(),
            check: crate::check_games::CheckGames::default(),
            collections_stale: false,
            battery_percent: slot_ui::Printed::default(),
            bolt: None,
            hud_bolt: None,
            slot_faces: None,
            console_slot: Default::default(),
            shelf_platform: slot_ui::Printed::default(),
            shelf_title: slot_ui::Printed::default(),
            shelf_platform_h: slot_ui::TITLE_LINE_H,
            shelf_title_h: slot_ui::TITLE_LINE_H,
            shelf_reason: None,
            shelf_header: None,
            shelf_list: Default::default(),
            music: Box::new(crate::music::Music::new(None)),
            music_face: None,
            under_lid: crate::music::under_lid::UnderLid::new(&run_dir(), "/proc/uptime".into()),
            name_pending: false,
            slot_letter: None,
            shelf_named: None,
            shelf_clock: slot_ui::Printed::default(),
            hud: Hud::new(),
            screen: 0.0,
            blank_s: 0.0,
            lift: 1.0,
            sp_strip: None,
            eject_overlay: 0.0,
            panel: (0, 0),
            device: None,
            game_ready: false,
            clock: 0.0,
            power: None,
            dozed_at: 0,
            lid: Default::default(),
            lid_log: Default::default(),
            woke_on_press: false,
            autosave_at: AUTOSAVE_MS,
            habits: crate::habits::Habits::default(),
            arrivals: Arrivals::default(),
            habits_at: AUTOSAVE_MS,
            resume_at: RESUME_MS,
            loading: None,
            marked: false,
            playing_since: None,
            pending_save: None,
            slow_state: Default::default(),
            save_churns: 0,
            held_saves,
            held_states: Arc::default(),
            alarm_files: Vec::new(),
            missing_since: None,
            retry_saves_at: 0,
            read_again_at: 0,
            reading: None,
            eject_write: None,
            core_save_left: Vec::new(),
            two_panels: false,
            bottom_lit: None,
            box_art: None,
            ds_landed: None,
            card_writes,
            resume_unread: false,
            card_read_only: false,
            card_out: false,
            failing_names: Default::default(),
            card_check_at: 0,
            battery_at: BATTERY_POLL_MS,
            charge_at: CHARGE_POLL_MS,
            headphones: false,
            headphones_at: 0,
            battery: None,
            last_led: None,
            powering_off: false,
        }
    }

    pub fn boot(root: &Path) -> Self {
        Self::boot_marked(root, LoadingMark::from_env())
    }

    pub fn boot_marked(root: &Path, loading: Option<LoadingMark>) -> Self {
        crate::root::ensure(root);
        crate::server::sweep_names(root);
        slot_store::header_index::load(root);
        crate::boot_time::mark("root");
        let carts = scan(root).unwrap_or_default();
        retain_headers(&carts);
        let mut carts = crate::patch::shelf::with_patches(root, carts);
        // A hidden game is on the card all the same: shown again, it is not new.
        let arrivals = Arrivals::note(root, &carts, slot_store::play_date(system_secs()));
        crate::boot_time::mark("scan");
        let visibility = slot_store::Visibility::load(root);
        let card_has_games = !carts.is_empty();
        carts.retain(|cart| !crate::patch::shelf::hidden(&visibility, cart));
        let mut app = App::new(carts);
        app.arrivals = arrivals;
        app.statuses = GameStatuses::read(root);
        app.collections = slot_store::read_collections(root);
        app.card_has_games = card_has_games;
        app.visibility = visibility;
        app.root = Some(root.to_path_buf());
        *app.music = crate::music::Music::new(Some(root));
        app.ach.start(root);
        app.ra.load(root);
        app.loading = loading;
        app.state = read_slot_state(root);
        app.hud.set_reduced_motion(app.state.reduced_motion);
        app.ask_readable();
        app.game_screens = GameScreens::load(root);
        app.profiles = Profiles::load(root);
        if let Err(e) = crate::tuned::take_back(root) {
            eprintln!("slot: psp: the settings of the last game stay for now: {e}");
        }
        slot_ui::i18n::set_lang(ui_lang(app.state.language));
        slot_ui::tone::set(app.state.menu_colors);
        app.drawn_colors = app.state.menu_colors;
        app.start_quiet();
        slot_store::set_default_snes_core(app.state.snes_core);
        slot_store::set_neo_geo_choice(app.state.neogeo_bios, app.state.neogeo_region);
        slot_store::set_game_language(app.state.game_language, app.state.language);
        let turbo_off = slot_store::legacy_turbo_off(root);
        app.install_wallpapers(root);
        let sync = crate::sync::conf::SyncConf::load(root);
        if sync.linked() && !sync.peers.is_empty() {
            app.sync_peers = sync.peers;
            app.start_sync();
        }
        tell_libc_the_zone(app.state.zone);
        app.romm = crate::romm::RommConf::load(root);
        app.gifts = crate::romm::Gifts::load(root);
        app.carousel = read_carousel(root);
        app.shortcuts = read_shortcuts(root);
        app.controls = read_controls(root);
        app.game_controls = crate::game_controls::GameControls::load(root);
        if turbo_off {
            app.turbo_off_moves_to_controls(root);
        }
        app.collection_pngs = crate::wallpaper::collection_list(root);
        app.restock_recents();
        app.restock_favorites();
        app.restock_all_games();
        app.read_habits(root);
        app.rescan_collections();
        app.install_collections();
        if let Some((at, i)) = app.remembered_seat() {
            app.shelf_at = at;
            app.shelves[at].1.select(i);
        } else if !app.shelves[RECENTS_AT].1.carts.is_empty() {
            app.shelf_at = RECENTS_AT;
        }
        let hidden = matches!(
            (app.state.shelf_mode, app.shelves[app.shelf_at].0),
            (ShelfMode::Collections, Rack::Of(_))
        );
        if hidden || app.shelf_is_hidden(app.shelves[app.shelf_at].0) {
            if let Some(to) = app.first_shelf() {
                app.shelf_at = to;
            } else {
                app.shelf_at = RECENTS_AT;
            }
        }
        if app.kid_one_shelf() {
            app.shelf_at = app.kid_shelf_at();
        }
        app.seat_wall();
        if app.state.clock_set {
            app.start();
        } else if !app.state.language_picked && !app.kid_locked() {
            app.phase = Phase::QuickMenu {
                row: match app.state.language {
                    Language::French => QuickRow::ChooseFrench,
                    Language::English => QuickRow::ChooseEnglish,
                },
            };
        } else {
            app.phase = clock_screen(system_secs(), &app.state, app.has_saved(), false);
        }
        app
    }

    fn start(&mut self) {
        let back = crate::outside_back::take(&run_dir(), self.root.as_deref());
        if let Some(root) = &self.root {
            self.outside_saves.back(&run_dir(), root);
        }
        if let Some(stem) = self.loading.as_ref().and_then(LoadingMark::left) {
            return self.start_after_a_crash(&stem);
        }
        let stem = self.state.cart.clone();
        let platform = self.state.cart_platform;
        let seated = stem.and_then(|stem| {
            let shelf = &self.shelf().carts;
            let here = shelf
                .iter()
                .position(|c| c.stem == stem && platform.is_none_or(|p| c.platform == p));
            here.map(|i| (self.shelf_at, i))
                .or_else(|| self.seat_of(&stem, platform))
        });
        // Off the child's one shelf, it is not theirs to go on with: it waits for the parent.
        let theirs = |(at, _): &(usize, usize)| !self.kid_one_shelf() || *at == self.kid_shelf_at();
        let (seated, waits) = match seated {
            Some(seat) if !theirs(&seat) => (None, Some(seat)),
            seat => (seat, None),
        };
        self.parents_game = waits.map(|(at, i)| {
            let cart = &self.shelves[at].1.carts[i];
            (cart.platform, cart.stem.clone())
        });
        self.phase = Phase::Shelf;
        match seated {
            Some((at, i)) => self.go_on_with(at, i),
            None => {
                self.state.cart = None;
                self.state.cart_platform = None;
                self.name_pending = true;
                if let Some(game) = back {
                    self.come_back(game);
                }
            }
        }
    }

    /// The game that was in the slot when the console went off, seated there again.
    fn go_on_with(&mut self, at: usize, i: usize) {
        self.shelf_at = at;
        self.shelf_mut().select(i);
        let mut next = crate::hardcore::Hardcore::default();
        next.launch(self.state.ra_hardcore);
        if self.state.resume_power_on && next.clean_launch(false) {
            self.state.cart = None;
            self.state.cart_platform = None;
            self.hud.toast(Toast::HardcoreFresh, self.now());
            return;
        }
        self.insert(!self.state.resume_power_on);
        if let Phase::Inserting { resumed, t, .. } = &mut self.phase {
            *resumed = true;
            *t = INSERT_S;
        } else {
            // The game can no longer start: it said why, and the shelf is shown as
            // with no game seated.
            self.state.cart = None;
            self.state.cart_platform = None;
            self.name_pending = true;
            self.land_for_kid();
        }
    }

    /// Back from a game played outside slot: it leaves the slot, on the shelf slot opens on.
    fn come_back(&mut self, game: Recent) {
        let here = |c: &Cart| c.platform == game.platform && c.stem == game.stem;
        let Some(i) = self.shelf().carts.iter().position(here) else {
            return;
        };
        self.shelf_mut().select(i);
        self.seated_platform = Some(game.platform);
        // A cart clicks as it starts to move: from 0 its click would be past already.
        let t = if self.case_in_hand() { 0.0 } else { -f32::MIN_POSITIVE };
        self.phase = Phase::Ejecting { cart: game.stem, t };
    }

    fn start_after_a_crash(&mut self, stem: &str) {
        eprintln!("slot: {stem} took slot down while it was loading, starting on the shelf");
        if let Some(mark) = &self.loading {
            mark.clear();
        }
        self.phase = Phase::Shelf;
        let platform = self
            .state
            .cart_platform
            .or_else(|| self.carts().find(|c| c.stem == stem).map(|c| c.platform));
        self.state.cart = None;
        self.state.cart_platform = None;
        self.name_pending = true;
        self.persist_soon();
        let (Some(root), Some(platform)) = (&self.root, platform) else {
            return;
        };
        let core = self
            .carts()
            .find(|cart| cart.platform == platform && cart.stem == stem)
            .map_or_else(
                || slot_store::core_for_platform(root, stem, platform, self.state.gb_core),
                |cart| cart.core(root, self.state.gb_core),
            );
        // The core it was opened on, Nestopia's fallback included, whose resume took slot down.
        let core = crate::core::installed(root, core);
        let ring = StateRing::new(root, platform, core, stem);
        match ring.retire_resume(&format_stamp(self.wall_secs())) {
            Ok(Some(to)) => eprintln!("slot: resume: moved {stem}'s state to {}", to.display()),
            Ok(None) => {}
            Err(e) => eprintln!("slot: resume: could not move {stem}'s state aside: {e}"),
        }
    }

    fn settle_loading_mark(&mut self) {
        if !self.marked {
            return;
        }
        let settled = match self.phase {
            Phase::Playing { .. } => {
                let since = *self.playing_since.get_or_insert(self.now());
                self.now().saturating_sub(since) >= SETTLED_MS
            }
            Phase::Shelf => true,
            _ => false,
        };
        if settled {
            self.clear_loading_mark();
        }
    }

    pub fn clear_loading_mark(&mut self) {
        if let Some(mark) = &self.loading {
            mark.clear();
        }
        self.marked = false;
        self.playing_since = None;
    }

    pub(crate) fn shelf(&self) -> &Shelf {
        &self.shelves[self.shelf_at].1
    }

    fn shelf_mut(&mut self) -> &mut Shelf {
        &mut self.shelves[self.shelf_at].1
    }

    pub(crate) fn switch_shelf(&mut self, by: i32) {
        let Some(to) = self.next_shelf(by) else {
            return;
        };
        self.land_on(to);
        self.note_shelf();
        self.seat_wall();
    }

    fn land_on(&mut self, to: usize) {
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.draw_held = None;
        self.shelf_at = to;
        self.shelf_platform = slot_ui::Printed::default();
        self.slot_letter = None;
        self.shelf_named = None;
        self.name_pending = true;
    }

    fn track_held_dir(&mut self, action: Action) {
        match action {
            Action::GbaDown(b @ (Btn::Up | Btn::Down | Btn::Left | Btn::Right)) => {
                if self.held_dir.map(|(held, ..)| held) != Some(b) {
                    self.held_dir = Some((b, self.now() + REPEAT_DELAY_MS, 0));
                }
            }
            Action::GbaDown(b @ (Btn::A | Btn::B | Btn::L1 | Btn::R1))
                if self.keyboard.is_some() =>
            {
                if self.held_dir.map(|(held, ..)| held) != Some(b) {
                    self.held_dir = Some((b, self.now() + REPEAT_DELAY_MS, 0));
                }
            }
            Action::GbaUp(b) if self.held_dir.is_some_and(|(held, ..)| held == b) => {
                self.held_dir = None;
            }
            _ => {}
        }
    }

    fn repeat_held_dir(&mut self) {
        let Some((btn, due, fired)) = self.held_dir else {
            return;
        };
        if self.now() < due {
            return;
        }
        if !self.repeats(btn) {
            self.held_dir = None;
            return;
        }
        let gap = match LETTER_REPEAT_MS {
            Some(ms) if self.jumps_letters(btn) => ms,
            _ => repeat_gap(fired),
        };
        self.held_dir = Some((btn, self.now() + gap, fired + 1));
        self.apply(Action::GbaDown(btn));
    }

    fn jumps_letters(&self, btn: Btn) -> bool {
        let letters = match self.in_list() {
            true => [Btn::Left, Btn::Right],
            false => [Btn::Up, Btn::Down],
        };
        letters.contains(&btn)
            && !self.grid_shown()
            && matches!(self.phase, Phase::Shelf)
            && !self.on_music()
            && !self.on_collection_wall()
            && self.core_picker.is_none()
            && self.studio.is_none()
            && self.keyboard.is_none()
            && self.game_menu.is_none()
    }

    fn repeats(&self, btn: Btn) -> bool {
        let vertical = matches!(btn, Btn::Up | Btn::Down);
        let direction = vertical || matches!(btn, Btn::Left | Btn::Right);
        if let Some((kb, _)) = &self.keyboard {
            return !kb.help() && (btn != Btn::A || kb.on_delete());
        }
        if !direction {
            return false;
        }
        if self.booklet.is_some() || self.guide.is_some() {
            return true;
        }
        if self.game_menu.is_some() {
            return false;
        }
        if self.studio.is_some() {
            return true;
        }
        match self.phase {
            Phase::SetClock { .. } => true,
            Phase::QuickMenu { .. } => vertical,
            Phase::Shelf => {
                (vertical || self.on_music() || self.on_collection_wall() || self.moving() || self.in_list() || self.grid_shown())
                    && self.core_picker.is_none()
            }
            Phase::Polaroids { .. } => match self.shot_viewer.as_ref().map(ShotViewer::mode) {
                Some(ShotMode::Grid) => true,
                Some(ShotMode::Zoomed) => false,
                _ => !vertical,
            },
            Phase::Playing { .. } => vertical && self.in_game_menu.is_some(),
            _ => false,
        }
    }

    fn jump_letter(&mut self, dir: i32) {
        let before = self.shelf().index;
        match dir > 0 {
            true => self.shelf_mut().jump_next_letter(),
            false => self.shelf_mut().jump_prev_letter(),
        }
        // The list shows where it went: the slot has nothing to say.
        if self.shelf().index == before || self.in_list() {
            return;
        }
        let Some(letter) = self.selected_cart().map(|c| slot_store::initial(c.name())) else {
            return;
        };
        if self.slot_letter != Some(letter) {
            self.shelf_platform = slot_ui::Printed::default();
        }
        self.slot_letter = Some(letter);
        self.shelf_named = None;
        self.name_pending = true;
    }

    fn slot_name_alpha(&self) -> f32 {
        let Some(at) = self.shelf_named else {
            return 0.0;
        };
        let t = self.now().saturating_sub(at);
        // The pixel style changes at once: no half-faded letters.
        match t < SLOT_NAME_IN_MS + SLOT_NAME_HOLD_MS {
            true => SLOT_NAME_ALPHA,
            false => 0.0,
        }
    }

    fn next_shelf(&self, by: i32) -> Option<usize> {
        self.shelves_past(by).next()
    }

    /// The shelves the row goes to from here, the nearest first.
    fn shelves_past(&self, by: i32) -> impl Iterator<Item = usize> + '_ {
        let n = self.shelves.len() as i32;
        let from = self.row_seat(self.shelf_at) as i32;
        (1..n)
            .map(move |step| (from + by * step).rem_euclid(n) as usize)
            .filter_map(|at| self.row_target(at))
    }

    fn row_seat(&self, at: usize) -> usize {
        match (self.state.shelf_mode, self.shelves[at].0) {
            (_, Rack::Favorites | Rack::Collection(_)) if self.wall_there() => self.rack_at(Rack::Wall).unwrap_or(at),
            (ShelfMode::All, Rack::Collection(_)) => FAVORITES_AT,
            (_, Rack::Of(Platform::Gbav)) => self.rack_at(Rack::Of(Platform::Gba)).unwrap_or(at),
            _ => at,
        }
    }

    fn row_target(&self, at: usize) -> Option<usize> {
        let (rack, shelf) = &self.shelves[at];
        if self.kid_one_shelf() {
            return (at == self.kid_shelf_at()).then_some(at);
        }
        // GBA's seat leads to GBA Video too: video_landing leaves out the hidden one of the two.
        if *rack != Rack::Of(Platform::Gba) && self.shelf_is_hidden(*rack) {
            return None;
        }
        match (self.state.shelf_mode, rack) {
            (_, Rack::AllGames) => None,
            // Nothing to pick there: an edit passes it by.
            (_, Rack::Music) => (self.music.there() && self.edit.is_none()).then_some(at),
            (_, Rack::Wall) => self.wall_there().then_some(at),
            // They open from the wall.
            (_, Rack::Favorites | Rack::Collection(_)) if self.wall_there() => None,
            (ShelfMode::All, Rack::Collection(_)) => None,
            (ShelfMode::All, Rack::Favorites) => self.stack_landing(),
            (ShelfMode::Collections, Rack::Of(_)) if !self.shows_systems() => None,
            (_, Rack::Of(Platform::Gbav)) => None,
            (_, Rack::Of(Platform::Gba)) => self.video_landing(),
            _ => (!shelf.carts.is_empty()).then_some(at),
        }
    }

    fn rack_at(&self, rack: Rack) -> Option<usize> {
        self.shelves.iter().position(|(r, _)| *r == rack)
    }

    fn video_stack(&self) -> Vec<usize> {
        [Platform::Gba, Platform::Gbav]
            .into_iter()
            .filter_map(|p| self.rack_at(Rack::Of(p)))
            .filter(|&at| {
                let (rack, shelf) = &self.shelves[at];
                !self.shelf_is_hidden(*rack) && !shelf.carts.is_empty()
            })
            .collect()
    }

    fn video_landing(&self) -> Option<usize> {
        let stack = self.video_stack();
        let want = Rack::Of(match self.state.gba_video {
            true => Platform::Gbav,
            false => Platform::Gba,
        });
        stack
            .iter()
            .copied()
            .find(|&at| self.shelves[at].0 == want)
            .or(stack.first().copied())
    }

    fn shows_systems(&self) -> bool {
        matches!(self.edit, Some(crate::editing::Edit::Selecting { .. }))
    }

    fn rack_key(&self, rack: Rack) -> String {
        match rack {
            Rack::Collection(i) => self.collection_shelves.shelf(i).map_or_else(|| rack.key(), |s| collection_key(&s.name)),
            rack => rack.key(),
        }
    }

    /// On the music player's shelf, which stands as long as its folder does.
    pub(crate) fn on_music(&self) -> bool {
        self.shelves[self.shelf_at].0 == Rack::Music && self.music.there()
    }

    fn on_collection(&self) -> bool {
        matches!(self.shelves[self.shelf_at].0, Rack::Collection(_))
    }

    fn shelf_is_hidden(&self, rack: Rack) -> bool {
        self.kept_from_child(rack)
            || !self.editing_visibility && self.visibility.has_hidden_shelves()
                && self.visibility.shelf_hidden(&self.rack_key(rack))
    }

    /// The shelves of the collections are the parent's. One of them can still be the child's one shelf.
    fn kept_from_child(&self, rack: Rack) -> bool {
        matches!(rack, Rack::Collection(_) | Rack::Wall) && self.kid_locked() && self.state.kid_mode == KidMode::Shelves
    }

    fn rack_name(&self, rack: Rack) -> &str {
        match rack {
            Rack::Collection(i) => self.collection_shelves.shelf(i).map_or("", |s| s.name.as_str()),
            rack => rack.name(),
        }
    }

    fn stack(&self) -> Vec<usize> {
        self.shelves
            .iter()
            .enumerate()
            .filter(|(_, (r, s))| {
                matches!(r, Rack::Favorites | Rack::Collection(_))
                    && !self.shelf_is_hidden(*r)
                    && !s.carts.is_empty()
            })
            .map(|(at, _)| at)
            .collect()
    }

    fn stack_landing(&self) -> Option<usize> {
        let stack = self.stack();
        let want = self.state.collection.as_deref();
        stack
            .iter()
            .copied()
            .find(|&at| match self.shelves[at].0 {
                rack @ Rack::Collection(_) => want == Some(self.rack_key(rack).as_str()),
                _ => want.is_none(),
            })
            .or(stack.first().copied())
    }

    fn flip_stack(&mut self, by: i32) {
        if let Some(to) = self.next_in_stack(by) {
            self.land_on(to);
            self.note_shelf();
        }
    }

    fn next_in_stack(&self, by: i32) -> Option<usize> {
        let stack = match self.shelves[self.shelf_at].0 {
            Rack::Of(Platform::Gba | Platform::Gbav) => self.video_stack(),
            _ if self.wall_there() => self.stack(),
            _ if self.state.shelf_mode != ShelfMode::All => return None,
            _ => self.stack(),
        };
        let pos = stack.iter().position(|&at| at == self.shelf_at)?;
        (stack.len() > 1).then(|| stack[(pos as i32 + by).rem_euclid(stack.len() as i32) as usize])
    }

    /// The first with a game to show. Never the music: only the player goes there.
    fn first_shelf(&self) -> Option<usize> {
        (0..self.shelves.len())
            .filter_map(|at| self.row_target(at))
            .find(|at| self.shelves[*at].0 != Rack::Music)
    }

    fn fallback_shelf(&self) -> usize {
        if let Some(wall) = self.wall_above() {
            return wall;
        }
        let on_stack = matches!(
            self.shelves[self.shelf_at].0,
            Rack::Favorites | Rack::Collection(_)
        );
        if on_stack && self.state.shelf_mode == ShelfMode::All {
            if let Some(at) = self.stack_landing() {
                return at;
            }
        }
        // GBA and GBA Video share a seat in the row: the one left is not past it, but on it.
        // Not the music either: the player was among the games.
        self.shelves_past(1)
            .find(|at| self.shelves[*at].0 != Rack::Music)
            .or_else(|| self.row_target(self.row_seat(self.shelf_at)))
            .unwrap_or(0)
    }

    fn set_shelf_mode(&mut self, mode: ShelfMode) {
        self.state.shelf_mode = mode;
        let here = self.shelf_at;
        let stays = match (mode, self.shelves[here].0) {
            (ShelfMode::Collections, Rack::Of(_)) => false,
            (_, Rack::Music) => self.music.there(),
            (_, Rack::Wall) => self.wall_there(),
            _ => !self.shelves[here].1.carts.is_empty(),
        };
        if !stays {
            if let Some(to) = self.first_shelf() {
                self.land_on(to);
            }
        }
        self.remember_shelf();
        self.persist();
    }

    /// The games the card has, counted in the list of collections.
    fn rescan_collections(&mut self) {
        let carts = self
            .shelves
            .iter()
            .filter(|(r, _)| r.platform().is_some())
            .flat_map(|(_, shelf)| shelf.carts.iter());
        self.collection_shelves.rescan(carts);
    }

    /// The collections' shelves put up again, after a change or a rescan. A shelf that stays keeps its place in the row of games.
    fn install_collections(&mut self) {
        let keep = self.rack_key(self.shelves[self.shelf_at].0);
        let was_collection = matches!(self.shelves[self.shelf_at].0, Rack::Collection(_));
        let old_keys: Vec<String> = self.collection_shelves.shelves().iter().map(|s| collection_key(&s.name)).collect();
        let mut kept = Vec::new();
        let mut old: Vec<(String, Shelf)> = Vec::new();
        for (rack, shelf) in std::mem::take(&mut self.shelves) {
            match rack {
                Rack::Collection(i) => old.push((old_keys.get(i).cloned().unwrap_or_default(), shelf)),
                _ => kept.push((rack, shelf)),
            }
        }
        let fresh: Vec<String> = self
            .collection_shelves
            .build(&self.collections)
            .iter()
            .map(|s| collection_key(&s.name))
            .collect();
        for (i, key) in fresh.iter().enumerate() {
            let shelf = match old.iter().position(|(k, _)| k == key) {
                Some(at) => old.remove(at).1,
                None => kept[FAVORITES_AT].1.empty_like(),
            };
            kept.push((Rack::Collection(i), shelf));
        }
        for (_, mut shelf) in old {
            self.orphaned.extend(shelf.restock(Vec::new()));
        }
        sort_wall(&mut kept);
        self.shelves = kept;
        let found = (0..self.shelves.len()).find(|&at| self.rack_key(self.shelves[at].0) == keep);
        self.shelf_at = found.unwrap_or(RECENTS_AT);
        self.restock_collections();
        let gone = found.is_none() || self.shelf().carts.is_empty();
        if was_collection && gone {
            self.shelf_at = self.fallback_shelf();
        }
        self.forget_gone_views();
    }

    fn restock_collections(&mut self) {
        let index: std::collections::HashMap<(Platform, &str), &Cart> =
            self.carts().map(|c| ((c.platform, c.stem.as_str()), c)).collect();
        let stocks: Vec<Vec<Cart>> = self
            .collection_shelves
            .shelves()
            .iter()
            .map(|shelf| {
                shelf
                    .games
                    .iter()
                    .filter_map(|g| index.get(&(g.platform, g.stem.as_str())).map(|c| (*c).clone()))
                    .collect()
            })
            .collect();
        for (i, carts) in stocks.into_iter().enumerate() {
            let Some(at) = self.rack_at(Rack::Collection(i)) else {
                continue;
            };
            let stocked = &self.shelves[at].1.carts;
            let same = stocked.len() == carts.len()
                && stocked
                    .iter()
                    .zip(&carts)
                    .all(|(a, b)| a.platform == b.platform && a.stem == b.stem);
            if same {
                continue;
            }
            // The cursor stays where it was (a game taken out of the collection).
            let was = self.shelves[at].1.index;
            self.restock(at, carts);
            let shelf = &mut self.shelves[at].1;
            if !shelf.carts.is_empty() {
                shelf.select(was.min(shelf.carts.len() - 1));
            }
        }
        self.shut_all_games();
        self.mark_hearts();
    }

    pub(crate) fn say_collection(&mut self, text: String) {
        let generation = self.collection_said.as_ref().map_or(0, |(g, _)| *g) + 1;
        let now = self.now();
        self.hud.toast_saying(Toast::Collection, &text, now);
        self.collection_said = Some((generation, text));
    }

    pub fn collection_said(&self) -> Option<(u64, &str)> {
        self.collection_said
            .as_ref()
            .map(|(g, text)| (*g, text.as_str()))
    }

    fn selected_game(&self) -> Option<Recent> {
        self.shelf().carts.get(self.shelf().index).map(|c| Recent {
            platform: c.platform,
            stem: c.stem.clone(),
        })
    }

    pub fn edit(&self) -> Option<&crate::editing::Edit> {
        self.edit.as_ref()
    }

    fn here(&self) -> crate::editing::Seat {
        crate::editing::Seat {
            shelf: self.shelf_at,
            index: self.shelf().index,
        }
    }

    fn sit(&mut self, seat: crate::editing::Seat) {
        if self.shelf_at != seat.shelf {
            self.land_on(seat.shelf);
        }
        let shelf = self.shelf_mut();
        if seat.index < shelf.carts.len() {
            shelf.select(seat.index);
        }
    }

    fn edit_input(&mut self, action: Action, now: Millis) {
        match self.moving() {
            true => self.moving_input(action),
            false => self.selecting_input(action, now),
        }
    }

    fn selecting_input(&mut self, action: Action, now: Millis) {
        match action {
            Action::SelectTap if self.editing_visibility => self.end_edit(),
            Action::SelectTap if !self.kid_locked() => self.open_visibility(),
            Action::ForgetRecent if self.editing_visibility => self.change_game_visibility(true),
            Action::Favorite | Action::FavoriteHold if self.editing_visibility => {
                self.change_game_visibility(false)
            }
            Action::GbaDown(Btn::Start) if self.editing_visibility => self.toggle_shelf_visibility(),
            Action::GbaDown(Btn::A) => {
                if let (Some(game), Some(edit)) = (self.selected_game(), self.edit.as_mut()) {
                    edit.toggle(game);
                }
            }
            Action::GbaDown(Btn::B) => self.end_edit(),
            Action::PreviousShelf => self.switch_shelf(-1),
            Action::NextShelf => self.switch_shelf(1),
            Action::PreviousCollection => self.flip_stack(-1),
            Action::NextCollection => self.flip_stack(1),
            Action::GbaDown(Btn::Up) => self.jump_letter(-1),
            Action::GbaDown(Btn::Down) => self.jump_letter(1),
            Action::ShelfLeft | Action::GbaDown(Btn::Left) => self.shelf_mut().hold_left(now),
            Action::ShelfRight | Action::GbaDown(Btn::Right) => self.shelf_mut().hold_right(now),
            _ => {}
        }
    }

    fn open_visibility(&mut self) {
        self.editing_visibility = true;
        if self.visibility.has_hidden_games() {
            self.reload_visibility_shelves();
        }
        // From an empty wall, straight to a shelf to show again.
        if self.shelf().carts.is_empty() {
            self.land_on(self.fallback_shelf());
        }
        self.say_visibility("Visibility");
    }

    fn reload_visibility_shelves(&mut self) {
        if let Some(carts) = self.root().and_then(|root| scan(root).ok()) {
            self.rebuild_shelves(carts);
        }
    }

    fn active_visibility_shelf(&self) -> Option<String> {
        let rack = self.shelves[self.shelf_at].0;
        matches!(rack, Rack::Of(_)).then(|| self.rack_key(rack))
    }

    fn say_visibility(&mut self, text: &str) {
        self.say_collection(slot_ui::i18n::tr(text).into_owned());
    }

    fn save_visibility(&mut self, mut updated: slot_store::Visibility) -> bool {
        if updated == self.visibility {
            return false;
        }
        if let Some(root) = self.root() {
            // Written over a file that does not read: the games it hid were not shown again.
            if slot_store::Visibility::reload(root).is_none() {
                crate::sync::forget_hidden(root);
            }
            let result = updated.save_changes(&self.visibility, root).map(|now| updated = now);
            self.card_writes.wrote("visibility", &result);
            if let Err(error) = result {
                eprintln!("slot: visibility: {error}");
                return false;
            }
        }
        self.visibility = updated;
        true
    }

    fn change_game_visibility(&mut self, hidden: bool) {
        let Some(crate::editing::Edit::Selecting { checked, .. }) = &self.edit else {
            return;
        };
        let mut updated = self.visibility.clone();
        for game in checked {
            updated.set_game(game, hidden);
        }
        if hidden && !self.shows_a_shelf(&updated) {
            return self.say_visibility("Keep one shelf visible");
        }
        if self.save_visibility(updated) {
            self.edit = Some(crate::editing::Edit::selecting());
            self.say_visibility(if hidden { "Games hidden" } else { "Games shown" });
        }
    }

    /// Whether a shelf with a game to show is left under `visibility`, with every shelf on the
    /// wall.
    fn shows_a_shelf(&self, visibility: &slot_store::Visibility) -> bool {
        self.shelves.iter().any(|(rack, shelf)| {
            let shown = |c: &Cart| !crate::patch::shelf::hidden(visibility, c);
            *rack != Rack::AllGames
                && !visibility.shelf_hidden(&self.rack_key(*rack))
                && shelf.carts.iter().any(shown)
        })
    }

    /// Why the wall has no game on it, when it has none and there is something to do about it.
    pub fn empty_shelf(&self) -> Option<EmptyShelf> {
        if !self.shelf().carts.is_empty() || self.on_music() || self.wall_shown() {
            return None;
        }
        if !self.card_has_games {
            return Some(EmptyShelf::NoGames);
        }
        if self.kid_one_shelf() && self.kid_shelf_gone() {
            return Some(if self.kid_picked() { EmptyShelf::NoKidGames } else { EmptyShelf::KidShelfGone });
        }
        if self.editing_visibility {
            return None;
        }
        if !self.shows_a_shelf(&self.visibility) {
            return Some(EmptyShelf::AllHidden);
        }
        (self.state.shelf_mode == ShelfMode::Collections).then_some(EmptyShelf::NoCollections)
    }

    pub fn empty_shelf_words(&self) -> Option<&'static [&'static str]> {
        self.empty_shelf().map(|why| why.words(self.kid_locked()))
    }

    pub fn set_empty_shelf_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.empty_shelf_face = face;
    }

    fn toggle_shelf_visibility(&mut self) {
        let Some(key) = self.active_visibility_shelf() else {
            return;
        };
        let hidden = !self.visibility.shelf_hidden(&key);
        let mut updated = self.visibility.clone();
        updated.set_shelf(&key, hidden);
        if hidden && !self.shows_a_shelf(&updated) {
            return self.say_visibility("Keep one shelf visible");
        }
        if self.save_visibility(updated) {
            self.say_visibility(if hidden { "Shelf hidden" } else { "Shelf shown" });
        }
    }

    fn end_edit(&mut self) {
        self.edit = None;
        let visibility = std::mem::take(&mut self.editing_visibility);
        if visibility && self.visibility.has_hidden_games() {
            self.reload_visibility_shelves();
        }
        self.arrange_shelves();
        if std::mem::take(&mut self.collections_stale) {
            self.rescan_collections();
            self.install_collections();
        }
        if visibility && self.shelf_is_hidden(self.shelves[self.shelf_at].0) {
            self.land_on(self.fallback_shelf());
        }
        let hidden = matches!(
            (self.state.shelf_mode, self.shelves[self.shelf_at].0),
            (ShelfMode::Collections, Rack::Of(_))
        );
        if hidden {
            let to = self.first_shelf();
            if let Some(to) = to {
                self.land_on(to);
            }
        }
        if visibility {
            self.note_shelf();
        }
    }

    pub fn shelf_key(&self) -> String {
        self.rack_key(self.shelves[self.shelf_at].0)
    }

    pub fn shelf_stems(&self) -> Vec<&str> {
        self.shelf().carts.iter().map(|c| c.stem.as_str()).collect()
    }

    fn remembered_seat(&self) -> Option<(usize, usize)> {
        let key = self.state.shelf.as_deref()?;
        if key == collection_wall::WALL_KEY && self.wall_there() {
            return self.rack_at(Rack::Wall).map(|at| (at, 0));
        }
        let cart = self.state.shelf_cart.as_ref()?;
        let at = self
            .shelves
            .iter()
            .position(|(r, _)| self.rack_key(*r) == key)?;
        if self.shelf_is_hidden(self.shelves[at].0) {
            return None;
        }
        let i = self.shelves[at]
            .1
            .carts
            .iter()
            .position(|c| c.platform == cart.platform && c.stem == cart.stem)?;
        Some((at, i))
    }

    fn note_shelf(&mut self) {
        self.note_collection();
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return self.persist_soon();
        };
        self.state.shelf_cart = Some(Recent {
            platform: cart.platform,
            stem: cart.stem.clone(),
        });
        self.state.shelf = Some(self.rack_key(self.shelves[self.shelf_at].0));
        self.persist_soon();
    }

    fn note_collection(&mut self) {
        self.state.gba_video = match self.shelves[self.shelf_at].0 {
            Rack::Of(Platform::Gba) => false,
            Rack::Of(Platform::Gbav) => true,
            _ => self.state.gba_video,
        };
        self.state.collection = match self.shelves[self.shelf_at].0 {
            rack @ Rack::Collection(_) => Some(self.rack_key(rack)),
            Rack::Favorites => None,
            Rack::Wall => return self.state.shelf = Some(collection_wall::WALL_KEY.into()),
            _ => return,
        };
    }

    fn remember_shelf(&mut self) {
        self.note_collection();
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        self.state.shelf_cart = Some(Recent {
            platform: cart.platform,
            stem: cart.stem.clone(),
        });
        self.state.shelf = Some(self.rack_key(self.shelves[self.shelf_at].0));
        self.persist();
    }

    fn seat_of(&self, stem: &str, platform: Option<Platform>) -> Option<(usize, usize)> {
        self.shelves
            .iter()
            .enumerate()
            .filter(|(_, (r, _))| {
                !self.shelf_is_hidden(*r)
                    && platform.is_none_or(|want| r.platform().is_none_or(|p| p == want))
            })
            .find_map(|(at, (_, shelf))| {
                shelf
                    .carts
                    .iter()
                    .position(|c| c.stem == stem && platform.is_none_or(|p| c.platform == p))
                    .map(|i| (at, i))
            })
    }

    pub fn confirm_clock(&mut self) {
        let Phase::SetClock {
            picker,
            seed,
            from_menu,
        } = &self.phase
        else {
            return;
        };
        let network_time = picker.network_time();
        let moved = match network_time {
            Some(true) => 0,
            _ => picker.secs() - *seed,
        };
        let (zone, clock_24h, from_menu) = (picker.zone(), picker.clock_24h(), *from_menu);
        let utc = self.utc_secs() + moved;
        let network_time = network_time.unwrap_or(self.state.network_time);
        if let Some(power) = &mut self.power {
            power.set_clock(utc);
            if network_time != self.state.network_time {
                power.set_network_time(network_time);
            }
        }
        self.state.zone = zone;
        tell_libc_the_zone(zone);
        self.state.clock_24h = clock_24h;
        self.state.network_time = network_time;
        let first = !std::mem::replace(&mut self.state.clock_set, true) && !self.kid_locked();
        self.persist();
        if from_menu {
            self.phase = Phase::QuickMenu {
                row: QuickRow::DateTime,
            };
        } else {
            self.start();
            if first {
                self.begin_first_steps();
            }
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub(crate) fn zone(&self) -> slot_store::Zone {
        self.state.zone
    }

    pub fn wall_secs(&self) -> i64 {
        self.state.zone.local(self.utc_secs())
    }

    pub fn clock_24h(&self) -> bool {
        self.state.clock_24h
    }

    fn utc_secs(&self) -> i64 {
        self.power.as_ref().map_or_else(system_secs, |p| p.now())
    }

    pub fn picker(&self) -> Option<&ClockPicker> {
        match &self.phase {
            Phase::SetClock { picker, .. } => Some(picker),
            _ => None,
        }
    }

    pub fn quick_menu(&self) -> Option<QuickRow> {
        match self.phase {
            Phase::QuickMenu { row } => Some(row),
            _ => None,
        }
    }

    pub fn in_game_menu(&self) -> Option<QuickRow> {
        self.in_game_menu
    }

    fn game_screen_cart(&self) -> Option<&Cart> {
        self.seated_cart().or_else(|| self.selected_cart())
    }

    fn game_shader_choices(&self, platform: Platform) -> &[Shader] {
        match platform.hardware() {
            Platform::Gba => self.gba_shaders(),
            Platform::Gb | Platform::Gbc => &Shader::GB,
            Platform::Psp if self.ppsspp_ready() => &[Shader::Off, Shader::Lcd, Shader::LcdPsp],
            p if p.is_console() => &Shader::CONSOLE,
            _ => &[Shader::Off],
        }
    }

    fn game_shader_for(&self, cart: &Cart, shader: Option<Shader>) -> Shader {
        let shader = shader.unwrap_or_else(|| self.default_shader(cart.platform));
        if cart.platform.hardware() == Platform::Gba && !self.gba_shaders().contains(&shader) {
            self.gba_shader()
        } else {
            shader
        }
    }

    fn profile_choices(&self, platform: Platform) -> &'static [Profile] {
        match platform == Platform::Psp && self.ppsspp_ready() {
            true => &[Profile::Off],
            false => Profile::choices(platform),
        }
    }

    /// The picture profile of `cart`: its own, else its console's.
    fn profile_of(&self, cart: &Cart) -> Profile {
        let profile = self.profiles.game(cart);
        // Asked at each frame: the card is only looked at for a PSP game that is not in the slot.
        // One that is plays on slot's own core.
        let outside = profile != Profile::Off
            && cart.platform == Platform::Psp
            && self.seated_cart().is_none()
            && self.ppsspp_ready();
        match outside {
            true => Profile::Off,
            false => profile,
        }
    }

    /// The filter of `cart`: the one chosen for this game, else its profile's, else its console's.
    fn game_shader(&self, cart: &Cart) -> Shader {
        self.game_shader_for(cart, self.over_console_shader(cart))
    }

    fn over_console_shader(&self, cart: &Cart) -> Option<Shader> {
        let own = self.game_screens.get(cart).shader;
        own.or_else(|| self.profile_of(cart).shader(cart.platform))
    }

    /// The console whose profile `row` sets.
    fn profile_row(&self, row: QuickRow) -> Option<Platform> {
        match row {
            QuickRow::GbaProfile => Some(Platform::Gba),
            QuickRow::GbcProfile => Some(Platform::Gbc),
            QuickRow::GbProfile => Some(Platform::Gb),
            QuickRow::ConsoleProfile => self.screen_console.screen_console(),
            _ => None,
        }
    }

    /// The rows of the console pages a profile has taken over, and the profile's own where it
    /// would change nothing.
    fn hide_profile_rows(&self, hidden: &mut Vec<QuickRow>) {
        for (row, shader, bezel) in [
            (QuickRow::GbaProfile, QuickRow::GbaShader, Some(QuickRow::GbaBezel)),
            (QuickRow::GbcProfile, QuickRow::GbcShader, Some(QuickRow::GbcBezel)),
            (QuickRow::GbProfile, QuickRow::GbShader, Some(QuickRow::GbBezel)),
            (QuickRow::ConsoleProfile, QuickRow::ConsoleShader, None),
        ] {
            let Some(platform) = self.profile_row(row) else {
                continue;
            };
            // The console page opened last keeps its console: only asked about while it matters.
            let near = |at: QuickRow| at.screen_console().is_some() || at.page() == QuickRow::SCREEN_CONSOLE;
            if row == QuickRow::ConsoleProfile && !self.quick_menu().is_some_and(near) {
                continue;
            }
            if self.profile_choices(platform).len() < 2 {
                hidden.push(row);
                continue;
            }
            let profile = self.profiles.console(platform);
            if profile.shader(platform).is_some() {
                hidden.push(shader);
            }
            if profile.bezel(&[]).is_some() {
                hidden.extend(bezel);
            }
        }
    }

    fn game_framing_choices(&self, platform: Platform) -> Vec<Framing> {
        if platform.is_console() {
            if platform == Platform::Psp && self.ppsspp_ready() {
                return Vec::new();
            }
            return vec![Framing::Fit, Framing::Fill];
        }
        #[cfg(feature = "nds")]
        if platform == Platform::Nds {
            return Vec::new();
        }
        self.scale_choices(platform).into_iter().map(Framing::Actual)
            .chain(self.stretch_choices(platform).into_iter().map(Framing::Stretch))
            .collect()
    }

    fn inherited_framing(&self, cart: &Cart) -> Framing {
        if cart.platform.is_console() {
            return if self.state.console_picture(cart.platform).1 { Framing::Fill } else { Framing::Fit };
        }
        let mode = if self.seated_cart().is_some() {
            self.video_mode
        } else {
            self.root().map(|root| video_mode::video_mode_for(root, &cart.stem)).unwrap_or_default()
        };
        if matches!(cart.platform, Platform::Gb | Platform::Gbc) && mode == VideoMode::Stretch {
            Framing::Stretch(self.resolved_stretch(cart.platform))
        } else {
            Framing::Actual(self.resolved_scale(cart.platform))
        }
    }

    fn hide_game_screen_rows(&self, hidden: &mut Vec<QuickRow>) {
        let Some(cart) = self.game_screen_cart().filter(|_| !self.kid_locked()) else {
            hidden.extend([QuickRow::ScreenThisGame, QuickRow::PlayScreenThisGame]);
            return;
        };
        // Played outside slot, which draws none of it.
        if cart.platform == Platform::Port {
            hidden.extend([QuickRow::ScreenThisGame, QuickRow::PlayScreenThisGame]);
            return;
        }
        if self.game_framing_choices(cart.platform).len() < 2 {
            hidden.push(QuickRow::GameFraming);
        }
        if self.profile_choices(cart.platform).len() < 2 {
            hidden.push(QuickRow::GameProfile);
        }
        if self.tuned_of(cart).is_none() {
            hidden.push(QuickRow::GameTuned);
        }
        if self.game_screens.get(cart) == GameScreen::default() && self.profiles.own(cart).is_none() {
            hidden.push(QuickRow::RestoreGameScreen);
        }
    }

    /// The settings shipped for a PSP game PPSSPP plays, and whether they are on.
    fn tuned_of(&self, cart: &Cart) -> Option<(&'static crate::tuned::Tuned, bool)> {
        let root = self.root.as_deref()?;
        self.tuned.get(root, self.tuned_table, cart).filter(|_| self.ppsspp_ready())
    }

    /// Another table than the shipped one, which has no game to test with.
    #[doc(hidden)]
    pub fn set_tuned_table(&mut self, table: &'static [crate::tuned::Tuned]) {
        self.tuned_table = table;
        self.tuned.forget();
    }

    fn change_game_screen(&mut self, row: QuickRow, right: bool) {
        let Some(cart) = self.game_screen_cart().filter(|_| !self.kid_locked()).cloned() else {
            return;
        };
        let mut settings = self.game_screens.get(&cart);
        match row {
            QuickRow::GameFilter => {
                let choices = self.game_shader_choices(cart.platform);
                if choices.len() < 2 {
                    return;
                }
                settings.shader = Some(self.game_shader(&cart).step(choices, right));
            }
            QuickRow::GameFraming => {
                let choices = self.game_framing_choices(cart.platform);
                if choices.len() < 2 {
                    return;
                }
                let current = settings.framing.unwrap_or_else(|| self.inherited_framing(&cart));
                let at = choices.iter().position(|&pick| pick == current).unwrap_or(0);
                let next = if right { at + 1 } else { at + choices.len() - 1 };
                settings.framing = Some(choices[next % choices.len()]);
            }
            QuickRow::GameProfile => {
                let choices = self.profile_choices(cart.platform);
                if choices.len() > 1 {
                    self.write_game_profile(&cart, Some(self.profile_of(&cart).step(choices, right)));
                }
                return;
            }
            QuickRow::GameTuned => {
                if let (Some((tuned, on)), Some(root)) = (self.tuned_of(&cart), &self.root) {
                    let result = crate::tuned::choose(root, tuned.id, !on);
                    self.card_writes.wrote("tuned settings", &result);
                    if let Err(error) = result {
                        eprintln!("slot: tuned settings: {error}");
                    }
                    self.tuned.forget();
                }
                return;
            }
            QuickRow::RestoreGameScreen => {
                settings = GameScreen::default();
                self.write_game_profile(&cart, None);
            }
            _ => return,
        }
        self.write_game_screen(&cart, settings);
    }

    fn write_game_profile(&mut self, cart: &Cart, to: Option<Profile>) {
        let result = self.profiles.set_game(self.root.as_deref(), cart, to);
        self.profile_written(result);
    }

    fn profile_written(&mut self, result: std::io::Result<()>) {
        self.card_writes.wrote("picture profile", &result);
        if let Err(error) = result {
            eprintln!("slot: picture profile: {error}");
        }
    }

    fn write_game_screen(&mut self, cart: &Cart, settings: GameScreen) {
        let result = self.game_screens.write(self.root.as_deref(), cart, settings);
        self.card_writes.wrote("game screen", &result);
        if let Err(error) = result {
            eprintln!("slot: game screen: {error}");
        }
    }

    pub fn in_game_hidden(&self) -> Vec<QuickRow> {
        let no_bezel = self.playing_platform().hardware() == Platform::Gba && !self.framed_panel();
        let mut hidden = Vec::new();
        self.hide_game_screen_rows(&mut hidden);
        self.hide_local_controls(&mut hidden);
        if self.kid_locked() {
            hidden.push(QuickRow::GameControls);
        }
        if self.discs.is_none() {
            hidden.push(QuickRow::Disc);
        }
        if !self.second_pad_plays() {
            hidden.push(QuickRow::PlayerOne);
        }
        if !self.takes_phone() {
            hidden.push(QuickRow::PhonePad);
        }
        // The core is chosen before a game starts, not under it, and so is the Neo Geo's BIOS.
        hidden.push(QuickRow::SnesCore);
        hidden.push(QuickRow::NeoGeoBios);
        hidden.push(QuickRow::NeoGeoRegion);
        hidden.push(QuickRow::GameLanguage);
        if !Self::preempts(self.core) {
            hidden.push(QuickRow::Preemptive);
        }
        if !self.palette_live {
            hidden.push(QuickRow::Palette);
        }
        let framed = self.seated_cart().is_some_and(|cart| self.profile_of(cart).bezel(&[]).is_some());
        if no_bezel || framed {
            hidden.push(QuickRow::Bezel);
        }
        if self.overlay_entries(self.playing_platform()).is_empty() {
            hidden.push(QuickRow::Overlay);
        }
        if self.scale_choices(self.playing_platform()).len() < 2 {
            hidden.push(QuickRow::Scale);
        }
        if self.stretch_choices(self.playing_platform()).len() < 2 {
            hidden.push(QuickRow::Stretch);
        }
        if self.playing_platform().hardware() != Platform::Gba
            && !self.playing_platform().is_console()
        {
            hidden.extend([QuickRow::GameL, QuickRow::GameR]);
        }
        if self.playing_platform().is_console() {
            // The picture is drawn at the core's own size: the handheld screen rows do not apply.
            // Shader (its filter) and Scale (whole screen or its own shape) stay.
            hidden.retain(|r| !matches!(r, QuickRow::Shader | QuickRow::Scale));
            for row in [
                QuickRow::Overlay,
                QuickRow::Bezel,
                QuickRow::Stretch,
                QuickRow::Palette,
                QuickRow::ColourCorrection,
                QuickRow::Blending,
            ] {
                if !hidden.contains(&row) {
                    hidden.push(row);
                }
            }
            if matches!(self.playing_platform(), Platform::Ps1 | Platform::Dc | Platform::Psp)
                || !self.core.keeps_states()
            {
                hidden.push(QuickRow::Rewind);
            }
        }
        #[cfg(feature = "nds")]
        if self.playing_platform() == Platform::Nds {
            hidden.extend([
                QuickRow::FastForward,
                QuickRow::FastForwardSound,
                QuickRow::Rewind,
                QuickRow::Shader,
            ]);
        }
        if !self.left_stick {
            hidden.push(QuickRow::LeftStick);
        }
        if !self.has_shots || self.link_active() {
            hidden.push(QuickRow::Screenshots);
        }
        if !self.has_booklet || self.link_active() {
            hidden.push(QuickRow::Booklet);
        }
        if !self.has_description || self.link_active() || self.kid_locked() {
            hidden.push(QuickRow::GameDescription);
        }
        if self.kid_locked() {
            hidden.push(QuickRow::GameHardcore);
        }
        let game = self.seated_cart().map(crate::patch::shelf::game_key);
        if self.link_active() || !game.is_some_and(|game| self.ach.has(&game)) {
            hidden.push(QuickRow::Achievements);
        }
        let offer = match self.undo_available(self.now()) {
            true => self.pending.as_ref().map(|(what, _)| what),
            false => None,
        };
        if !matches!(offer, Some(PendingUndo::Save { .. })) {
            hidden.push(QuickRow::UndoSave);
        }
        if !matches!(offer, Some(PendingUndo::Load { .. })) || !self.may_load_state() {
            hidden.push(QuickRow::UndoLoad);
        }
        if !matches!(offer, Some(PendingUndo::Reset { .. })) || !self.may_load_state() {
            hidden.push(QuickRow::UndoReset);
        }
        hidden
    }

    /// The rows in their place that cannot be used right now ([`crate::in_game_rows`]).
    pub fn in_game_off(&self) -> Vec<QuickRow> {
        crate::in_game_rows::off(&self.can())
    }

    fn can(&self) -> crate::in_game_rows::Can {
        crate::in_game_rows::Can {
            save: self.core.keeps_states()
                && self.snapshot.as_ref().is_some_and(|s| s.resume_trusted()),
            load: self.has_saves,
            states: self.has_states,
            guide: self.has_guide,
            cheats: self.has_cheats,
            linked: self.link_active(),
        }
    }

    /// The rows the cursor never stops on: the hidden ones and those that are off.
    pub fn in_game_skipped(&self) -> Vec<QuickRow> {
        [self.in_game_hidden(), self.in_game_off()].concat()
    }

    /// The first row of `row`'s page the cursor may stop on by itself. Never the undo of a save:
    /// it deletes the state just made, for good, and a second press on A would do it.
    fn first_lit(&self, row: QuickRow) -> QuickRow {
        let mut skipped = self.in_game_skipped();
        skipped.push(QuickRow::UndoSave);
        row.shown(&skipped).first().copied().unwrap_or(row)
    }

    fn refresh_albums(&mut self) {
        self.has_saves = !self.entries().is_empty();
        self.has_states = !self.album_entries().is_empty();
        let removing = self.shot_writer.removing();
        self.has_shots = self.shot_dir().is_some_and(|s| s.any(&removing));
        self.has_guide = self.guide_of(self.seated_cart()).is_some();
        self.has_booklet = self.booklet_of(self.seated_cart()).is_some();
        self.has_description = self.has_description_of(self.seated_cart());
        self.has_cheats = self.cheats_file().is_some();
    }

    fn list_shots_later(&mut self) {
        let (Some(dir), (tx, rx)) = (self.shot_dir(), std::sync::mpsc::channel()) else {
            return;
        };
        let removing = self.shot_writer.removing();
        let spawned = std::thread::Builder::new()
            .name("slot-shot-list".into())
            .spawn(move || {
                let at = std::time::Instant::now();
                let mut shots = dir.list().unwrap_or_default();
                shots.retain(|e| !removing.contains(&e.path));
                eprintln!(
                    "slot: shots: listed {} in {} ms",
                    shots.len(),
                    at.elapsed().as_millis()
                );
                let _ = tx.send(shots);
            });
        match spawned {
            Ok(_) => self.shot_listing = Some(rx),
            Err(e) => eprintln!("slot: shots: no list thread: {e}"),
        }
    }

    fn take_shot_list(&mut self) {
        let Some(rx) = &self.shot_listing else {
            return;
        };
        let shots = match rx.try_recv() {
            Ok(shots) => shots,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        self.shot_listing = None;
        let Some(v) = &mut self.shot_viewer else {
            return;
        };
        if shots.is_empty() {
            self.has_shots = false;
            return self.close_polaroids();
        }
        v.fill(shots);
        self.push_hint_faces();
    }

    fn shot_dir(&self) -> Option<ShotDir> {
        let (Some(root), Some(cart)) = (&self.root, self.seated()) else {
            return None;
        };
        Some(ShotDir::new(root, self.platform, cart))
    }

    pub fn gb_colors_label(&self) -> &'static str {
        self.state.gb_colors().label()
    }

    pub fn set_quick_palette_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_palette_faces = Some([dim, lit]);
    }

    fn playing_row(&self, row: QuickRow) -> QuickRow {
        let hardware = match self.playing_platform().hardware() {
            #[cfg(feature = "nds")]
            Platform::Nds => Platform::Gba,
            // The consoles' screen rows are hidden; they answer as the GBA's, never as themselves.
            p if p.is_console() => Platform::Gba,
            p => p,
        };
        match (row, hardware) {
            (QuickRow::Shader, Platform::Gba) => QuickRow::GbaShader,
            (QuickRow::Shader, Platform::Gb) => QuickRow::GbShader,
            (QuickRow::Shader, Platform::Gbc) => QuickRow::GbcShader,
            (QuickRow::ColourCorrection, Platform::Gba) => QuickRow::GbaColourCorrection,
            (QuickRow::ColourCorrection, Platform::Gb) => QuickRow::GbColourCorrection,
            (QuickRow::ColourCorrection, Platform::Gbc) => QuickRow::GbcColourCorrection,
            (QuickRow::Bezel, Platform::Gba) => QuickRow::GbaBezel,
            (QuickRow::Bezel, Platform::Gb) => QuickRow::GbBezel,
            (QuickRow::Bezel, Platform::Gbc) => QuickRow::GbcBezel,
            (QuickRow::Scale, Platform::Gba) => QuickRow::GbaScale,
            (QuickRow::Scale, Platform::Gb) => QuickRow::GbScale,
            (QuickRow::Scale, Platform::Gbc) => QuickRow::GbcScale,
            (QuickRow::Stretch, Platform::Gb) => QuickRow::GbStretch,
            (QuickRow::Stretch, Platform::Gbc) => QuickRow::GbcStretch,
            (QuickRow::PlayBrightness, _) => QuickRow::Brightness,
            (QuickRow::PlayBlueLight, _) => QuickRow::BlueLight,
            (QuickRow::PlaySaturation, _) => QuickRow::Saturation,
            (QuickRow::PlayContrast, _) => QuickRow::Contrast,
            (row, _) => row,
        }
    }

    pub fn quick_value(&self, row: QuickRow) -> Option<QuickValue> {
        if let Some(value) = self.game_control_value(row) {
            return Some(value);
        }
        if self.in_game_menu.is_some() {
            let settings = self.seated_cart().map(|cart| self.game_screens.get(cart)).unwrap_or_default();
            if row == QuickRow::Shader && self.seated_cart().is_some_and(|cart| self.over_console_shader(cart).is_some()) {
                return self.quick_value(QuickRow::GameFilter);
            }
            if matches!(row, QuickRow::Scale | QuickRow::Stretch) && settings.framing.is_some() {
                return self.quick_value(QuickRow::GameFraming);
            }
        }
        if row == QuickRow::GameTuned {
            return self.game_screen_cart().and_then(|cart| self.tuned_of(cart)).map(|(_, on)| QuickValue::flag(on));
        }
        if row == QuickRow::GameProfile {
            return self.game_screen_cart().map(|cart| profile_value(self.profile_of(cart)));
        }
        if let Some(platform) = self.profile_row(row) {
            return Some(profile_value(self.profiles.console(platform)));
        }
        if matches!(row, QuickRow::GameFilter | QuickRow::GameFraming) {
            let cart = self.game_screen_cart()?;
            let settings = self.game_screens.get(cart);
            return Some(match row {
                QuickRow::GameFilter => shader_value(self.game_shader(cart)),
                _ => match settings.framing.unwrap_or_else(|| self.inherited_framing(cart)) {
                    Framing::Fit => QuickValue::Fit,
                    Framing::Fill => QuickValue::FullScreen,
                    Framing::Actual(scale) => scale_value(scale),
                    Framing::Stretch(stretch) => stretch_value(stretch),
                },
            });
        }
        if let Some(platform) = self.console_picture_row(row) {
            let (shader, fill) = self.state.console_picture(platform);
            return Some(match row {
                QuickRow::Shader | QuickRow::ConsoleShader => shader_value(shader),
                _ if fill => QuickValue::FullScreen,
                _ => QuickValue::Fit,
            });
        }
        match row {
            QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::PlayBrightness
            | QuickRow::PlayBlueLight
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::Scale => match self.playing_row(row) {
                // A row with no platform's own row to stand for would ask itself forever.
                same if same == row => None,
                own => self.quick_value(own),
            },
            QuickRow::Stretch => match self.playing_row(row) {
                QuickRow::Stretch => None,
                row => self.quick_value(row),
            },
            QuickRow::GbaScale => Some(scale_value(self.resolved_scale(Platform::Gba))),
            QuickRow::GbScale => Some(scale_value(self.resolved_scale(Platform::Gb))),
            QuickRow::GbcScale => Some(scale_value(self.resolved_scale(Platform::Gbc))),
            QuickRow::GbStretch => Some(stretch_value(self.resolved_stretch(Platform::Gb))),
            QuickRow::GbcStretch => Some(stretch_value(self.resolved_stretch(Platform::Gbc))),
            QuickRow::GbaBlending => Some(blending_value(self.state.blending_gba)),
            QuickRow::GbcBlending => Some(blending_value(self.state.blending_gbc)),
            QuickRow::GbBlending => Some(blending_value(self.state.blending_gb)),
            QuickRow::Blending => Some(blending_value(self.blending_in_play())),
            QuickRow::Brightness => Some(QuickValue::level(self.brightness_level())),
            QuickRow::BlueLight => Some(match self.state.blue_light {
                0 => QuickValue::Off,
                n => QuickValue::level(n),
            }),
            QuickRow::Saturation => Some(match self.state.saturation {
                0 => QuickValue::Off,
                n => QuickValue::level(n),
            }),
            QuickRow::Contrast => Some(match self.state.contrast {
                0 => QuickValue::Off,
                n => QuickValue::level(n),
            }),
            QuickRow::ScreenGeneral => None,
            QuickRow::FastForward => QuickValue::speed(self.state.ff_speed),
            QuickRow::FastForwardSound => Some(QuickValue::flag(self.state.ff_sound)),
            QuickRow::GbaColourCorrection => {
                Some(QuickValue::flag(self.state.colour_correction_gba))
            }
            QuickRow::GbColourCorrection => Some(QuickValue::flag(self.state.colour_correction_gb)),
            QuickRow::GbcColourCorrection => {
                Some(QuickValue::flag(self.state.colour_correction_gbc))
            }
            QuickRow::GbaShader => Some(shader_value(self.gba_shader())),
            QuickRow::GbShader => Some(shader_value(self.state.shader_gb)),
            QuickRow::GbcShader => Some(shader_value(self.state.shader_gbc)),
            QuickRow::Rumble => Some(QuickValue::flag(self.state.rumble)),
            QuickRow::LeftStick => Some(QuickValue::flag(self.state.left_stick_dpad)),
            QuickRow::RaHardcore | QuickRow::GameHardcore => Some(QuickValue::flag(self.state.ra_hardcore)),
            QuickRow::ResumeInsert => Some(QuickValue::flag(self.state.resume_insert)),
            QuickRow::ResumePowerOn => Some(QuickValue::flag(self.state.resume_power_on)),
            QuickRow::Rewind => Some(QuickValue::flag(self.rewind_row_value())),
            QuickRow::Recents => Some(if self.state.show_recents {
                QuickValue::Show
            } else {
                QuickValue::Hide
            }),
            QuickRow::ShelfMode => Some(match self.state.shelf_mode {
                ShelfMode::All => QuickValue::All,
                ShelfMode::Collections => QuickValue::Collections,
            }),
            QuickRow::SortBy => Some(match self.state.shelf_sort {
                ShelfSort::Name => QuickValue::Name,
                ShelfSort::LastPlayed => QuickValue::LastPlayed,
                ShelfSort::PlayTime => QuickValue::PlayTime,
                ShelfSort::Added => QuickValue::RecentlyAdded,
            }),
            QuickRow::ShelfView => Some(match self.shelf_view() {
                slot_store::ShelfView::Carts => QuickValue::Cartridges,
                slot_store::ShelfView::List => QuickValue::List,
                slot_store::ShelfView::Grid => QuickValue::Grid,
            }),
            QuickRow::KidMode => Some(match self.state.kid_mode {
                KidMode::Off => QuickValue::Off,
                KidMode::OneShelf => QuickValue::OneShelf,
                KidMode::Shelves => QuickValue::Shelves,
            }),
            QuickRow::LargeText => Some(QuickValue::flag(self.state.large_text)),
            QuickRow::HighContrast => Some(QuickValue::flag(self.state.high_contrast)),
            QuickRow::ReducedMotion => Some(QuickValue::flag(self.state.reduced_motion)),
            QuickRow::MenuColors => Some(QuickValue::colors(self.state.menu_colors)),
            QuickRow::CartSounds => Some(sound_value(self.state.cart_sounds)),
            QuickRow::ButtonSounds => Some(sound_value(self.state.button_sounds)),
            QuickRow::ShelfMusic => Some(self.shelf_music_value()),
            QuickRow::SilentStart => Some(QuickValue::flag(self.state.silent_start)),
            QuickRow::TestVersions => Some(QuickValue::flag(self.state.test_versions)),
            QuickRow::YearReview => Some(QuickValue::flag(self.habits.review.enabled())),
            QuickRow::ShelfTv => Some(QuickValue::flag(self.state.shelf_tv)),
            QuickRow::ShowTitles => Some(if self.state.show_titles {
                QuickValue::Show
            } else {
                QuickValue::Hide
            }),
            QuickRow::Disc => self
                .discs
                .map(|(at, _)| QuickValue::LEVELS[(at as usize + 1).min(15)]),
            QuickRow::PhonePad => Some(QuickValue::flag(self.phone_is_on())),
            QuickRow::PlayerOne => Some(match self.second_pad.first() {
                true => QuickValue::Controller,
                false => QuickValue::ControlConsole,
            }),
            QuickRow::SnesCore => Some(match self.state.snes_core {
                Core::Snes9x => QuickValue::Snes9x,
                _ => QuickValue::Snes9x2005,
            }),
            QuickRow::NeoGeoBios => Some(match self.state.neogeo_bios {
                slot_store::NeoGeoBios::Auto => QuickValue::Auto,
                slot_store::NeoGeoBios::Aes => QuickValue::Aes,
                slot_store::NeoGeoBios::Mvs => QuickValue::Mvs,
                slot_store::NeoGeoBios::UniBios => QuickValue::UniBios,
            }),
            QuickRow::Preemptive => Some(match self.state.preemptive_frames {
                0 => QuickValue::Off,
                n => QuickValue::level(n),
            }),
            QuickRow::NeoGeoRegion => Some(match self.state.neogeo_region {
                slot_store::NeoGeoRegion::Europe => QuickValue::Europe,
                slot_store::NeoGeoRegion::Usa => QuickValue::Usa,
                slot_store::NeoGeoRegion::Japan => QuickValue::Japan,
            }),
            QuickRow::GameLanguage => Some(match self.state.game_language {
                slot_store::GameLanguage::Floppy => QuickValue::LikeFloppy,
                slot_store::GameLanguage::French => QuickValue::French,
                slot_store::GameLanguage::English => QuickValue::English,
                slot_store::GameLanguage::German => QuickValue::German,
                slot_store::GameLanguage::Spanish => QuickValue::Spanish,
                slot_store::GameLanguage::Italian => QuickValue::Italian,
            }),
            QuickRow::Language => Some(match self.state.language {
                Language::French => QuickValue::French,
                Language::English => QuickValue::English,
            }),
            QuickRow::BatteryDisplay => Some(match self.state.battery_display {
                BatteryDisplay::Both => QuickValue::Both,
                BatteryDisplay::Icon => QuickValue::Icon,
                BatteryDisplay::Percent => QuickValue::Percentage,
            }),
            QuickRow::WallpaperTint => Some(match self.state.wallpaper_tint {
                WallpaperTint::Off => QuickValue::Off,
                WallpaperTint::Low => QuickValue::Low,
                WallpaperTint::Medium => QuickValue::Medium,
                WallpaperTint::High => QuickValue::High,
            }),
            QuickRow::LidOff => QuickValue::LID_OFF
                .into_iter()
                .find(|v| v.minutes() == Some(self.lid_off_min())),
            QuickRow::Finished => self.seated_cart().map(|c| self.mark_of(c.platform, &c.stem).value()),
            QuickRow::Theme => Some(if self.light() {
                QuickValue::Light
            } else {
                QuickValue::Dark
            }),
            QuickRow::WifiPower => Some(QuickValue::flag(!self.state.wifi_off)),
            QuickRow::Headset => Some(QuickValue::flag(self.state.headset)),
            QuickRow::RommProtocol => Some(match self.romm.protocol {
                crate::romm::Protocol::Https => QuickValue::Https,
                crate::romm::Protocol::Http => QuickValue::Http,
            }),
            QuickRow::RommSelfSigned => Some(QuickValue::flag(self.romm.self_signed)),
            QuickRow::Romm
            | QuickRow::RommServer
            | QuickRow::KidShelf
            | QuickRow::Nickname
            | QuickRow::RommPort
            | QuickRow::RommPair
            | QuickRow::RommStatus
            | QuickRow::NasCopy
            | QuickRow::RommPairedServer
            | QuickRow::RommDisconnect
            | QuickRow::Ra
            | QuickRow::RaAccount
            | QuickRow::RaHardcoreInfo
            | QuickRow::RaSignIn
            | QuickRow::RaSignOut
            | QuickRow::Sync
            | QuickRow::SyncPeers
            | QuickRow::SyncNow
            | QuickRow::SyncLink
            | QuickRow::SyncJoin
            | QuickRow::SyncUnlink
            | QuickRow::DateTime
            | QuickRow::FetchArt
            | QuickRow::ReplaceArt
            | QuickRow::Network
            | QuickRow::Wifi
            | QuickRow::Networks
            | QuickRow::CheckUpdates
            | QuickRow::Server
            | QuickRow::About
            | QuickRow::Accessibility
            | QuickRow::Ambience
            | QuickRow::Screen
            | QuickRow::Game
            | QuickRow::Wallpaper
            | QuickRow::BootScreen
            | QuickRow::Resume
            | QuickRow::UndoSave
            | QuickRow::UndoLoad
            | QuickRow::UndoReset
            | QuickRow::States
            | QuickRow::Screenshots
            | QuickRow::Guide
            | QuickRow::GameGuide
            | QuickRow::Notes
            | QuickRow::GameNotes
            | QuickRow::Booklet
            | QuickRow::GameBooklet
            | QuickRow::GameDescription
            | QuickRow::ShelfDescription
            | QuickRow::GameBox
            | QuickRow::GamePreview
            | QuickRow::Cheats
            | QuickRow::Achievements
            | QuickRow::Settings
            | QuickRow::Save
            | QuickRow::Load
            | QuickRow::More
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Palette
            | QuickRow::GbPalette
            | QuickRow::ScreenGba
            | QuickRow::ScreenGbc
            | QuickRow::ScreenGb
            | QuickRow::GbBezel
            | QuickRow::GbcBezel
            | QuickRow::GbaOverlay
            | QuickRow::GbOverlay
            | QuickRow::GbcOverlay
            | QuickRow::Overlay
            | QuickRow::GbaBezel
            | QuickRow::Bezel
            | QuickRow::General
            | QuickRow::Search
            | QuickRow::TurnOffMusic
            | QuickRow::KeptCopies
            | QuickRow::CheckGames
            | QuickRow::MysteryBox
            | QuickRow::KidGames
            | QuickRow::System
            | QuickRow::ShelfPrev
            | QuickRow::ShelfNext
            | QuickRow::ShelfFavorite
            | QuickRow::ShelfForget
            | QuickRow::ShelfFinish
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
            | QuickRow::ScreenThisGame
            | QuickRow::PlayScreenThisGame
            | QuickRow::RestoreGameScreen
            | QuickRow::GameFilter
            | QuickRow::GbaProfile
            | QuickRow::GbcProfile
            | QuickRow::GbProfile
            | QuickRow::ConsoleProfile
            | QuickRow::GameProfile
            | QuickRow::GameTuned
            | QuickRow::GameFraming
            | QuickRow::ConsoleShader
            | QuickRow::ConsoleScale
            | QuickRow::CollPrev
            | QuickRow::CollNext
            | QuickRow::PlayControls
            | QuickRow::Shortcuts
            | QuickRow::GameControls
            | QuickRow::LocalScope
            | QuickRow::LocalLayout
            | QuickRow::LocalScale
            | QuickRow::LocalSwitch
            | QuickRow::LocalTouch
            | QuickRow::LocalStick
            | QuickRow::LocalDrawing
            | QuickRow::LocalRumble
            | QuickRow::RestoreLocalControls
            | QuickRow::LocalUp
            | QuickRow::LocalDown
            | QuickRow::LocalLeft
            | QuickRow::LocalRight
            | QuickRow::LocalA
            | QuickRow::LocalB
            | QuickRow::LocalSelect
            | QuickRow::LocalStart
            | QuickRow::LocalL
            | QuickRow::LocalR
            | QuickRow::LocalTurboA
            | QuickRow::LocalTurboB
            | QuickRow::GameUp
            | QuickRow::GameDown
            | QuickRow::GameLeft
            | QuickRow::GameRight
            | QuickRow::GameA
            | QuickRow::GameB
            | QuickRow::GameSelect
            | QuickRow::GameStart
            | QuickRow::GameL
            | QuickRow::GameR
            | QuickRow::GameTurboA
            | QuickRow::GameTurboB
            | QuickRow::ScSave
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
            | QuickRow::ScGuide
            | QuickRow::Controls
            | QuickRow::ControlsShelf
            | QuickRow::ControlsCollections
            | QuickRow::ControlsInGame => None,
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt => None,
        }
    }

    pub fn set_quick_menu_faces(&mut self, faces: QuickMenuFaces) {
        self.quick_menu_faces = Some(faces);
    }

    pub fn set_tick_boxes(&mut self, faces: [[slot_ui::NetFace; 2]; 2]) {
        self.tick_boxes = Some(faces);
    }

    /// The word of each row of [`QuickRow::CAN_BE_OFF`] while it is off.
    pub fn set_hollow_faces(&mut self, faces: Vec<(QuickRow, (TexId, u32, u32))>) {
        self.hollow_faces = faces;
    }

    pub fn set_quick_clock_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_clock_faces = Some([dim, lit]);
    }

    pub fn set_quick_wallpaper_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_wallpaper_faces = Some([dim, lit]);
    }

    pub fn set_quick_network_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_network_faces = Some([dim, lit]);
    }

    pub fn set_quick_sync_faces(&mut self, faces: [Option<[(TexId, u32, u32); 2]>; 3]) {
        self.quick_sync_faces = faces;
    }

    /// Link a Console (the code to type on the other one), Linked Consoles, Sync Now.
    pub fn sync_texts(&self) -> [String; 3] {
        let code = self.sync_code.clone().unwrap_or_default();
        let names: Vec<&str> = self
            .sync_peers
            .iter()
            .map(|p| if p.name.is_empty() { "Console" } else { p.name.as_str() })
            .collect();
        let peers = match names.len() {
            0 => "None".to_string(),
            1 | 2 if names.join(", ").chars().count() <= 24 => names.join(", "),
            n => format!("{n} Consoles"),
        };
        let last = self.sync_peers.iter().map(|p| p.last_sync).max().unwrap_or(0);
        let ago = (self.utc_secs() as u64).saturating_sub(last);
        let when = if self.sync_running {
            "Syncing".to_string()
        } else if self.sync_failed {
            "Failed".to_string()
        } else if last == 0 {
            "Never".to_string()
        } else if ago < 60 {
            "Just Now".to_string()
        } else if ago < 3600 {
            format!("{} Min Ago", ago / 60)
        } else if ago < 86_400 {
            format!("{} H Ago", ago / 3600)
        } else {
            format!("{} D Ago", ago / 86_400)
        };
        [code, peers, when]
    }

    fn start_sync(&mut self) {
        if self.sync.is_some() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        self.sync = crate::sync::Syncer::spawn(root, self.nickname(), env!("SLOT_VERSION").to_string());
    }

    fn ask_sync(&self, cmd: crate::sync::SyncCmd) {
        if let Some(sync) = &self.sync {
            sync.ask(cmd);
        }
    }

    /// Whether no save may be replaced by another console's: one is played, about to be, or
    /// asked about. One still to be written is newer than the one another console would be given.
    pub fn sync_waits(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. } | Phase::Inserting { .. })
            || self.save_question.is_some()
            || self.copies.is_some()
            || !self.held_saves.is_empty()
    }

    /// What the sync thread said: codes, links, syncs done. Saves need nothing (a game reads
    /// its save when it starts); Favorites and Finished are read again.
    fn take_sync_events(&mut self) {
        use crate::sync::{SyncCmd, SyncEvent};
        let playing = self.sync_waits();
        if playing != self.sync_was_playing {
            self.sync_was_playing = playing;
            self.ask_sync(SyncCmd::Playing(playing));
        }
        let mut events = Vec::new();
        if let Some(sync) = &self.sync {
            while let Some(e) = sync.take() {
                events.push(e);
            }
        }
        let now = self.now();
        for event in events {
            match event {
                SyncEvent::Code(code) => self.sync_code = code,
                SyncEvent::Linked => self.hud.toast(Toast::SyncLinked, now),
                SyncEvent::BadCode => self.hud.toast(Toast::SyncBadCode, now),
                SyncEvent::NotFound => {
                    self.sync_running = false;
                    self.hud.toast(Toast::SyncNotFound, now);
                }
                SyncEvent::Running => self.sync_running = true,
                SyncEvent::Done { outcome, asked } => {
                    self.sync_running = false;
                    self.sync_failed = false;
                    if outcome.lists {
                        self.reload_synced();
                    }
                    let moved = outcome.pulled + outcome.pushed > 0;
                    if asked || outcome.pulled > 0 {
                        let toast = if moved { Toast::SyncDone } else { Toast::SyncNothing };
                        self.hud.toast(toast, now);
                    }
                }
                SyncEvent::Failed { asked } => {
                    self.sync_running = false;
                    self.sync_failed = true;
                    if asked {
                        self.hud.toast(Toast::SyncFailed, now);
                    }
                }
                SyncEvent::Lists => self.reload_synced(),
                SyncEvent::Peers(peers) => {
                    self.sync_peers = peers;
                    self.reseat_sync_cursor();
                }
                // Another console of the player runs a newer Floppy: look for it now.
                SyncEvent::Newer(_) => self.auto_update_at = Some(now),
            }
        }
        self.show_synced();
    }

    /// Puts on the shelves what a sync hid, showed or played, once no game is out of them.
    fn show_synced(&mut self) {
        if !self.romm_quiet() || self.edit.is_some() || matches!(self.phase, Phase::Unwrap { .. }) {
            return;
        }
        let Some(was) = self.unshown_sync.take() else {
            return;
        };
        let changed = self.visibility != was;
        if changed {
            self.reload_visibility_shelves();
        }
        self.arrange_shelves();
        if changed && self.shelf_is_hidden(self.shelves[self.shelf_at].0) {
            self.land_on(self.fallback_shelf());
        }
    }

    /// Linked Consoles, Sync Now and Unlink come and go with the link: the pointer stays on a row
    /// that is shown.
    fn reseat_sync_cursor(&mut self) {
        if let Phase::QuickMenu { row } = self.phase {
            let hidden = self.hidden_rows();
            if row.page() == QuickRow::SYNC && hidden.contains(&row) {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::SYNC[0].shown(&hidden)[0],
                };
            }
        }
    }

    /// Favorites, Finished, the statuses, what is hidden and what was played, as another console
    /// left them on the card.
    pub fn reload_synced(&mut self) {
        // A mark just put may still be on its way to the card.
        self.flush_state();
        // The time being written would come back over the one the sync left.
        self.settle_habits();
        let was = self.visibility.clone();
        self.reload_server_edits();
        if let Some(root) = &self.root {
            self.statuses = GameStatuses::read(root);
            self.habits.read(root, &self.state.recents);
        }
        self.install_collections();
        self.unshown_sync.get_or_insert(was);
        self.show_synced();
    }

    pub fn set_quick_romm_faces(&mut self, faces: [Option<[(TexId, u32, u32); 2]>; 4]) {
        self.quick_romm_faces = faces;
    }

    pub fn set_quick_kid_shelf_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_kid_shelf_faces = Some([dim, lit]);
    }

    pub fn set_quick_nickname_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_nickname_faces = Some([dim, lit]);
    }

    pub fn set_quick_ra_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_ra_faces = Some([dim, lit]);
    }

    /// The RetroAchievements account's name for the Tools menu, if one is signed in.
    pub fn ra_account(&self) -> Option<&str> {
        self.ra.account()
    }

    pub fn set_ra_login(&mut self, login: crate::ra_signin::Login) {
        self.ra = crate::ra_signin::RaSignIn::with_login(login);
        if let Some(root) = &self.root {
            self.ra.load(root);
        }
    }

    pub fn set_quick_boot_screen_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_boot_screen_faces = Some([dim, lit]);
    }

    /// The boot screens to pick from: slot's wordmark, BaseOS's own logo, then the shipped ones.
    fn boot_screens(&self) -> Vec<String> {
        let mut all = vec![String::new(), crate::bootlogo::ORIGINAL_SCREEN.to_string()];
        all.extend(self.root().map(crate::bootlogo::screens).unwrap_or_default());
        all
    }

    /// Asked every frame the menu is up, so it reads no folder: the name as it was picked.
    pub fn boot_screen_text(&self) -> String {
        match self.state.boot_screen.as_str() {
            "" => "Floppy".to_string(),
            crate::bootlogo::ORIGINAL_SCREEN => "Original".to_string(),
            name => name.to_string(),
        }
    }

    fn step_boot_screen(&mut self, right: bool) {
        let all = self.boot_screens();
        let n = all.len();
        let at = all
            .iter()
            .position(|s| *s == self.state.boot_screen)
            .unwrap_or(0);
        let next = if right { at + 1 } else { at + n - 1 };
        self.state.boot_screen = all[next % n].clone();
        self.persist();
        // Writing the boot partition takes a moment: it is done aside, the newest pick wins.
        #[cfg(feature = "device")]
        if let Some(root) = self.root().map(Path::to_path_buf) {
            let _ = std::thread::Builder::new()
                .name("slot-bootlogo".into())
                .spawn(move || crate::bootlogo::refresh(&root));
        }
    }

    pub fn nickname(&self) -> String {
        if self.state.nickname.is_empty() {
            self.device_name().to_string()
        } else {
            self.state.nickname.clone()
        }
    }

    pub fn nickname_set(&self) -> bool {
        !self.state.nickname.is_empty()
    }

    fn device_name(&self) -> &'static str {
        match self.device.as_deref() {
            Some("rg34xxsp") => return "RG34XX SP",
            Some("rg34xx") => return "RG34XX",
            Some("rgsp") => return "RG SP",
            Some("rg35xxsp") => return "RG35XXSP",
            Some("rg35xxh") => return "RG35XXH",
            _ => {}
        }
        match self.panel {
            (720, 480) => "RG34XX SP",
            (640, 480) => "RG35XXSP",
            _ => "Floppy",
        }
    }

    /// The device slot runs on, by BaseOS's name for it (`rg35xxh`...): names it, and tells a
    /// clamshell, whose lid can close, from a console without one.
    pub fn set_device(&mut self, target: Option<String>) {
        self.device = target;
    }

    /// No lid to close: a known device whose name is not a clamshell's (`...sp`).
    fn lidless(&self) -> bool {
        self.device.as_deref().is_some_and(|t| !t.ends_with("sp"))
    }

    pub fn set_kid_icon_faces(&mut self, faces: [(TexId, u32, u32); 2]) {
        self.kid_icon_faces = Some(faces);
    }

    fn draw_kid_icon(&self, out: &mut Vec<Draw>) {
        if !self.kid_locked() {
            return;
        }
        let wifi = self.wifi_up().then(|| self.wifi_face()).flatten();
        let face = self.kid_icon_faces.map(|f| f[usize::from(self.light())]);
        slot_ui::draw_kid_icon(
            self.canvas(),
            self.gauge(),
            wifi,
            self.shelf_clock,
            face,
            out,
        );
    }

    pub fn set_kid_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.kid_faces = faces;
    }

    pub fn kid_locked(&self) -> bool {
        self.state.kid_mode != KidMode::Off && !self.kid_unlocked
    }

    pub fn save_question(&self) -> Option<&crate::save_question::SaveQuestion> {
        self.save_question.as_ref()
    }

    pub fn copies_screen(&self) -> Option<&CopiesScreen> {
        self.copies.as_ref()
    }

    pub fn set_copies_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.copies_faces = faces;
    }

    pub fn set_save_question_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.save_question_faces = faces;
    }

    pub fn kid_prompt(&self) -> Option<KidMode> {
        self.kid_prompt
    }

    pub fn unlock_kid_mode(&mut self) {
        if self.state.kid_mode == KidMode::Off {
            return;
        }
        self.kid_unlocked = true;
        self.kid_lock_on_close = false;
        self.kid_toast_due = true;
        // The buttons held at start are read once the shelf is up: the game goes on all the same.
        if let Some((platform, stem)) = self.parents_game.take().filter(|_| matches!(self.phase, Phase::Shelf)) {
            if let Some((at, i)) = self.seat_of(&stem, Some(platform)) {
                self.state.cart = Some(stem);
                self.state.cart_platform = Some(platform);
                return self.go_on_with(at, i);
            }
        }
        let seated = match &self.phase {
            Phase::Inserting { cart, .. }
            | Phase::Playing { cart }
            | Phase::Ejecting { cart, .. } => Some(cart.clone()),
            _ => None,
        };
        if let Some(stem) = seated {
            if let Some((at, i)) = self.seat_of(&stem, self.state.cart_platform) {
                self.shelf_at = at;
                self.shelves[at].1.select(i);
                return;
            }
        }
        if self.shelves[self.shelf_at].0 == Rack::AllGames {
            if let Some(to) = self.first_shelf() {
                self.land_on(to);
            }
        }
    }

    pub(crate) fn kid_one_shelf(&self) -> bool {
        self.kid_locked() && self.state.kid_mode == KidMode::OneShelf
    }

    /// The child's one shelf is not there, or has no game: nothing is open to them until the
    /// parent picks another.
    fn kid_shelf_gone(&self) -> bool {
        self.state.kid_shelf != slot_store::KID_SHELF_ALL && self.kid_shelf_found().is_none()
    }

    fn kid_shelf_found(&self) -> Option<usize> {
        let key = self.kid_shelf_key();
        (0..self.shelves.len()).find(|&at| {
            let (rack, shelf) = &self.shelves[at];
            *rack != Rack::AllGames && !shelf.carts.is_empty() && self.rack_key(*rack) == key
        })
    }

    /// All Games stands in for a shelf that is gone, with nothing on it.
    fn kid_shelf_at(&self) -> usize {
        self.kid_shelf_found().or_else(|| self.rack_at(Rack::AllGames)).unwrap_or(0)
    }

    /// Empties All Games once the child's shelf is gone, and fills it when it is back.
    fn shut_all_games(&mut self) {
        let Some(at) = self.rack_at(Rack::AllGames) else {
            return;
        };
        if self.shelves[at].1.carts.is_empty() != self.kid_shelf_gone() {
            self.restock_all_games();
        }
    }

    fn land_for_kid(&mut self) {
        if !self.kid_one_shelf() {
            return;
        }
        let to = self.kid_shelf_at();
        if to != self.shelf_at {
            self.land_on(to);
        }
    }

    fn restock_all_games(&mut self) {
        let Some(at) = self.rack_at(Rack::AllGames) else {
            return;
        };
        let carts = match self.kid_shelf_gone() {
            true => Vec::new(),
            false => self.carts().cloned().collect(),
        };
        self.restock_in_order(at, carts);
    }

    /// The order the player chose, for a shelf that follows it.
    fn restock_in_order(&mut self, at: usize, carts: Vec<Cart>) {
        let (order, played) = slot_store::order(&carts, self.state.shelf_sort, &self.habits.log(), &self.arrivals);
        self.restock(at, order.into_iter().map(|i| carts[i].clone()).collect());
        self.shelves[at].1.group_played(played);
    }

    /// The shelves of the consoles, All Games and Favorites put in the order the player chose. Each
    /// keeps its game at the centre. Never while games are being checked on the shelf.
    fn arrange_shelves(&mut self) {
        if self.edit.is_some() {
            return;
        }
        let (sort, log) = (self.state.shelf_sort, self.habits.log());
        let mut back = self.invite_return;
        for (at, (rack, shelf)) in self.shelves.iter_mut().enumerate() {
            if !rack.follows_habits() {
                continue;
            }
            let (order, played) = slot_store::order(&shelf.carts, sort, &log, &self.arrivals);
            if let Some(seat) = back.as_mut().filter(|seat| seat.shelf == at) {
                seat.index = order.iter().position(|&from| from == seat.index).unwrap_or(0);
            }
            shelf.reorder(&order);
            shelf.group_played(played);
        }
        self.invite_return = back;
    }

    /// At the start: what the card knows of what was played, and the game slot comes back from.
    fn read_habits(&mut self, root: &Path) {
        self.habits.read(root, &self.state.recents);
        if let Some((game, time)) = crate::outside_time::take(&run_dir(), crate::outside_time::clock()) {
            self.habits.came_back(&game, time);
            self.habits.settle(root, &self.state.recents);
        }
        self.arrange_shelves();
    }

    /// One frame of play, or of something else.
    pub fn count_play(&mut self, now: std::time::Instant) {
        let on_screen = matches!(self.phase, Phase::Playing { .. }) && !self.held();
        let mut clock = std::mem::take(&mut self.habits.clock);
        let game = self.seated_cart().filter(|_| on_screen);
        let platform = game.map(|c| c.platform);
        let elapsed = clock.tick_time(now, game.map(|c| (c.platform, c.stem.as_str())));
        self.habits.clock = clock;
        if let Some(platform) = platform.filter(|_| self.state.clock_set && !elapsed.is_zero()) {
            let at = self.utc_secs();
            self.habits.review.record(platform, at, elapsed);
        }
    }

    /// The game on the screen is not to go on: a menu, a question, or the console going off.
    pub fn held(&self) -> bool {
        self.game_menu_open()
            || self.in_game_menu.is_some()
            || self.repair_prompt
            || self.mystery_asks()
            || self.shutting_down()
            || self.invite.is_some()
    }

    fn step_habits(&mut self) {
        self.count_play(std::time::Instant::now());
        let now = self.now();
        let (Some(root), None) = (&self.root, &self.server) else {
            return;
        };
        if now >= self.habits_at {
            self.habits_at = now + AUTOSAVE_MS;
            self.habits.write(root, &self.state.recents);
        }
        self.habits.poll(root, &self.state.recents);
    }

    /// Waits for the time played to be on the card.
    pub fn settle_habits(&mut self) {
        if let (Some(root), None) = (&self.root, &self.server) {
            self.habits.settle(root, &self.state.recents);
        }
    }

    /// A game starts: it goes first in what was played.
    fn game_started(&mut self, platform: Platform, stem: &str) {
        let game = Recent { platform, stem: stem.to_string() };
        self.habits.clock.started(game, slot_store::play_date(system_secs()));
    }

    pub fn kid_shelf_choices(&self) -> Vec<String> {
        // The parent's list stands once, as itself.
        let list = collection_key(slot_store::KID_GAMES);
        [slot_store::KID_SHELF_ALL, slot_store::KID_SHELF_PICKED]
            .map(String::from)
            .into_iter()
            .chain(
                self.shelves
                    .iter()
                    .filter(|(r, s)| {
                        !matches!(r, Rack::Of(Platform::Gbav) | Rack::AllGames)
                            && !s.carts.is_empty()
                    })
                    .map(|(r, _)| self.rack_key(*r))
                    .filter(|key| !key.eq_ignore_ascii_case(&list) || *key == self.state.kid_shelf),
            )
            .collect()
    }

    pub fn kid_shelf_text(&self) -> String {
        if self.kid_picked() {
            return slot_store::KID_GAMES.into();
        }
        if self.kid_shelf_gone() {
            return "Gone".into();
        }
        self.shelves
            .iter()
            .find(|(r, _)| self.rack_key(*r) == self.state.kid_shelf)
            .map(|(r, _)| self.rack_name(*r).to_string())
            .unwrap_or_else(|| "All Games".to_string())
    }

    fn step_kid_mode(&mut self, right: bool) {
        let order = [KidMode::Off, KidMode::OneShelf, KidMode::Shelves];
        let at = order
            .iter()
            .position(|m| *m == self.state.kid_mode)
            .unwrap_or(0);
        let to = order[match right {
            true => (at + 1) % order.len(),
            false => (at + order.len() - 1) % order.len(),
        }];
        if self.state.kid_mode == KidMode::Off {
            self.kid_prompt = Some(to);
            return;
        }
        self.state.kid_mode = to;
        self.persist();
    }

    fn step_kid_shelf(&mut self, right: bool) {
        let gone = self.kid_shelf_gone();
        let choices = self.kid_shelf_choices();
        let n = choices.len();
        let at = choices
            .iter()
            .position(|c| *c == self.state.kid_shelf);
        self.state.kid_shelf = choices[match right {
            // From a shelf that is gone, to the first choice.
            true => at.map_or(0, |at| (at + 1) % n),
            false => (at.unwrap_or(0) + n - 1) % n,
        }]
        .clone();
        if gone {
            self.restock_all_games();
            self.mark_hearts();
        }
        self.persist();
    }

    fn confirm_kid_mode(&mut self, mode: KidMode) {
        self.kid_prompt = None;
        self.state.kid_mode = mode;
        self.kid_unlocked = true;
        self.kid_lock_on_close = true;
        self.persist();
    }

    fn lock_kid_on_close(&mut self) {
        if !self.kid_lock_on_close || !matches!(self.phase, Phase::Shelf | Phase::Playing { .. }) {
            return;
        }
        self.kid_lock_on_close = false;
        self.kid_unlocked = false;
        self.shut_all_games();
        self.mark_hearts();
        self.land_for_kid();
        if self.kept_from_child(self.shelves[self.shelf_at].0) {
            self.land_on(self.fallback_shelf());
        }
    }

    pub fn romm_texts(&self) -> [String; 4] {
        let host = self.romm.host();
        let server = match host.is_empty() {
            true => "Not Set".to_string(),
            false if host.chars().count() > ROMM_HOST_SHOWN => {
                let head: String = host.chars().take(ROMM_HOST_SHOWN - 3).collect();
                format!("{head}...")
            }
            false => host.to_string(),
        };
        // The worker says nothing when Wi-Fi goes, nor when it finds the server where it was.
        let online = self.romm_online && self.wifi_up();
        let row = match (self.romm.paired(), online) {
            (false, _) => "SETUP",
            (true, true) => "ONLINE",
            (true, false) => "OFFLINE",
        }
        .to_string();
        let port = self.romm.port.map(|p| p.to_string()).unwrap_or_default();
        let status = match (&self.romm_note, self.romm_saves) {
            (Some(note), _) => note,
            (None, Some(true)) => "Game saves go to the server",
            (None, Some(false)) => "Pair again to send saves",
            (None, None) => "Paired",
        }
        .to_string();
        [row, server, port, status]
    }

    pub fn set_quick_bezel_faces(
        &mut self,
        platform: Platform,
        dim: (TexId, u32, u32),
        lit: (TexId, u32, u32),
    ) {
        self.quick_bezel_faces[bezel_slot(platform)] = Some([dim, lit]);
    }

    pub fn bezel_files(&self, platform: Platform) -> Vec<String> {
        match platform.hardware() == Platform::Gba && !self.framed_panel() {
            true => Vec::new(),
            false => self
                .root()
                .map(|root| crate::bezel::list(root, platform))
                .unwrap_or_default(),
        }
    }

    fn bezel_choices(&self, platform: Platform) -> Vec<BezelPick> {
        let mut choices = vec![BezelPick::None];
        if platform.hardware() != Platform::Gba {
            choices.push(BezelPick::Default);
        }
        if self.framed_panel() {
            choices.push(BezelPick::Ags102);
        }
        let scale = self.resolved_scale(platform);
        choices.extend(
            self.bezel_files(platform)
                .into_iter()
                .filter(|name| slot_store::bezel_scale(name).is_none_or(|s| s == scale))
                .map(BezelPick::File),
        );
        choices
    }

    fn bezel_pick(&mut self, platform: Platform) -> &mut BezelPick {
        match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => {
                &mut self.state.bezel_gba
            }
            #[cfg(feature = "nds")]
            Platform::Nds => &mut self.state.bezel_gba,
            Platform::Gb => &mut self.state.bezel_gb,
            Platform::Gbc => &mut self.state.bezel_gbc,
        }
    }

    pub fn resolved_bezel(&self, platform: Platform) -> BezelPick {
        // A home console's picture is drawn at its own size by the video pass, with no bezel.
        if platform.is_console() {
            return BezelPick::None;
        }
        let pick = match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => &self.state.bezel_gba,
            #[cfg(feature = "nds")]
            Platform::Nds => &self.state.bezel_gba,
            Platform::Gb => &self.state.bezel_gb,
            Platform::Gbc => &self.state.bezel_gbc,
        };
        let choices = self.bezel_choices(platform);
        if choices.contains(pick) {
            return pick.clone();
        }
        let BezelPick::File(name) = pick else {
            return BezelPick::None;
        };
        slot_store::bezel_for_scale(name, self.resolved_scale(platform))
            .map(BezelPick::File)
            .filter(|swapped| choices.contains(swapped))
            .unwrap_or(BezelPick::None)
    }

    /// The frame around the game being played: its profile's, else the one its console has.
    pub fn shown_bezel(&self, platform: Platform) -> BezelPick {
        if platform.is_console() {
            return BezelPick::None;
        }
        self.seated_cart()
            .map(|cart| self.profile_of(cart))
            // The choices are files of the card: read only for a profile that brings a frame.
            .filter(|profile| profile.bezel(&[]).is_some())
            .and_then(|profile| profile.bezel(&self.bezel_choices(platform)))
            .unwrap_or_else(|| self.resolved_bezel(platform))
    }

    pub fn overlay_frame(&self) -> (u32, u32) {
        match slot_gfx::fills(self.panel) {
            true => slot_gfx::panel_pixels(self.panel),
            false => (slot_gfx::OUT_W, slot_gfx::OUT_H),
        }
    }

    pub fn overlay_entries(&self, platform: Platform) -> Vec<slot_store::OverlayEntry> {
        let frame = self.overlay_frame();
        let Some(root) = self.root() else {
            return Vec::new();
        };
        let now = std::time::Instant::now();
        let mut cache = self
            .overlay_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(scan) = cache.iter().find(|s| {
            s.platform == platform.hardware()
                && s.frame == frame
                && now.duration_since(s.at) < OVERLAY_RESCAN
        }) {
            return scan.entries.clone();
        }
        let entries = crate::overlay::usable(root, platform, frame, frame);
        cache.retain(|s| s.platform != platform.hardware());
        cache.push(OverlayScan {
            platform: platform.hardware(),
            frame,
            at: now,
            entries: entries.clone(),
        });
        entries
    }

    fn overlay_pick(&mut self, platform: Platform) -> &mut Option<String> {
        match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => {
                &mut self.state.overlay_gba
            }
            #[cfg(feature = "nds")]
            Platform::Nds => &mut self.state.overlay_nds,
            Platform::Gb => &mut self.state.overlay_gb,
            Platform::Gbc => &mut self.state.overlay_gbc,
        }
    }

    pub fn resolved_overlay(&self, platform: Platform) -> Option<slot_store::OverlayEntry> {
        if platform.is_console() {
            return None;
        }
        let pick = match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => &self.state.overlay_gba,
            #[cfg(feature = "nds")]
            Platform::Nds => &self.state.overlay_nds,
            Platform::Gb => &self.state.overlay_gb,
            Platform::Gbc => &self.state.overlay_gbc,
        };
        let name = pick.as_deref()?;
        self.overlay_entries(platform)
            .into_iter()
            .find(|e| e.name == name)
    }

    pub fn overlay_label(&self, platform: Platform) -> String {
        self.resolved_overlay(platform)
            .map_or_else(|| "Off".to_string(), |e| e.name)
    }

    fn cycle_overlay(&mut self, platform: Platform, right: bool) {
        let mut choices: Vec<Option<String>> = vec![None];
        choices.extend(
            self.overlay_entries(platform)
                .into_iter()
                .map(|e| Some(e.name)),
        );
        let now = self.resolved_overlay(platform).map(|e| e.name);
        let at = choices.iter().position(|c| *c == now).unwrap_or(0);
        let n = choices.len();
        *self.overlay_pick(platform) = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
        .clone();
    }

    pub fn set_quick_overlay_faces(
        &mut self,
        platform: Platform,
        dim: (TexId, u32, u32),
        lit: (TexId, u32, u32),
    ) {
        self.quick_overlay_faces[overlay_slot(platform)] = Some([dim, lit]);
    }

    fn cycle_bezel(&mut self, platform: Platform, right: bool) {
        let choices = self.bezel_choices(platform);
        let key = self.resolved_bezel(platform).key();
        let at = choices.iter().position(|c| c.key() == key).unwrap_or(0);
        let n = choices.len();
        *self.bezel_pick(platform) = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
        .clone();
    }

    pub fn sp_frame(&self) -> bool {
        self.shown_bezel(self.playing_platform()) == BezelPick::Ags102
            && !self.game_layout().panel
    }

    pub fn picture_on_top(&self) -> bool {
        if self.sp_frame() {
            return true;
        }
        let layout = self.game_layout();
        matches!(
            self.shown_bezel(self.playing_platform()),
            BezelPick::File(_)
        ) && self.shown_game_bezel().is_some()
            && !layout.panel
            && slot_gfx::hole_on_top(&self.bezel_column, self.panel, self.picture_in_band(layout))
    }

    fn picture_in_band(&self, layout: GameLayout) -> (f32, f32) {
        let [_, y, _, h] = layout.rect;
        let (top, tall) = match self.source_rect() == WHOLE_TEXTURE {
            true => {
                let rows = self.playing_platform().picture().1 as f32;
                let src = slot_gfx::SRC_H as f32;
                ((src - rows) / 2.0 / src, rows / src)
            }
            false => (0.0, 1.0),
        };
        ((y + h * top) / OUT_H as f32, h * tall / OUT_H as f32)
    }

    pub fn set_game_bezel(&mut self, tex: Option<TexId>) {
        self.game_bezel = tex;
    }

    pub fn set_bezel_column(&mut self, column: Vec<u8>) {
        self.bezel_column = column;
    }

    pub fn shown_game_bezel(&self) -> Option<TexId> {
        if self.picture_fills() || self.table_panel() {
            return None;
        }
        if self.shown_bezel(self.playing_platform()) == BezelPick::Default
            && self.bezel_art().is_none()
        {
            return None;
        }
        self.game_bezel
    }

    pub fn bezel_art(&self) -> Option<BezelArt> {
        if self.picture_fills() || self.table_panel() {
            return None;
        }
        let gba = self.playing_platform().hardware() == Platform::Gba;
        match (self.picture().0, self.framed_panel()) {
            (Sizing::Band, _) => Some(BezelArt::Default),
            _ if gba => None,
            (Sizing::Integer, false) => Some(BezelArt::Default),
            (Sizing::Integer, true) => Some(BezelArt::Integer4x3),
            (Sizing::Fit, false) => Some(BezelArt::Fit3x2),
            (Sizing::Fit, true) => Some(BezelArt::Fit4x3),
            (Sizing::Panel, _) => None,
        }
    }

    pub fn wallpaper_files(&self) -> Vec<String> {
        let Some(root) = self.root() else {
            return Vec::new();
        };
        self.wallpaper_listing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .files(root, std::time::Instant::now())
    }

    fn install_wallpapers(&mut self, root: &Path) {
        self.give_collection_art(root);
        match crate::wallpaper::give_h700(root) {
            Ok(true) => {
                let retired = matches!(&self.state.wallpaper, WallpaperPick::File(name)
                    if ["Salle de jeux SNES.png", "Salon CRT.png", "Arcade de quartier.png",
                        crate::wallpaper::GAME_BOY_CORNER].contains(&name.as_str())
                        && !root.join("Wallpapers").join(name).exists());
                if retired || (!self.state.wallpapers_given && self.state.wallpaper == WallpaperPick::Default) {
                    self.state.wallpaper =
                        WallpaperPick::File(crate::wallpaper::H700_DEFAULT_FILE.into());
                } else if self.state.wallpapers_given && self.state.pixel_wallpapers_given {
                    return;
                }
                self.state.wallpapers_given = true;
                self.state.pixel_wallpapers_given = true;
                if let Err(e) = write_slot_state(root, &self.state) {
                    eprintln!("slot: slot.state: {e}");
                }
            }
            Ok(false) => {
                self.give_wallpapers(root);
                self.give_pixel_wallpapers(root);
                self.rename_slot_wallpapers(root);
                crate::wallpaper::refresh_built_in(root);
                if let Err(e) = crate::wallpaper::give_palettes(root) {
                    eprintln!("slot: retro palettes: {e}");
                }
            }
            Err(e) => eprintln!("slot: H700 wallpapers: {e}"),
        }
    }

    fn give_wallpapers(&mut self, root: &Path) {
        if self.state.wallpapers_given {
            return;
        }
        if let Err(e) = crate::wallpaper::give(root) {
            eprintln!("slot: wallpapers: {e}");
            return;
        }
        self.state.wallpaper = match &self.state.wallpaper {
            WallpaperPick::Default => WallpaperPick::File(crate::wallpaper::FLOPPY_FILE.into()),
            WallpaperPick::Blur => WallpaperPick::File(crate::wallpaper::DESK_BLUR_FILE.into()),
            other => other.clone(),
        };
        self.state.wallpapers_given = true;
        if let Err(e) = write_slot_state(root, &self.state) {
            eprintln!("slot: slot.state: {e}");
        }
    }

    /// slot's desk takes its Floppy name on the card; a pick of it follows.
    fn rename_slot_wallpapers(&mut self, root: &Path) {
        let renamed = crate::wallpaper::rename_slot_files(root);
        let picked = renamed
            .iter()
            .find(|(old, _)| self.state.wallpaper == WallpaperPick::File((*old).into()));
        if let Some((_, new)) = picked {
            self.state.wallpaper = WallpaperPick::File((*new).into());
            if let Err(e) = write_slot_state(root, &self.state) {
                eprintln!("slot: slot.state: {e}");
            }
        }
    }

    fn give_collection_art(&mut self, root: &Path) {
        if self.state.collection_wallpapers_given {
            return;
        }
        match crate::wallpaper::give_collection_art(root) {
            Ok(true) => {
                self.state.collection_wallpapers_given = true;
                if let Err(e) = write_slot_state(root, &self.state) {
                    eprintln!("slot: slot.state: {e}");
                }
            }
            Ok(false) => {}
            Err(e) => eprintln!("slot: collection wallpapers: {e}"),
        }
    }

    fn give_pixel_wallpapers(&mut self, root: &Path) {
        if self.state.pixel_wallpapers_given {
            return;
        }
        if let Err(e) = crate::wallpaper::give_pixel(root) {
            eprintln!("slot: pixel wallpapers: {e}");
            return;
        }
        self.state.pixel_wallpapers_given = true;
        if let Err(e) = write_slot_state(root, &self.state) {
            eprintln!("slot: slot.state: {e}");
        }
    }

    pub fn wallpaper(&self) -> WallpaperPick {
        self.state.wallpaper.clone()
    }

    pub fn resolved_wallpaper(&self) -> WallpaperPick {
        match &self.state.wallpaper {
            WallpaperPick::File(name) if !self.wallpaper_files().iter().any(|n| n == name) => {
                WallpaperPick::None
            }
            other => other.clone(),
        }
    }

    pub fn shown_wallpaper(&mut self) -> Option<String> {
        self.collection_wallpaper = self.collection_wallpaper_here();
        if let Some(name) = &self.collection_wallpaper {
            return Some(name.clone());
        }
        match self.resolved_wallpaper() {
            WallpaperPick::File(name) => Some(name),
            WallpaperPick::Random => self.random_wallpaper(),
            WallpaperPick::Shelf => {
                self.shelf_wallpaper = self.wallpaper_for_shelf();
                self.shelf_wallpaper.clone()
            }
            _ => None,
        }
    }

    fn shown_rack(&self) -> Option<Rack> {
        Some(self.shelves[self.shelf_at].0)
    }

    fn wallpaper_for_shelf(&self) -> Option<String> {
        wallpaper_of_rack(self.shown_rack()?, &self.wallpaper_files())
    }

    fn collection_wallpaper_here(&self) -> Option<String> {
        let Some(Rack::Collection(i)) = self.shown_rack() else { return None; };
        self.wallpaper_of(&self.collection_shelves.shelf(i)?.name)
    }

    fn wallpaper_of(&self, name: &str) -> Option<String> {
        let named = |file: &&String| file.rsplit_once('.').is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(name));
        self.collection_pngs.iter().find(named).map(|file| format!("Collections/{file}"))
    }

    pub fn collection_cover_here(&self) -> Option<String> {
        let Some(Rack::Collection(i)) = self.shown_rack() else { return None; };
        self.cover_of(&self.collection_shelves.shelf(i)?.name)
    }

    /// The cover the player chose for a collection, when its picture is on the card.
    fn cover_of(&self, name: &str) -> Option<String> {
        let cover = self.collections.iter().find(|c| c.name == name)?.cover.as_deref()?;
        let same = |file: &String| file.eq_ignore_ascii_case(cover);
        self.wallpaper_files().into_iter().find(same).or_else(|| {
            self.collection_pngs.iter().find(|file| same(file))
                .map(|file| format!("Collections/{file}"))
        })
    }

    pub(super) fn collection_cover_files(&self) -> Vec<String> {
        let mut files = self.wallpaper_files();
        let mut seen: std::collections::HashSet<_> = files.iter().map(|name| name.to_ascii_lowercase()).collect();
        files.extend(self.collection_pngs.iter().filter(|name| seen.insert(name.to_ascii_lowercase())).cloned());
        files.sort_by_cached_key(|name| slot_store::order_key(name));
        files
    }

    pub fn wallpapers_preload(&self) -> bool {
        self.state.wallpaper == WallpaperPick::Shelf || !self.collection_pngs.is_empty()
            || self.collection_cover_here().is_some()
    }

    pub fn shelf_wallpapers(&self) -> Vec<String> {
        let files = self.wallpaper_files();
        let mut names: Vec<String> = match self.state.wallpaper {
            WallpaperPick::Shelf => self
                .shelves
                .iter()
                .filter(|(rack, _)| *rack != Rack::AllGames || self.kid_one_shelf())
                .filter_map(|(rack, _)| wallpaper_of_rack(*rack, &files))
                .collect(),
            WallpaperPick::File(_) => match self.resolved_wallpaper() {
                WallpaperPick::File(name) => vec![name],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        names.extend(self.collection_pngs.iter().filter_map(|file| {
            let (stem, _) = file.rsplit_once('.')?;
            self.collection_shelves.shelves().iter().any(|s| s.name.eq_ignore_ascii_case(stem))
            .then(|| format!("Collections/{file}"))
        }));
        names.sort();
        names.dedup();
        names
    }

    fn random_wallpaper(&mut self) -> Option<String> {
        if self.random_wallpaper.is_none() {
            let seed = self.wall_secs().unsigned_abs();
            let pick = self
                .root()
                .and_then(|root| crate::wallpaper::pick(root, seed))
                .and_then(|path| Some(path.file_name()?.to_str()?.to_owned()));
            self.random_wallpaper = Some(pick);
        }
        self.random_wallpaper.clone().flatten()
    }

    fn cycle_wallpaper(&mut self, right: bool) {
        // A key press reads the folder again, so a wallpaper deleted a moment ago is never picked.
        *self
            .wallpaper_listing
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Default::default();
        let mut choices = vec![
            WallpaperPick::None,
            WallpaperPick::Random,
            WallpaperPick::Shelf,
        ];
        choices.extend(self.wallpaper_files().into_iter().map(WallpaperPick::File));
        let key = self.resolved_wallpaper().key();
        let at = choices.iter().position(|c| c.key() == key).unwrap_or(0);
        let n = choices.len();
        let next = if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        self.state.wallpaper = choices[next].clone();
    }

    fn grounds(&self) -> [Option<(TexId, u32)>; 3] {
        let ground = self.ground.map(|t| (t, self.ground_w));
        let blur = self.blur.map(|t| (t, self.ground_w)).or(ground);
        let own = self.wallpaper.map(|t| (t, self.wallpaper_size().0));
        [ground, blur, own]
    }

    pub(crate) fn menu_ground(&self) -> Option<slot_ui::MenuGround> {
        let tint = match self.own_wallpaper_shown() {
            true => tint_alpha(self.state.wallpaper_tint),
            false => 0.0,
        };
        self.menu_backdrop()
            .map(|(tex, w)| slot_ui::MenuGround { tex, w, tint })
    }

    fn menu_backdrop(&self) -> Option<(TexId, u32)> {
        let [_, blur, own] = self.grounds();
        if self.collection_wallpaper.is_some() {
            return own;
        }
        match &self.state.wallpaper {
            WallpaperPick::None => None,
            WallpaperPick::Default | WallpaperPick::Blur => blur,
            WallpaperPick::Random if !self.random_drawn() => None,
            WallpaperPick::Shelf if self.shelf_wallpaper.is_none() => None,
            WallpaperPick::File(_) | WallpaperPick::Random | WallpaperPick::Shelf => own,
        }
    }

    fn draw_background(&self, out: &mut Vec<Draw>) {
        let [ground, blur, own] = self.grounds();
        let face = match &self.state.wallpaper {
            _ if self.collection_wallpaper.is_some() => own,
            WallpaperPick::None => None,
            WallpaperPick::Default => ground,
            WallpaperPick::Random if !self.random_drawn() => None,
            WallpaperPick::Shelf if self.shelf_wallpaper.is_none() => None,
            WallpaperPick::Blur => blur,
            WallpaperPick::File(_) | WallpaperPick::Random | WallpaperPick::Shelf => own,
        };
        draw_ground(self.canvas(), face, out);
        let alpha = tint_alpha(self.state.wallpaper_tint);
        if alpha > 0.0 && self.own_wallpaper_shown() {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: self.canvas().w,
                h: self.canvas().h,
                colour: [0.0, 0.0, 0.0, alpha],
            });
        }
    }

    fn own_wallpaper_shown(&self) -> bool {
        if self.collection_wallpaper.is_some() {
            return self.wallpaper.is_some();
        }
        match self.state.wallpaper {
            WallpaperPick::File(_) => self.wallpaper.is_some(),
            WallpaperPick::Random => self.random_drawn() && self.wallpaper.is_some(),
            WallpaperPick::Shelf => self.shelf_wallpaper.is_some() && self.wallpaper.is_some(),
            _ => false,
        }
    }

    pub fn hidden_rows(&self) -> Vec<QuickRow> {
        let hidden = self.hidden_rows_any_panel();
        #[cfg(feature = "nds")]
        let hidden = {
            let mut hidden = hidden;
            if !self.two_panels {
                hidden.push(QuickRow::FetchBoxArt);
            }
            hidden
        };
        hidden
    }

    fn hidden_rows_any_panel(&self) -> Vec<QuickRow> {
        let own = matches!(
            self.state.wallpaper,
            WallpaperPick::File(_) | WallpaperPick::Random | WallpaperPick::Shelf
        );
        let mut hidden = Vec::new();
        self.hide_game_screen_rows(&mut hidden);
        // They are about the game in front, and not for a child to change.
        if self.kid_locked() || self.selected_cart().is_none() {
            hidden.extend([QuickRow::GameNotes, QuickRow::KeptCopies]);
        }
        if self.kid_locked() || !self.shelf_has_booklet {
            hidden.push(QuickRow::GameBooklet);
        }
        if self.kid_locked() || !self.shelf_has_guide {
            hidden.push(QuickRow::GameGuide);
        }
        if self.kid_locked() || !self.shelf_has_description {
            hidden.push(QuickRow::ShelfDescription);
        }
        if self.kid_locked() || self.selected_cart().is_none() {
            hidden.push(QuickRow::GameBox);
        }
        if self.kid_locked() || !self.shelf_has_preview {
            hidden.push(QuickRow::GamePreview);
        }
        if self.state.kid_mode != KidMode::OneShelf {
            hidden.push(QuickRow::KidShelf);
        }
        if self.state.kid_mode != KidMode::OneShelf || !self.kid_picked() {
            hidden.push(QuickRow::KidGames);
        }
        if !self.music.loaded() {
            hidden.push(QuickRow::TurnOffMusic);
        }
        // The music player has a screen of its own.
        if self.on_music() || self.on_collection_wall() {
            hidden.push(QuickRow::ShelfView);
        }
        if self.kid_locked() {
            hidden.extend([QuickRow::Nickname, QuickRow::TestVersions]);
        }
        if !own {
            hidden.push(QuickRow::WallpaperTint);
        }
        // A SNES game's core is picked on its cart with START, like a Game Boy's.
        hidden.push(QuickRow::SnesCore);
        if self.lidless() {
            hidden.push(QuickRow::LidOff);
        }
        if !self.framed_panel() {
            hidden.push(QuickRow::GbaBezel);
        }
        self.hide_profile_rows(&mut hidden);
        for (row, platform) in [
            (QuickRow::GbaOverlay, Platform::Gba),
            (QuickRow::GbOverlay, Platform::Gb),
            (QuickRow::GbcOverlay, Platform::Gbc),
        ] {
            if self.overlay_entries(platform).is_empty() {
                hidden.push(row);
            }
        }
        for (row, platform) in [
            (QuickRow::GbaScale, Platform::Gba),
            (QuickRow::GbScale, Platform::Gb),
            (QuickRow::GbcScale, Platform::Gbc),
        ] {
            if self.scale_choices(platform).len() < 2 {
                hidden.push(row);
            }
        }
        for (row, platform) in [
            (QuickRow::GbStretch, Platform::Gb),
            (QuickRow::GbcStretch, Platform::Gbc),
        ] {
            if self.stretch_choices(platform).len() < 2 {
                hidden.push(row);
            }
        }
        if !self.left_stick {
            hidden.push(QuickRow::LeftStick);
        }
        if !self.server_allowed() {
            hidden.push(QuickRow::Server);
        }
        if self.wifi_probe.is_some() {
            hidden.extend([QuickRow::Network, QuickRow::Wifi]);
        }
        if self.state.wifi_off {
            hidden.push(QuickRow::Networks);
        }
        if self.headset.is_none() {
            hidden.push(QuickRow::Headset);
        }
        if !cfg!(feature = "romm") {
            hidden.push(QuickRow::Romm);
        }
        if self.sync_peers.is_empty() {
            hidden.extend(QuickRow::SYNC_LINKED);
        }
        match self.romm.paired() {
            true => hidden.extend(QuickRow::ROMM_SETUP),
            false => hidden.extend(QuickRow::ROMM_PAIRED),
        }
        match self.ra.account() {
            Some(_) => hidden.push(QuickRow::RaSignIn),
            None => hidden.extend(QuickRow::RA_SIGNED_IN),
        }
        if self.romm.protocol == crate::romm::Protocol::Http {
            hidden.push(QuickRow::RommSelfSigned);
        }
        hidden
    }

    pub fn lid_off_min(&self) -> u8 {
        match (self.state.lid_off_min, &self.power) {
            (Some(min), _) => min,
            (None, Some(power)) => (power.timeout().as_secs() / 60) as u8,
            (None, None) => 3,
        }
    }

    fn random_drawn(&self) -> bool {
        matches!(self.random_wallpaper, Some(Some(_)))
    }

    pub fn set_sticker_face(&mut self, face: TexId, w: u32, h: u32) {
        self.sticker_face = Some((face, w, h));
    }

    pub fn set_clock_faces(&mut self, faces: ClockFaces) {
        self.clock_faces = Some(faces);
    }

    pub fn set_clock_legend_faces(&mut self, legends: [[(TexId, u32); 5]; 2]) {
        self.clock_legends = Some(legends);
    }

    pub fn set_clock_title_face(&mut self, title: (TexId, u32, u32)) {
        self.clock_title = Some(title);
    }

    pub fn set_heart_face(&mut self, face: TexId, w: u32, h: u32) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_heart(face, w, h);
        }
    }

    pub fn set_check_face(&mut self, face: TexId, w: u32, h: u32) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_check(face, w, h);
        }
    }

    /// Hearts the favorites and checks the finished games, on every shelf.
    fn mark_hearts(&mut self) {
        let favorites = game_set(&self.state.favorites);
        let finished = game_set(&self.state.finished);
        for (_, shelf) in &mut self.shelves {
            shelf.mark_hearted(|c| favorites.contains(&(c.platform, c.stem.as_str())));
            shelf.mark_finished(|c| finished.contains(&(c.platform, c.stem.as_str())));
        }
    }

    pub fn set_cart_shadow(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_shadow(face);
        }
    }

    pub fn set_case_shadow(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_case_shadow(face);
        }
    }

    pub fn set_gb_cart_shadows(&mut self, notched: TexId, rounded: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_gb_shadow(GbShell::Notched, notched);
            shelf.set_gb_shadow(GbShell::Rounded, rounded);
        }
    }

    pub fn set_cart_backing(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_backing(face);
        }
    }

    pub fn set_gb_cart_backings(&mut self, notched: TexId, rounded: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_gb_backing(GbShell::Notched, notched);
            shelf.set_gb_backing(GbShell::Rounded, rounded);
        }
    }

    pub fn set_ground(&mut self, face: TexId) {
        self.ground = Some(face);
    }

    pub fn set_ground_width(&mut self, w: u32) {
        self.ground_w = w;
    }

    pub fn set_blur(&mut self, face: TexId) {
        self.blur = Some(face);
    }

    pub fn set_wallpaper(&mut self, face: TexId) {
        self.wallpaper = Some(face);
    }

    pub fn show_collection_cover(&mut self, name: String, face: TexId) {
        self.collection_wallpaper = Some(name);
        self.set_wallpaper(face);
    }

    pub(crate) fn clear_wallpaper(&mut self) {
        self.wallpaper = None;
        self.collection_wallpaper = None;
    }

    pub fn set_wifi_faces(&mut self, faces: [[slot_ui::NetFace; 4]; 2]) {
        self.wifi_faces = Some(faces);
    }

    fn wifi_face(&self) -> Option<slot_ui::NetFace> {
        let faces = self.wifi_faces?;
        Some(faces[usize::from(self.light())][usize::from(self.wifi_bars.min(3))])
    }

    pub fn set_bolt_face(&mut self, bolt: TexId) {
        self.bolt = Some(bolt);
    }

    pub fn set_hud_bolt_face(&mut self, bolt: TexId) {
        self.hud_bolt = Some(bolt);
    }

    pub fn set_slot_faces(&mut self, back: TexId, front: TexId) {
        self.slot_faces = Some((back, front));
    }

    pub fn set_shelf_platform_face(&mut self, face: TexId, w: u32, h: u32) {
        self.shelf_platform = slot_ui::Printed::new(face, w);
        self.shelf_platform_h = h;
    }

    pub fn shelf_platform_missing(&self) -> bool {
        self.shelf_platform.face.is_none()
    }

    pub fn clear_shelf_platform(&mut self) {
        self.shelf_platform = slot_ui::Printed::default();
    }

    /// What is said for a moment in the place of the game's title. The shelf's name is in its
    /// header, at the top of the wall.
    pub fn slot_text(&self) -> Option<String> {
        // On a collection a jump to a letter shows the game's title at once, as a step does.
        if self.on_collection() || self.on_music() || self.on_collection_wall() || self.wall_above().is_some() {
            return None;
        }
        if let Some(letter) = self.slot_letter {
            return Some(letter.to_string());
        }
        let (done, total) = self.finished_on_shelf()?;
        Some(slot_ui::i18n::tr(&format!("{done}/{total} finished")).into_owned())
    }

    /// A console's shelf with games marked Finished on it: how many, out of how many.
    pub fn finished_on_shelf(&self) -> Option<(usize, usize)> {
        let (Rack::Of(_), shelf) = &self.shelves[self.shelf_at] else {
            return None;
        };
        // Asked at every frame: the marks `mark_hearts` left, not the list again.
        let done = shelf.finished_count();
        (done > 0).then_some((done, shelf.carts.len()))
    }

    pub fn title_text(&self) -> Option<String> {
        if !self.state.show_titles {
            return None;
        }
        let shelf = self.shelf();
        shelf.carts.get(shelf.index).map(slot_ui::label_text)
    }

    /// Why the selected game is where it is, on a shelf Sort By puts in order.
    pub fn reason_text(&self) -> Option<String> {
        self.reason_of(self.selected_cart()?)
    }

    /// The same for `cart`, a game of the shelf in front.
    fn reason_of(&self, cart: &Cart) -> Option<String> {
        let rack = self.shelves[self.shelf_at].0;
        if self.state.shelf_sort == ShelfSort::Name || !rack.follows_habits() {
            return None;
        }
        let local = |utc: u64| (utc > 0).then(|| self.state.zone.local(utc as i64));
        let (unread, habit) = if self.state.shelf_sort == ShelfSort::Added {
            let came = self.arrivals.of(cart.platform, &cart.stem).and_then(|a| a.at);
            (self.arrivals.unread(), came.map(|at| Habit { secs: 0, at: local(at) }))
        } else {
            let log = self.habits.of(cart.platform, &cart.stem);
            let played = log.games().first().map(|p| Habit { secs: p.secs, at: local(p.at) });
            (log.unread(), played)
        };
        if unread {
            return None;
        }
        habit_line(self.state.shelf_sort, habit, local(slot_store::play_date(self.utc_secs())))
    }

    pub fn set_shelf_reason_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.shelf_reason = face.map(|(tex, w, h)| (slot_ui::Printed::new(tex, w), h));
    }

    pub fn set_shelf_title_face(&mut self, face: TexId, w: u32, h: u32) {
        self.shelf_title = slot_ui::Printed::new(face, w);
        self.shelf_title_h = h;
    }

    pub fn clear_shelf_title(&mut self) {
        self.shelf_title = slot_ui::Printed::default();
    }

    /// The name the header says: the shelf's, or the collection's a page is about.
    pub fn shelf_header_view(&self) -> Option<String> {
        if self.collection_list.as_ref().is_some_and(crate::collection_list::CollectionList::picking_cover) {
            return Some(slot_ui::i18n::tr(crate::collection_list::COVER).into_owned());
        }
        if let Some(name) = self.collection_list.as_ref().and_then(|l| l.about()) {
            return Some(name.to_owned());
        }
        match self.shelves[self.shelf_at].0 {
            Rack::Collection(i) => self.collection_shelves.shelf(i).map(|s| s.name.clone()),
            Rack::Of(Platform::Psp) => self.has_header().then(|| "PSP".to_owned()),
            rack => self.has_header().then(|| slot_ui::i18n::tr(rack.name()).into_owned()),
        }
    }

    /// The drawing before the name: a collection has none, nor a page of the collections.
    pub fn header_emblem(&self) -> Option<slot_ui::Emblem> {
        if self.collection_list.is_some() {
            return None;
        }
        match self.shelves[self.shelf_at].0 {
            Rack::Of(p) => Some(slot_ui::Emblem::Console(p)),
            Rack::Recents => Some(slot_ui::Emblem::Recents),
            Rack::Favorites => Some(slot_ui::Emblem::Favorites),
            Rack::Wall => Some(slot_ui::Emblem::Collections),
            Rack::Music => Some(slot_ui::Emblem::Music),
            Rack::Collection(_) | Rack::AllGames => None,
        }
    }

    /// The shelf in front says its name at the top. In Visibility a console's says there what START
    /// does; the music has a name in its own picture, and a shelf with no game none.
    fn has_header(&self) -> bool {
        let named = self.on_collection() || self.on_collection_wall() || self.wall_above().is_some();
        let games = !self.shelf().carts.is_empty() && !self.editing_visibility && !self.on_music();
        named || games || self.list_shown() || self.grid_shown()
    }

    /// The header is drawn under the games of a row, never over the tall ones; over the pages of
    /// the other views, which go by under it.
    fn header_under_row(&self) -> bool {
        !(self.list_shown() || self.grid_shown() || self.wall_shown())
    }

    fn draw_header(&self, out: &mut Vec<Draw>) {
        if !self.has_header() {
            return;
        }
        // Dimmed with the row, on the row's own terms: the core picker open over a selected game.
        let dim = match (self.core_picker_shown(), self.selected_stem()) {
            (Some(picker), Some(_)) => 1.0 + (CORE_PICKER_DIM - 1.0) * ease(picker.openness(self.now())),
            _ => 1.0,
        };
        slot_ui::draw_shelf_header(self.canvas(), self.shelf_header, dim, out);
    }

    /// The bar's battery, network and time.
    pub(crate) fn draw_shelf_footer(&self, out: &mut Vec<Draw>) {
        self.draw_status_footer(out);
        if self.wifi_up() {
            slot_ui::draw_wifi_icon(self.canvas(), self.gauge(), self.wifi_face(), out);
        }
        self.draw_kid_icon(out);
    }

    /// The achievements' gauge when the wall shows it: not while picking or editing, nor where
    /// the reason has its line under the title.
    pub fn shown_trophy_gauge(&self) -> Option<(TexId, u32, u32)> {
        let editing = self.edit.is_some() && self.core_picker_shown().is_none();
        let free = self.list_shown() || self.shelf_reason.is_none();
        self.ach.plate_face().filter(|_| free && !editing && self.collection_list.is_none())
    }

    pub fn set_shelf_header_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.shelf_header = face;
    }

    fn title_alpha(&self) -> f32 {
        match self.state.show_titles {
            true => self.game_words_alpha(),
            false => 0.0,
        }
    }

    /// The title's and the reason's: they come once `slot_text` is gone.
    fn game_words_alpha(&self) -> f32 {
        // Over a grid nothing else is in their place.
        if self.grid_shown() {
            return 1.0;
        }
        if (self.name_pending && self.slot_text().is_some()) || self.shelf().gliding() {
            return 0.0;
        }
        // The title replaces it without fading.
        1.0 - self.slot_name_alpha() / SLOT_NAME_ALPHA
    }

    pub fn shelf_platform_name(&self) -> Option<&str> {
        if !self.wall_there() {
            self.next_shelf(1)?;
        }
        Some(self.rack_name(self.shelves[self.shelf_at].0))
    }

    pub fn set_battery_percent_face(&mut self, face: TexId, w: u32) {
        self.battery_percent = slot_ui::Printed::new(face, w);
    }

    fn gauge(&self) -> slot_ui::Gauge {
        slot_ui::Gauge {
            battery: self.battery,
            percent: self.battery_percent,
            display: self.state.battery_display,
        }
    }

    pub fn set_shelf_clock_face(&mut self, face: TexId, w: u32) {
        self.shelf_clock = slot_ui::Printed::new(face, w);
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn carts(&self) -> impl Iterator<Item = &Cart> {
        self.shelves
            .iter()
            .filter(|(r, _)| r.platform().is_some())
            .flat_map(|(_, shelf)| shelf.carts.iter())
    }

    pub fn seated_cart(&self) -> Option<&Cart> {
        let stem = match &self.phase {
            Phase::Inserting { cart, .. }
            | Phase::Playing { cart }
            | Phase::Ejecting { cart, .. }
            | Phase::Polaroids { cart } => cart,
            Phase::Doze { cart: Some(cart) } => cart,
            _ => return None,
        };
        self.shelf()
            .carts
            .iter()
            .find(|c| c.stem == *stem && self.seated_platform.is_none_or(|p| c.platform == p))
    }

    pub fn set_faces(&mut self, faces: Vec<TexId>) {
        let mut faces = faces.into_iter();
        for (_, shelf) in &mut self.shelves {
            let n = shelf.carts.len();
            shelf.set_faces(faces.by_ref().take(n).collect());
        }
    }

    pub fn face_wants(&self) -> Vec<FaceWant> {
        let here = self.shelf();
        let screen = if self.grid_shown() {
            self.games_shown(self.shelf_at)
        } else {
            here.on_screen()
        };
        let wall = self.wall_carts();
        let mut wants: Vec<(usize, usize)> = screen.iter().map(|i| (self.shelf_at, *i)).collect();
        wants.extend(&wall);
        for at in self.neighbour_shelves() {
            wants.extend(self.games_shown(at).into_iter().map(|i| (at, i)));
        }
        wants.extend(
            self.games_near(FACE_AHEAD)
                .into_iter()
                .filter(|i| !screen.contains(i))
                .map(|i| (self.shelf_at, i)),
        );
        let mut wants: Vec<FaceWant> = wants
            .into_iter()
            .filter(|(at, i)| self.shelves[*at].1.wants_face(*i))
            .map(|(shelf, index)| FaceWant {
                shelf,
                index,
                on_screen: shelf == self.shelf_at && screen.contains(&index),
                opens: false,
            })
            .collect();
        // What a case holds comes after every picture, but before them all once it is on its way.
        let moving = matches!(self.phase, Phase::Inserting { .. } | Phase::Ejecting { .. }) && self.case_in_hand();
        let index = here.index;
        if !here.holds_inside(index) && (moving || (wants.is_empty() && here.opens_case(index))) {
            wants.retain(|w| (w.shelf, w.index) != (self.shelf_at, index));
            wants.insert(0, FaceWant { shelf: self.shelf_at, index, on_screen: moving, opens: true });
        }
        wants
    }

    pub fn face_cart(&self, shelf: usize, index: usize) -> Option<&Cart> {
        self.shelves.get(shelf)?.1.carts.get(index)
    }

    pub fn set_cart_face(&mut self, shelf: usize, index: usize, tex: TexId) -> Option<TexId> {
        self.shelves.get_mut(shelf)?.1.set_face(index, tex)
    }

    pub fn set_cart_interior(&mut self, shelf: usize, index: usize, tex: TexId) -> Option<TexId> {
        self.shelves.get_mut(shelf)?.1.set_interior(index, tex)
    }

    pub fn take_cart_interior(&mut self, shelf: usize, index: usize) -> Option<TexId> {
        self.shelves.get_mut(shelf)?.1.take_interior(index)
    }

    pub fn shed_faces(&mut self) -> Vec<TexId> {
        let neighbours: Vec<_> = self.neighbour_shelves().into_iter().map(|at| (at, self.games_shown(at))).collect();
        let (page, beside, wall) = (self.games_shown(self.shelf_at), self.grid_beside(), self.wall_carts());
        let in_front = (self.shelf_at, self.shelf().index);
        let mut shed = std::mem::take(&mut self.orphaned);
        for (at, (_, shelf)) in self.shelves.iter_mut().enumerate() {
            let keep = if at == self.shelf_at {
                let cased = shelf.carts.get(shelf.index).is_some_and(|c| slot_ui::in_case(c.platform));
                let near = if cased { CASE_KEEP } else { FACE_KEEP };
                [&shelf.around(near)[..], &page, &beside].concat()
            } else {
                neighbours.iter().find(|(near, _)| *near == at).map_or(Vec::new(), |(_, shown)| shown.clone())
            };
            for i in 0..shelf.carts.len() {
                let gone = !keep.contains(&i) && !wall.contains(&(at, i));
                if gone {
                    shed.extend(shelf.take_face(i));
                }
                if gone || (slot_ui::in_case(shelf.carts[i].platform) && (at, i) != in_front) {
                    shed.extend(shelf.take_interior(i));
                }
            }
        }
        shed
    }

    fn neighbour_shelves(&self) -> Vec<usize> {
        let mut out = Vec::new();
        // The wall has enough of its own: with theirs it would hold more than a shelf does.
        if self.wall_shown() {
            return out;
        }
        for by in [1, -1] {
            if let Some(at) = self.next_shelf(by) {
                if !out.contains(&at) {
                    out.push(at);
                }
            }
        }
        out
    }

    pub fn set_snapshot(&mut self, snapshot: Box<dyn Snapshot>) {
        self.snapshot = Some(snapshot);
    }

    pub fn set_core(&mut self, core: Core) {
        self.core = core;
    }

    pub fn set_platform(&mut self, platform: Platform) {
        self.platform = platform;
    }

    pub fn set_named_core(&mut self, named: bool) {
        self.named_core = named;
    }

    pub fn set_video_mode(&mut self, mode: VideoMode) {
        self.video_mode = mode;
    }

    pub fn source_rect(&self) -> [f32; 4] {
        self.picture().1
    }

    fn picture(&self) -> (Sizing, [f32; 4]) {
        if self.ds_fills() {
            return (Sizing::Panel, WHOLE_TEXTURE);
        }
        let platform = self.playing_platform();
        match self.seated_cart().and_then(|cart| self.game_screens.get(cart).framing) {
            Some(Framing::Actual(scale)) if !platform.is_console() => {
                return video_mode::picture_for(platform, VideoMode::Actual, scale, Stretch::Classic);
            }
            Some(Framing::Stretch(stretch)) if !platform.is_console() => {
                return video_mode::picture_for(platform, VideoMode::Stretch, Scale::SpFrame, stretch);
            }
            _ => {}
        }
        video_mode::picture_for(
            platform,
            self.video_mode,
            self.drawn_scale(platform),
            self.resolved_stretch(platform),
        )
    }

    fn scale_of(&self, platform: Platform) -> Scale {
        match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => self.state.scale_gba,
            #[cfg(feature = "nds")]
            Platform::Nds => self.state.scale_gba,
            Platform::Gb => self.state.scale_gb,
            Platform::Gbc => self.state.scale_gbc,
        }
    }

    fn stretch_of(&self, platform: Platform) -> Stretch {
        match platform {
            Platform::Gb => self.state.stretch_gb,
            Platform::Gbc => self.state.stretch_gbc,
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => Stretch::Classic,
            #[cfg(feature = "nds")]
            Platform::Nds => Stretch::Classic,
        }
    }

    pub fn game_layout(&self) -> GameLayout {
        let (sizing, source) = self.picture();
        self.layout_of(self.playing_platform(), sizing, source)
    }

    fn layout_of(&self, platform: Platform, sizing: Sizing, source: [f32; 4]) -> GameLayout {
        // The video pass fits a home console's own picture into the whole panel itself.
        if platform.is_console() {
            return slot_gfx::game_layout(self.panel, (320, 240), Sizing::Panel);
        }
        #[cfg(feature = "nds")]
        if platform == Platform::Nds {
            return slot_gfx::game_layout(self.panel, platform.picture(), sizing);
        }
        let picture = match source == WHOLE_TEXTURE {
            true => (slot_gfx::SRC_W, slot_gfx::SRC_H),
            false => platform.picture(),
        };
        slot_gfx::game_layout(self.panel, picture, sizing)
    }

    fn shown_as(
        &self,
        platform: Platform,
        mode: VideoMode,
        scale: Scale,
        stretch: Stretch,
    ) -> (bool, [i32; 4]) {
        let (sizing, source) = video_mode::picture_for(platform, mode, scale, stretch);
        let layout = self.layout_of(platform, sizing, source);
        let (_, crop) =
            video_mode::picture_for(platform, VideoMode::Actual, Scale::Integer, stretch);
        let [rx, ry, rw, rh] = layout.rect;
        let at = |from: f32, len: f32, off: f32, src: f32, size: f32| {
            ((from + (off - src) / len * size) * 100.0).round() as i32
        };
        (
            layout.panel,
            [
                at(rx, source[2], crop[0], source[0], rw),
                at(ry, source[3], crop[1], source[1], rh),
                (crop[2] / source[2] * rw * 100.0).round() as i32,
                (crop[3] / source[3] * rh * 100.0).round() as i32,
            ],
        )
    }

    fn scale_candidates(platform: Platform) -> &'static [Scale] {
        match platform.hardware() {
            Platform::Gba => &[Scale::Fit, Scale::Integer, Scale::FullScreen],
            _ => &[Scale::SpFrame, Scale::Integer, Scale::Fit],
        }
    }

    pub fn scale_choices(&self, platform: Platform) -> Vec<Scale> {
        let mut seen = Vec::new();
        let mut choices = Vec::new();
        for &scale in Self::scale_candidates(platform) {
            let shown = self.shown_as(platform, VideoMode::Actual, scale, Stretch::Classic);
            match seen.iter().position(|s| *s == shown) {
                Some(at) if choices[at] == Scale::SpFrame => choices[at] = scale,
                Some(_) => {}
                None => {
                    seen.push(shown);
                    choices.push(scale);
                }
            }
        }
        choices
    }

    pub fn stretch_choices(&self, platform: Platform) -> Vec<Stretch> {
        if platform.hardware() == Platform::Gba {
            return Vec::new();
        }
        let mut seen = Vec::new();
        let mut choices = Vec::new();
        for stretch in [Stretch::Classic, Stretch::FullScreen] {
            let shown = self.shown_as(platform, VideoMode::Stretch, Scale::SpFrame, stretch);
            if !seen.contains(&shown) {
                seen.push(shown);
                choices.push(stretch);
            }
        }
        choices
    }

    pub fn resolved_scale(&self, platform: Platform) -> Scale {
        let stored = self.scale_of(platform);
        let shown = self.shown_as(platform, VideoMode::Actual, stored, Stretch::Classic);
        self.scale_choices(platform)
            .into_iter()
            .find(|&c| {
                c == stored
                    || self.shown_as(platform, VideoMode::Actual, c, Stretch::Classic) == shown
            })
            .or_else(|| self.scale_choices(platform).first().copied())
            .unwrap_or_default()
    }

    fn drawn_scale(&self, platform: Platform) -> Scale {
        let stored = self.scale_of(platform);
        let shown = self.shown_as(platform, VideoMode::Actual, stored, Stretch::Classic);
        Self::scale_candidates(platform)
            .iter()
            .copied()
            .find(|&c| self.shown_as(platform, VideoMode::Actual, c, Stretch::Classic) == shown)
            .unwrap_or(stored)
    }

    pub fn resolved_stretch(&self, platform: Platform) -> Stretch {
        let stored = self.stretch_of(platform);
        let shown = self.shown_as(platform, VideoMode::Stretch, Scale::SpFrame, stored);
        self.stretch_choices(platform)
            .into_iter()
            .find(|&c| {
                c == stored
                    || self.shown_as(platform, VideoMode::Stretch, Scale::SpFrame, c) == shown
            })
            .unwrap_or_default()
    }

    fn cycle_scale(&mut self, platform: Platform, right: bool) {
        let choices = self.scale_choices(platform);
        let at = choices
            .iter()
            .position(|&c| c == self.resolved_scale(platform))
            .unwrap_or(0);
        let n = choices.len();
        let to = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }];
        match platform {
            Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => {
                self.state.scale_gba = to
            }
            #[cfg(feature = "nds")]
            Platform::Nds => self.state.scale_gba = to,
            Platform::Gb => self.state.scale_gb = to,
            Platform::Gbc => self.state.scale_gbc = to,
        }
    }

    fn cycle_stretch(&mut self, platform: Platform, right: bool) {
        let choices = self.stretch_choices(platform);
        let Some(at) = choices
            .iter()
            .position(|&c| c == self.resolved_stretch(platform))
        else {
            return;
        };
        let n = choices.len();
        let to = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }];
        match platform {
            Platform::Gbc => self.state.stretch_gbc = to,
            _ => self.state.stretch_gb = to,
        }
    }

    pub fn picture_fills(&self) -> bool {
        // A home console's picture is placed by the video pass, with no bezel around it.
        if self.playing_platform().is_console() {
            return true;
        }
        match self.playing_platform().hardware() {
            Platform::Gba => self.picture().0 == Sizing::Panel && self.game_layout().panel,
            _ => self.video_mode == VideoMode::Stretch,
        }
    }

    fn slot_owns_the_shoulders(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. })
            && self.platform.hardware() != Platform::Gba
            && !self.platform.is_console()
    }

    pub fn taken_buttons(&self) -> Vec<Btn> {
        if !self.slot_owns_the_shoulders() {
            return Vec::new();
        }
        [Btn::L1, Btn::R1]
            .into_iter()
            .filter(|b| !self.bound_to_game(*b))
            .collect()
    }

    fn bound_to_game(&self, b: Btn) -> bool {
        let controls = self.playing_controls();
        GameButton::of(self.platform)
            .iter()
            .filter_map(|g| controls.game(*g))
            .chain(self.ds_buttons().into_iter().flatten())
            .any(|x| x.modifier.is_none() && crate::input::device_btn(x.button) == b)
    }

    pub fn controls(&self) -> Controls {
        self.controls
    }

    pub fn shortcuts(&self) -> ShortcutKeys {
        self.shortcuts
    }

    pub fn set_printer_face(&mut self, tex: TexId) {
        self.studio_printer = Some(tex);
    }

    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    pub fn capture_row(&self) -> Option<QuickRow> {
        self.capture.map(|c| c.row)
    }

    fn start_capture(&mut self, row: QuickRow) {
        self.capture = Some(BindCapture {
            row,
            menu: false,
            first: None,
        });
    }

    pub fn capture_input(&mut self, ev: RawEvent) {
        let Some(mut c) = self.capture else {
            return;
        };
        let pairs = c.row.game_button().is_none() && !c.row.local_binds();
        match ev {
            RawEvent::Down(Btn::Menu) if c.first.is_none() => c.menu = true,
            RawEvent::Up(Btn::Menu) if c.menu => {
                self.capture = None;
                return;
            }
            RawEvent::Down(b) => {
                if let Some(button) = crate::input::btn_device(b) {
                    let binding = match (c.menu, c.first) {
                        (true, _) => Binding::with(Modifier::Menu, button),
                        (false, Some(first)) => Binding::pair(first, button),
                        (false, None) if pairs => {
                            c.first = Some(button);
                            self.capture = Some(c);
                            return;
                        }
                        (false, None) => Binding::plain(button),
                    };
                    return self.bind(c.row, binding);
                }
            }
            RawEvent::Up(b) => {
                if let Some(first) = c.first.filter(|f| crate::input::btn_device(b) == Some(*f)) {
                    return self.bind(c.row, Binding::plain(first));
                }
            }
        }
        self.capture = Some(c);
    }

    fn bind(&mut self, row: QuickRow, binding: Option<Binding>) {
        self.capture = None;
        self.set_binding(row, binding);
        if let Some(other) = self.clash(row) {
            let now = self.now();
            self.hud.toast(Toast::Duplicate(other), now);
        }
    }

    pub fn clash(&self, row: QuickRow) -> Option<QuickRow> {
        self.local_clash(row).or_else(|| self.binding_table().clash(row))
    }

    pub fn binding_table(&self) -> crate::input::Table {
        if self.kid_locked() {
            return crate::input::Table::kid(
                &self.controls,
                &self.shortcuts,
                &self.carousel,
                self.state.kid_mode,
            );
        }
        crate::input::Table::new(&self.controls, &self.shortcuts, &self.carousel)
    }

    /// The buttons as they are set and in use now: what the gestures go by, and what
    /// [`Self::buttons_here`] tells.
    pub fn button_entries(&self) -> Vec<Entry> {
        let mut entries = self.binding_table().entries();
        if self.restart_chord() {
            entries.insert(
                0,
                Entry {
                    chord: Chord {
                        modifier: Some(Mod::Select),
                        button: Btn::Start,
                    },
                    action: Action::Restart,
                    contexts: Contexts::ALL,
                },
            );
        }
        if self.repair_offered() {
            let chord = Chord {
                modifier: Some(Mod::Select),
                button: Btn::Start,
            };
            entries.insert(
                0,
                Entry {
                    chord,
                    action: Action::RepairCard,
                    contexts: Contexts::ALL,
                },
            );
        }
        if self.console_triggers() {
            // The PlayStation has L2 and R2 of its own: plain presses go to the game instead of
            // rewinding or fast-forwarding. Chords with SELECT or MENU still reach slot.
            entries.retain(|e| {
                e.chord.modifier.is_some() || !matches!(e.chord.button, Btn::L2 | Btn::R2)
            });
            // The palette has nothing to do on a PlayStation: its SELECT + R2 latches fast forward
            // instead, as R2 alone is the game's.
            for e in entries.iter_mut() {
                if e.action == Action::PaletteNext {
                    e.action = Action::FfToggle;
                }
            }
        }
        let ds = self.ds_chords();
        entries.retain(|e| !ds.contains(&e.chord));
        entries
    }

    /// What the buttons do in the game, or on the shelf, that is under the menu.
    pub fn buttons_here(&self) -> Vec<Line> {
        let here = match self.phase {
            Phase::Playing { .. } => Here::Game(self.in_game_buttons()),
            Phase::Shelf | Phase::QuickMenu { .. } => Here::Shelf(self.on_shelf_buttons()),
            _ => return Vec::new(),
        };
        let kid = self.kid_locked().then_some(self.state.kid_mode);
        buttons_here(&self.button_entries(), &here, kid)
    }

    fn in_game_buttons(&self) -> InGame {
        let platform = self.playing_platform();
        InGame {
            platform,
            can: self.can(),
            rewind: self.may_rewind() && self.records_rewind(),
            fast_forward: self.may_fast_forward(),
            palette: self.palette_live,
            // On a home console it changes the shape of the picture.
            colour: platform.is_console()
                || crate::core::colour_option(self.core, platform, true).is_some(),
            link_menu: self.link_active() || self.no_link().is_none(),
            shoulders: self.taken_buttons(),
            ds: self.ds_buttons(),
        }
    }

    fn on_shelf_buttons(&self) -> OnShelf {
        OnShelf {
            game: self.selected_cart().map(|c| c.platform),
            several: self.shelf().carts.len() > 1,
            view: if self.in_grid() {
                slot_store::ShelfView::Grid
            } else if self.in_list() {
                slot_store::ShelfView::List
            } else {
                slot_store::ShelfView::Carts
            },
            // In the list of a tape and in the player L1 and R1 change track.
            other_shelf: !(self.on_music() && self.music.keeps_shoulders())
                && self.next_shelf(1).is_some_and(|to| to != self.shelf_at),
            other_collection: self.on_collection_wall() || self.next_in_stack(1).is_some(),
            recents: self.shelf_at == RECENTS_AT,
            collection: self.on_collection(),
            wall: self.on_collection_wall(),
            under_wall: self.wall_above().is_some(),
            moves: self.ordered_collection().is_some(),
            resume_insert: self.state.resume_insert,
            draws: !self.b_has_an_action(),
            music: self.on_music().then(|| self.music.buttons()),
        }
    }

    pub fn input_context(&self) -> slot_input::Context {
        let overlaid = self.game_menu_open()
            || self.in_game_menu().is_some()
            || self.repair_prompt()
            || self.mystery_asks()
            || self.shutting_down();
        let shelf = matches!(self.phase, Phase::Shelf)
            && self.core_picker.is_none()
            && !self.repair_prompt
            && self.first_step.is_none()
            && !self.mystery_shown()
            && self.save_question.is_none()
            && self.reset_prompt.is_none()
            && self.studio.is_none()
            && self.fetch_art.is_none();
        match self.phase {
            Phase::Playing { .. } if !overlaid => slot_input::Context::Game,
            _ if shelf => slot_input::Context::Shelf,
            _ => slot_input::Context::Menu,
        }
    }

    fn binding_of(&self, row: QuickRow) -> Option<Binding> {
        if row.local_binds() {
            return self.local_binding(row);
        }
        if let Some(g) = row.game_button() {
            return self.controls.game(g);
        }
        if let Some(s) = row.shortcut() {
            return self.shortcuts.get(s);
        }
        row.carousel_action().and_then(|a| self.carousel.get(a))
    }

    fn reset_page(&mut self, row: QuickRow) {
        self.reset_prompt = None;
        let what = if row.game_button().is_some() {
            self.controls = Controls::default();
            "controls"
        } else if row.shortcut().is_some() {
            self.shortcuts = ShortcutKeys::default();
            "shortcuts"
        } else {
            let fresh = CarouselKeys::default();
            for &a in Self::carousel_page(row) {
                self.carousel.set(a, fresh.get(a));
            }
            "carousel"
        };
        self.write_setting(what);
    }

    /// Writes one of the small settings files as it is to be now. Never to another card.
    fn write_setting(&self, what: &'static str) {
        let Some(root) = &self.root else {
            return;
        };
        let written = self.held_saves.card_in().and_then(|()| match (what, &self.phase) {
            ("controls", _) => write_controls(root, &self.controls),
            ("shortcuts", _) => write_shortcuts(root, &self.shortcuts),
            ("carousel", _) => write_carousel(root, &self.carousel),
            ("video_mode.txt", Phase::Playing { cart }) => {
                video_mode::write_video_mode(root, cart, self.video_mode)
            }
            // Its game has gone, and the choice with it.
            _ => Ok(()),
        });
        if let Err(e) = &written {
            eprintln!("slot: {what}: {e}");
        }
        self.card_writes.wrote(what, &written);
    }

    /// The settings the card refused, as they are by now. The others wait for the first to pass:
    /// it is written on a thread, and a bad card may take seconds over each.
    fn retry_settings(&self) {
        let again = ["controls", "shortcuts", "carousel", "video_mode.txt"];
        let again: Vec<_> = again.into_iter().filter(|w| self.card_writes.refused(w)).collect();
        let first = self.card_writes.refused("slot.state");
        if first || !again.is_empty() || self.card_writes.refused_once() {
            self.persist_soon();
        }
        if !first {
            again.into_iter().for_each(|what| self.write_setting(what));
        }
    }

    fn page_is_default(&self, row: QuickRow) -> bool {
        if row.local_binds() {
            return self.local_controls_are_default();
        }
        if row.game_button().is_some() {
            self.controls == Controls::default()
        } else if row.shortcut().is_some() {
            self.shortcuts == ShortcutKeys::default()
        } else {
            let fresh = CarouselKeys::default();
            Self::carousel_page(row)
                .iter()
                .all(|a| self.carousel.get(*a) == fresh.get(*a))
        }
    }

    fn carousel_page(row: QuickRow) -> &'static [slot_store::CarouselAction] {
        match row.page() == &QuickRow::COLLECTION_KEYS[..] {
            true => &slot_store::COLLECTION_ACTIONS,
            false => &slot_store::SHELF_ACTIONS,
        }
    }

    pub fn reset_prompt(&self) -> bool {
        self.reset_prompt.is_some()
    }

    fn reset_prompt_faces(&self, row: QuickRow) -> Vec<(TexId, u32, u32)> {
        let at = if row.game_button().is_some() {
            0
        } else if row.shortcut().is_some() {
            2
        } else {
            4
        };
        match self.reset_faces[..] {
            [_, _, _, _, _, _, ref legends @ ..] if !legends.is_empty() => {
                [&self.reset_faces[at..at + 2], legends].concat()
            }
            _ => Vec::new(),
        }
    }

    fn set_binding(&mut self, row: QuickRow, binding: Option<Binding>) {
        if row.local_binds() {
            self.edit_local_binding(row, binding);
        } else if let Some(g) = row.game_button() {
            self.controls.set_game(g, binding);
            self.write_setting("controls");
        } else if let Some(s) = row.shortcut() {
            self.shortcuts.set(s, binding);
            self.write_setting("shortcuts");
        } else if let Some(a) = row.carousel_action() {
            self.carousel.set(a, binding);
            self.write_setting("carousel");
        }
    }

    pub fn binding_texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = QuickRow::ALL
            .iter()
            .filter(|r| r.binds())
            .map(|r| self.bound_text(*r))
            .collect();
        texts.push(RECORDING.to_string());
        texts.sort();
        texts.dedup();
        texts
    }

    pub fn has_binding_face(&self, text: &str) -> bool {
        self.binding_faces.contains_key(text)
    }

    pub fn add_binding_face(&mut self, text: String, faces: [(TexId, u32, u32); 2]) {
        self.binding_faces.insert(text, faces);
    }

    fn bound_faces(&self) -> Vec<Option<[(TexId, u32, u32); 2]>> {
        QuickRow::ALL
            .iter()
            .map(|r| {
                if !r.binds() {
                    return None;
                }
                let text = match self.capture_row() == Some(*r) {
                    true => RECORDING.to_string(),
                    false => self.bound_text(*r),
                };
                self.binding_faces.get(&text).copied()
            })
            .collect()
    }

    fn bound_text(&self, row: QuickRow) -> String {
        let text = Binding::text(self.binding_of(row));
        match self.clash(row) {
            Some(_) => format!("{CLASH_MARK}{text}"),
            None => text,
        }
    }

    fn description(&self, row: QuickRow) -> Option<(TexId, u32, u32)> {
        let faces = self.quick_menu_faces.as_ref()?;
        if row.shortcut().is_some() || row.carousel_action().is_some() {
            Some(faces.descriptions[1])
        } else if row.binds() {
            Some(faces.descriptions[0])
        } else {
            None
        }
    }

    pub fn carousel(&self) -> CarouselKeys {
        self.carousel
    }

    pub fn takes_from_the_game(&self, action: Action) -> bool {
        match action {
            Action::GbaDown(btn) | Action::GbaUp(btn) => self.taken_buttons().contains(&btn),
            _ => false,
        }
    }

    fn set_picture(&mut self, mode: VideoMode) {
        if let Some(cart) = self.seated_cart().cloned() {
            let mut settings = self.game_screens.get(&cart);
            if settings.framing.is_some() {
                settings.framing = Some(match mode {
                    VideoMode::Actual => Framing::Actual(self.resolved_scale(cart.platform)),
                    VideoMode::Stretch => Framing::Stretch(self.resolved_stretch(cart.platform)),
                });
                self.write_game_screen(&cart, settings);
                return;
            }
        }
        if self.video_mode == mode {
            return;
        }
        self.video_mode = mode;
        if matches!(self.phase, Phase::Playing { .. }) {
            self.write_setting("video_mode.txt");
        }
    }

    pub fn set_link_loaded(&mut self, serial: &'static str) {
        self.link_loaded = Some(serial);
    }

    pub fn link_mode(&self, stem: &str) -> (LinkKind, &'static str) {
        let Some((cart, auto)) = self.auto_link(stem) else {
            return (LinkKind::Cable, "auto");
        };
        let chosen = self
            .link_kind_once
            .or_else(|| self.link_choices.get(stem).copied())
            .unwrap_or(auto);
        (chosen, serial_option(chosen, auto, &cart.code, &cart.title))
    }

    pub fn link_active(&self) -> bool {
        self.link.is_some()
    }

    pub fn begin_link(&mut self, client_id: u16) {
        // A state from before the link must not come back once it is over.
        if matches!(
            &self.pending,
            Some((PendingUndo::Load { .. } | PendingUndo::Reset { .. }, _))
        ) {
            self.pending = None;
        }
        // Nor count as just before: a load after the link keeps what the link left.
        self.kept_before_load_at = None;
        let sav_before = match self.link.take() {
            Some(session) => session.sav_before,
            None => self.save_link_start(),
        };
        self.link = Some(LinkSession {
            client_id,
            lost_at: None,
            sav_before,
        });
        self.autosave_at = self.autosave_at.min(self.now() + LINK_AUTOSAVE_MS);
        self.sync_link_badge();
        if self.link_core.is_some() {
            self.joined_link = true;
            self.retire_switched_resume();
        }
    }

    /// The save and the resume state written as a link begins, a copy of the save kept. The
    /// card's save then.
    fn save_link_start(&mut self) -> Option<Vec<u8>> {
        self.finish_writes();
        self.autosave_at = self.now() + AUTOSAVE_MS;
        self.resume_at = self.now() + RESUME_MS;
        let job = self.seated().and_then(|s| self.save_job(s, true, "link"))?;
        link_save::begin(job, &self.held_saves, &self.card_writes)
    }

    /// The save and the resume state written as a link ends, before [`Self::end_link`].
    /// Whether the save is known to be safe on the card.
    fn save_link_end(&mut self) -> bool {
        if !self.link_active() {
            return false;
        }
        self.finish_writes();
        self.autosave_at = self.now() + AUTOSAVE_MS;
        self.resume_at = self.now() + RESUME_MS;
        let before = self.link.as_mut().and_then(|s| s.sav_before.take());
        let Some(job) = self.seated().and_then(|s| self.save_job(s, true, "link end")) else {
            return false;
        };
        let own = self.snapshot.as_ref().is_some_and(|s| s.save_ram_trusted());
        // Only the joiner of a cable link runs another console's game.
        let joined = self.link_player.is_some_and(|p| p != 0);
        let game = match (own, joined) {
            (true, _) => link_save::Game::Own,
            (false, true) => link_save::Game::Hosts {
                before: before.as_deref(),
            },
            (false, false) => link_save::Game::Unknown,
        };
        link_save::end(job, game, &self.held_saves, &self.card_writes)
    }

    fn autosave_ms(&self) -> Millis {
        match self.link_active() {
            true => LINK_AUTOSAVE_MS,
            false => AUTOSAVE_MS,
        }
    }

    fn retire_switched_resume(&mut self) {
        if self.link_core != Some(Core::Gpsp) || self.core != Core::Gpsp {
            return;
        }
        let (Some(root), Some(cart)) = (self.root.clone(), self.seated_cart()) else {
            return;
        };
        let (stem, platform) = (cart.stem.clone(), cart.platform);
        let own = slot_store::core_for_platform(&root, &stem, platform, self.gb_core());
        if own == Core::Gpsp {
            return;
        }
        self.take_pending_save(true);
        self.held_saves
            .forget_resume(platform, own, &stem, &self.card_writes);
        let stamp = format_stamp(self.wall_secs());
        match self.held_saves.retire_resume(&root, platform, own, &stem, &stamp) {
            Ok(Some(to)) => eprintln!(
                "slot: link: gpSP keeps its own save, moved the {} resume to {}",
                own.as_str(),
                to.display()
            ),
            Ok(None) => {}
            Err(e) => eprintln!("slot: link: could not move the resume aside: {e}"),
        }
    }

    pub fn link_client_id(&self) -> Option<u16> {
        self.link.as_ref().map(|s| s.client_id)
    }

    fn turbo_off_moves_to_controls(&mut self, root: &Path) {
        self.controls.set_game(GameButton::TurboA, None);
        self.controls.set_game(GameButton::TurboB, None);
        let written = write_controls(root, &self.controls);
        self.card_writes.wrote("controls", &written);
        if let Err(e) = written {
            eprintln!("slot: turbo off: controls: {e}");
            return;
        }
        let written = write_slot_state(root, &self.state);
        self.card_writes.wrote("slot.state", &written);
        match written {
            Ok(()) => eprintln!("slot: turbo off moved to unbound Turbo A and Turbo B"),
            Err(e) => eprintln!("slot: turbo off: state: {e}"),
        }
    }

    /// While a PlayStation or Dreamcast game plays, L2 and R2 are its own buttons.
    pub fn console_triggers(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. })
            && matches!(self.playing_platform(), Platform::Ps1 | Platform::Dc)
    }

    /// The rewind setting for what is playing: the home consoles keep their own.
    fn rewind_on(&self) -> bool {
        match self.playing_platform().is_console() {
            true => self.state.rewind_console,
            false => self.state.rewind,
        }
    }

    /// The Rewind row speaks for the home consoles while one plays.
    fn console_rewind_row(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. }) && self.playing_platform().is_console()
    }

    fn rewind_row_value(&self) -> bool {
        match self.console_rewind_row() {
            true => self.state.rewind_console,
            false => self.state.rewind,
        }
    }

    pub fn may_rewind(&self) -> bool {
        self.permits(crate::hardcore::Aid::Rewind)
            && self.rewind_on()
            && self.eased & crate::keeping_up::REWIND == 0
            && !matches!(self.playing_platform(), Platform::Ps1 | Platform::Dc | Platform::Psp)
            && self.core.keeps_states()
            && !self.link_active()
    }

    /// What slot gave up for the game playing to keep up, each said once. No setting changes.
    pub fn set_eased(&mut self, eased: u8) {
        let before = std::mem::replace(&mut self.eased, eased);
        let new = |what: u8| before & what == 0 && eased & what != 0;
        if new(crate::keeping_up::REACTIVE) {
            self.hud.toast(Toast::ReactiveEased, self.now());
        }
        if new(crate::keeping_up::REWIND) {
            self.hud.toast(Toast::RewindStopped, self.now());
        }
    }

    pub fn eased(&self) -> u8 {
        self.eased
    }

    pub fn records_rewind(&self) -> bool {
        // A PlayStation state is megabytes: a ring of them every few frames is too much to keep.
        if matches!(self.playing_platform(), Platform::Ps1 | Platform::Dc | Platform::Psp)
            || !self.core.keeps_states()
        {
            return false;
        }
        #[cfg(feature = "nds")]
        if self.playing_platform() == Platform::Nds {
            return false;
        }
        self.permits(crate::hardcore::Aid::Rewind) && self.rewind_on()
    }

    pub fn picture_rect(&self) -> [f32; 4] {
        let (w, h) = self.platform.picture();
        let (sw, sh) = (slot_gfx::SRC_W as f32, slot_gfx::SRC_H as f32);
        let (x, y) = ((sw - w as f32) / 2.0, (sh - h as f32) / 2.0);
        [x / sw, y / sh, (x + w as f32) / sw, (y + h as f32) / sh]
    }

    pub(crate) fn permits(&self, aid: crate::hardcore::Aid) -> bool {
        self.hardcore.permits(aid)
    }

    pub(crate) fn allow_aid(&mut self, aid: crate::hardcore::Aid) -> bool {
        if self.permits(aid) {
            true
        } else {
            self.hud.toast(Toast::HardcoreBlocked, self.now());
            false
        }
    }

    pub fn may_load_state(&self) -> bool {
        self.permits(crate::hardcore::Aid::LoadState) && !self.link_active()
    }

    pub fn may_fast_forward(&self) -> bool {
        #[cfg(feature = "nds")]
        if self.playing_platform() == Platform::Nds {
            return false;
        }
        self.permits(crate::hardcore::Aid::FastForward) && self.state.ff_speed != 0 && !self.link_active()
    }

    pub fn end_link(&mut self) {
        let live = self.link.is_some();
        if live && crate::two_players::shares(self.core) {
            // Turned off for the two machines to be the same.
            self.cheats_wanted = self.saved_cheat_codes();
        }
        self.ble_off();
        self.end_switch();
        self.join_target = None;
        self.link = None;
        self.link_player = None;
        self.sync_link_badge();
        let bye = Some(self.now() + RADIO_BYE_MS);
        // Over the home Wi-Fi there is no radio of the link's to put down.
        if self.ra_join.take().is_some() {
            self.ra_bye = bye;
        } else {
            self.radio_bye = bye;
        }
        if !live {
            self.radio_down();
        }
    }

    fn radio_down(&mut self) {
        if self.radio_bye.take().is_none() {
            return;
        }
        self.radio.ask(RadioJob::Down);
        self.radio.ask(RadioJob::Cool);
        if self.state.wifi_off {
            self.wifi_send(crate::wifi::Cmd::PowerOff);
        }
    }

    pub fn peer_lost(&mut self) {
        if matches!(self.game_menu, Some(GameMenu::Linked { .. })) {
            self.game_menu = None;
        }
        let now = self.now();
        if let Some(session) = &mut self.link {
            session.lost_at.get_or_insert(now);
        }
        self.sync_link_badge();
    }

    pub fn bios_mismatch(&mut self) {
        self.link_broke(Toast::BiosMismatch);
    }

    /// The two consoles no longer run the same game.
    pub fn link_split(&mut self) {
        self.link_broke(Toast::LinkSplit);
    }

    /// Too much of what the other side sent could not be used.
    pub fn link_garbled(&mut self) {
        self.link_broke(Toast::LinkGarbled);
    }

    fn link_broke(&mut self, said: Toast) {
        if !self.link_active() {
            return;
        }
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.save_link_end();
        self.end_link();
        self.hud.toast(said, self.now());
        self.unplug(role);
    }

    pub fn peer_ended(&mut self) {
        if !self.link_active() {
            return;
        }
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        let said = match self.save_link_end() {
            true => Toast::PeerEnded.with_save_safe(),
            false => Toast::PeerEnded,
        };
        self.end_link();
        self.hud.toast(said, self.now());
        self.unplug(role);
    }

    pub fn link_badge(&self) -> LinkBadge {
        self.hud.link()
    }

    pub fn set_link_badge_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_link_faces(faces);
    }

    fn sync_link_badge(&mut self) {
        let badge = match &self.link {
            None => LinkBadge::Off,
            Some(s) => match (s.client_id == 0, s.lost_at.is_some()) {
                (true, false) => LinkBadge::Hosting,
                (false, false) => LinkBadge::Joined,
                (true, true) => LinkBadge::HostingLost,
                (false, true) => LinkBadge::JoinedLost,
            },
        };
        self.hud.set_link(badge);
    }

    pub fn take_sfx(&mut self) -> Option<Sfx> {
        self.sfx.take()
    }

    pub fn set_power(&mut self, mut power: Power) {
        power.set_backlight(self.state.brightness + 1);
        self.headphones = power.headphones();
        self.hud.set_headphones(self.headphones);
        let secs = power.now();
        let choosing_language = matches!(self.phase, Phase::QuickMenu { row } if QuickRow::LANGUAGE_SETUP.contains(&row));
        if !choosing_language && (matches!(self.phase, Phase::SetClock { .. }) || secs < CLOCK_FLOOR) {
            self.phase = clock_screen(secs, &self.state, self.has_saved(), false);
        }
        self.copy_card_log(&power);
        power.set_network_time(self.state.network_time);
        if let Some(result) = power.take_repair_result() {
            let toast = match result {
                RepairResult::Repaired | RepairResult::Clean => Toast::CardRepaired,
                RepairResult::Failed => Toast::CardRepairFailed,
            };
            self.hud.toast(toast, self.now());
        }
        self.power = Some(power);
        self.battery_at = self.now();
        self.charge_at = self.now();
        self.last_led = None;
    }

    fn copy_card_log(&self, power: &Power) {
        let (Some(log), Some(root)) = (power.card_log(), &self.root) else {
            return;
        };
        if let Err(e) = crate::card_log::copy_to_card(&log, root) {
            eprintln!("slot: card log: {e}");
        }
    }

    /// Each file the alarm names, once until the alarm goes: the screen says its game only.
    fn log_alarm_file(&mut self, alarm: bool) {
        if !alarm {
            return self.alarm_files.clear();
        }
        let Some((file, _)) = self.failing_save().filter(|(file, _)| !file.is_empty()) else {
            return;
        };
        if self.alarm_files.contains(&file) {
            return;
        }
        if let Some(log) = self.power.as_ref().and_then(|p| p.card_log()) {
            if let Err(e) = crate::card_log::append(&log, &crate::card_log::named(self.wall_secs(), &file)) {
                eprintln!("slot: card log: {e}");
            }
        }
        self.alarm_files.push(file);
    }

    fn log_card(&self, alarm: bool) {
        let Some(power) = &self.power else {
            return;
        };
        let Some(log) = power.card_log() else {
            return;
        };
        let kernel = if alarm {
            power.card_kernel_lines()
        } else {
            Vec::new()
        };
        let write_error = self.card_writes.last_error();
        let entry = crate::card_log::entry(&crate::card_log::CardEvent {
            secs: self.wall_secs(),
            alarm,
            read_only: self.card_read_only,
            write_error: write_error.as_deref(),
            cart: self.seated(),
            kernel: &kernel,
        });
        if let Err(e) = crate::card_log::append(&log, &entry) {
            eprintln!("slot: card log: {e}");
        }
    }

    pub fn set_rumble(&mut self, strength: u16) {
        if let Some(power) = &mut self.power {
            power.set_rumble(strength);
        }
    }

    pub fn rumble_enabled(&self) -> bool {
        self.playing_rumble()
    }

    pub fn set_left_stick(&mut self, present: bool) {
        self.left_stick = present;
    }

    pub fn set_right_stick(&mut self, present: bool) {
        self.right_stick = present;
    }

    pub fn left_stick_dpad(&self) -> bool {
        // It is the stylus while a DS game answers.
        self.left_stick && self.state.left_stick_dpad && !self.ds_answers()
    }

    pub fn ff_speed(&self) -> u8 {
        self.state.ff_speed
    }

    pub fn ff_sound(&self) -> bool {
        self.state.ff_sound
    }

    fn gba_shaders(&self) -> &'static [Shader] {
        let (w, h) = self.panel;
        if w > 0 && w * 2 == h * 3 {
            &Shader::GBA_3_2
        } else {
            &Shader::GBA
        }
    }

    fn gba_shader(&self) -> Shader {
        match self.gba_shaders().contains(&self.state.shader_gba) {
            true => self.state.shader_gba,
            false => Shader::Off,
        }
    }

    pub fn screen_shader(&self) -> Shader {
        if let Some(cart) = self.seated_cart() {
            return self.game_shader(cart);
        }
        self.default_shader(self.playing_platform())
    }

    fn default_shader(&self, platform: Platform) -> Shader {
        match platform {
            Platform::Gba | Platform::Gbav => self.gba_shader(),
            #[cfg(feature = "nds")]
            Platform::Nds => Shader::Off,
            Platform::Gb => self.state.shader_gb,
            Platform::Gbc => self.state.shader_gbc,
            platform @ (Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp
            | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80) => self.state.console_picture(platform).0,
        }
    }

    pub fn screen_effect(&self) -> slot_gfx::ScreenEffect {
        use slot_gfx::ScreenEffect;
        match self.screen_shader() {
            Shader::Off => ScreenEffect::None,
            Shader::Lcd3x => ScreenEffect::lcd_for(self.panel),
            Shader::Grid => ScreenEffect::Grid,
            Shader::Dot => ScreenEffect::Dot,
            Shader::Simpletex => ScreenEffect::Simpletex,
            Shader::Shimmerless => ScreenEffect::Shimmerless,
            // A home console's filters run in the video pass, not on the 240x160 picture; LCD 1x
            // and LCD PSP also go on a handheld's, which has no video pass.
            Shader::Lcd if !self.wants_hires() => ScreenEffect::Lcd1x,
            Shader::LcdPsp if !self.wants_hires() => ScreenEffect::Lcd1xPsp,
            Shader::Crisp
            | Shader::Sharp
            | Shader::Smooth
            | Shader::Scanlines
            | Shader::Crt
            | Shader::Lcd
            | Shader::LcdPsp
            | Shader::OldTvLow
            | Shader::OldTvMedium
            | Shader::OldTvHigh
            | Shader::ClearPixelsLow
            | Shader::ClearPixelsMedium
            | Shader::ClearPixelsHigh => ScreenEffect::None,
        }
    }

    /// A home console is drawn at the size its core renders, not in the 240x160 buffer.
    pub fn wants_hires(&self) -> bool {
        self.playing_platform().is_console()
    }

    /// The shape of a console's picture: the PSP's screen is 16:9, the home consoles' 4:3.
    pub fn video_aspect(&self) -> f32 {
        match self.playing_platform() {
            Platform::Psp => 16.0 / 9.0,
            _ => 4.0 / 3.0,
        }
    }

    /// Whether a home console's picture is stretched over the whole screen instead of kept at 4:3.
    pub fn ps1_fill(&self) -> bool {
        match self.seated_cart().and_then(|cart| self.game_screens.get(cart).framing) {
            Some(Framing::Fit) => false,
            Some(Framing::Fill) => true,
            _ => self.state.console_picture(self.playing_platform()).1,
        }
    }

    fn console_picture_row(&self, row: QuickRow) -> Option<Platform> {
        match row {
            QuickRow::ConsoleShader | QuickRow::ConsoleScale => self.screen_console.screen_console(),
            QuickRow::Shader | QuickRow::Scale => {
                let platform = self.playing_platform();
                platform.is_console().then_some(platform)
            }
            _ => None,
        }
    }

    pub fn video_filter(&self) -> slot_gfx::VideoFilter {
        use slot_gfx::VideoFilter;
        match self.screen_shader() {
            Shader::Crisp => VideoFilter::Crisp,
            Shader::Smooth => VideoFilter::Smooth,
            Shader::Scanlines => VideoFilter::Scanlines,
            Shader::Crt => VideoFilter::Crt,
            Shader::Lcd => VideoFilter::Lcd,
            Shader::LcdPsp => VideoFilter::LcdPsp,
            Shader::OldTvLow => VideoFilter::OldTvLow,
            Shader::OldTvMedium => VideoFilter::OldTvMedium,
            Shader::OldTvHigh => VideoFilter::OldTvHigh,
            Shader::ClearPixelsLow => VideoFilter::ClearPixelsLow,
            Shader::ClearPixelsMedium => VideoFilter::ClearPixelsMedium,
            Shader::ClearPixelsHigh => VideoFilter::ClearPixelsHigh,
            _ => VideoFilter::Sharp,
        }
    }

    pub fn colour_correction(&self) -> bool {
        self.colour_correction_for(self.playing_platform())
    }

    /// A home console game is playing: the CPU should hold its top speed.
    pub fn wants_cpu_boost(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. }) && self.playing_platform().is_console()
    }

    pub fn playing_platform(&self) -> Platform {
        self.seated_cart().map_or(self.platform, |c| c.platform)
    }

    pub fn colour_correction_for(&self, platform: Platform) -> bool {
        match platform {
            Platform::Gba | Platform::Gbav => self.state.colour_correction_gba,
            #[cfg(feature = "nds")]
            Platform::Nds => false,
            Platform::Gb => self.state.colour_correction_gb,
            Platform::Gbc => self.state.colour_correction_gbc,
            Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => false,
        }
    }

    pub fn blending_for(&self, platform: Platform) -> Blending {
        match platform {
            Platform::Gba | Platform::Gbav => self.state.blending_gba,
            #[cfg(feature = "nds")]
            Platform::Nds => Blending::Off,
            Platform::Gb => self.state.blending_gb,
            Platform::Gbc => self.state.blending_gbc,
            Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => Blending::Off,
        }
    }

    pub fn blending_in_play(&self) -> Blending {
        self.blending_for(self.playing_platform())
    }

    pub fn frame_blend(&self) -> slot_gfx::FrameBlend {
        match self.blending_in_play() {
            Blending::Off => slot_gfx::FrameBlend::Off,
            Blending::Mix => slot_gfx::FrameBlend::Mix,
            Blending::Ghosting => slot_gfx::FrameBlend::Ghosting,
        }
    }

    pub fn lcd(&self) -> slot_gfx::Lcd {
        match self.playing_platform().hardware() {
            Platform::Gb => slot_gfx::Lcd::Dmg,
            Platform::Gbc => slot_gfx::Lcd::Gbc,
            _ => slot_gfx::Lcd::Gba,
        }
    }

    pub fn light(&self) -> bool {
        self.state.appearance.light()
    }

    pub fn status_ink(&self) -> [u8; 3] {
        match self.phase {
            Phase::QuickMenu { .. } | Phase::Playing { .. } | Phase::Polaroids { .. } => footer_ink(false),
            _ => footer_ink(self.light()),
        }
    }

    pub fn powering_off(&self) -> bool {
        self.powering_off
    }

    pub fn ready_to_power_off(&self) -> bool {
        self.powering_off && self.server.is_none() && self.now() >= self.act_at
    }

    pub fn ready_to_repair(&self) -> bool {
        self.repairing && self.now() >= self.act_at
    }

    pub fn repair_offered(&self) -> bool {
        !self.kid_locked() && self.repair_possible() && self.charged_to_repair()
    }

    fn repair_possible(&self) -> bool {
        self.card_read_only
            && !self.repair_prompt
            && !self.shutting_down()
            && matches!(self.phase, Phase::Shelf | Phase::Playing { .. })
    }

    fn charged_to_repair(&self) -> bool {
        self.battery.is_none_or(|b| {
            b.percent >= REPAIR_BATTERY_MIN || matches!(b.charge, Charge::Charging | Charge::Full)
        })
    }

    pub fn repair_prompt(&self) -> bool {
        self.repair_prompt
    }

    pub fn repair(&mut self) {
        self.settle_saves();
        if let Some(power) = &mut self.power {
            power.repair_card();
        }
    }

    pub fn ready_to_restart(&self) -> bool {
        self.restarting && self.now() >= self.act_at
    }

    pub fn shutting_down(&self) -> bool {
        self.powering_off || self.restarting || self.repairing
    }

    pub fn restarting(&self) -> bool {
        self.restarting
    }

    pub fn relaunching(&self) -> bool {
        self.relaunching
    }

    pub fn restart(&mut self) {
        self.settle_saves();
        self.drop_ble();
        if let Some(power) = &mut self.power {
            power.restart();
        }
    }

    pub fn core_picker(&self) -> Option<Core> {
        self.core_picker.map(|p| p.seat())
    }

    pub fn core_picker_chip(&self) -> Option<Chip> {
        self.core_picker.map(|p| p.chip(self.now()))
    }

    pub fn game_menu_open(&self) -> bool {
        self.game_menu.is_some()
    }

    pub fn game_menu(&self) -> Option<GameMenu> {
        self.game_menu
    }

    pub fn take_link_transport(&mut self) -> Option<(u16, Box<dyn LinkChannel>)> {
        let (id, link) = self.link_transport.take()?;
        // With a player, the link carries the buttons and not gpSP's packets.
        let guarded = self.core == Core::Gpsp && self.link_player.is_none();
        Some((
            id,
            match guarded {
                true => Box::new(crate::link_guard::Guarded::new(link)),
                false => link,
            },
        ))
    }

    pub fn take_link_reload(&mut self) -> Option<(String, &'static str)> {
        self.link_reload.take()
    }

    pub fn set_link_player(&mut self, player: Option<u8>) {
        self.link_player = player;
    }

    pub fn link_player(&self) -> Option<u8> {
        self.link_player
    }

    pub fn take_colour_correction(&mut self) -> Option<bool> {
        self.colour_pending.take()
    }

    pub fn gb_colors(&self) -> GbColors {
        self.state.gb_colors()
    }

    /// The save the game being opened starts from, `None` when the card has one it cannot give.
    pub fn sav_read(
        &self,
        file: Option<CoreFile>,
        read: std::io::Result<Option<Vec<u8>>>,
    ) -> Option<Option<Vec<u8>>> {
        if let (Some(root), Some(cart)) = (&self.root, self.seated_cart()) {
            let what = read.as_ref().map(|_| ());
            match file {
                Some(file) => self
                    .held_saves
                    .read_core_file(root, file, &cart.stem, what, &self.card_writes),
                None => self
                    .held_saves
                    .read_sav(root, cart.platform, &cart.stem, what, &self.card_writes),
            }
        } else if let Err(e) = &read {
            eprintln!("slot: save read: {e}");
            self.card_writes.failed("save", e);
        }
        read.ok()
    }

    /// [`Self::sav_read`] for its resume state.
    pub fn resume_read(&self, read: std::io::Result<Option<Vec<u8>>>) -> Option<Option<Vec<u8>>> {
        if !self.permits(crate::hardcore::Aid::LoadState) {
            return Some(None);
        }
        // No state may only mean that this launch did not look for one.
        let looked = !matches!(read, Ok(None));
        if let (Some(root), Some(cart), true) = (&self.root, self.seated_cart(), looked) {
            let what = read.as_ref().map(|_| ());
            self.held_saves
                .read_resume(root, cart.platform, self.core, &cart.stem, what, &self.card_writes);
        } else if let Err(e) = &read {
            eprintln!("slot: resume read: {e}");
            self.card_writes.failed("resume", e);
        }
        read.ok()
    }

    pub fn set_resume_unread(&mut self, unread: bool) {
        self.resume_unread = unread;
    }

    /// The disc in the drive and how many the playing game has, when it has more than one.
    pub fn set_discs(&mut self, discs: Option<(u32, u32)>) {
        self.discs = discs;
    }

    pub fn take_disc_wanted(&mut self) -> Option<u32> {
        self.disc_wanted.take()
    }

    pub fn set_second_pad(&mut self, here: bool) {
        self.second_pad.here = here;
    }

    /// Whether the gamepad plugged into the console plays in the running game.
    pub fn second_pad_plays(&self) -> bool {
        self.second_pad.here
            && !self.link_active()
            && crate::second_pad::takes(self.core, self.playing_platform())
    }

    pub fn pad_is_first(&self) -> bool {
        self.second_pad.first() && self.second_pad_plays()
    }

    /// The picture is on a TV, or back on the console. Words are larger there, whatever the
    /// Accessibility page says.
    pub fn set_tv(&mut self, on: bool) {
        self.tv = on;
        self.ask_readable();
        if let (false, Some(power)) = (on, &mut self.power) {
            power.push_backlight();
        }
    }

    pub fn on_tv(&self) -> bool {
        self.tv
    }

    /// A real gamepad is plugged in while the picture is on a TV: it is player 1.
    pub fn set_tv_pad(&mut self, on: bool) {
        self.second_pad.on_tv = on;
    }

    fn large_text(&self) -> bool {
        self.state.large_text || self.tv
    }

    /// The picture can go to a TV now: nothing is asleep, leaving, or played with another console.
    pub fn may_go_to_tv(&self) -> bool {
        !self.shutting_down()
            && !self.relaunching
            && !self.link_active()
            && !matches!(self.phase, Phase::Doze { .. })
    }

    pub fn draw_tv_question(&self, faces: &[(TexId, u32, u32)], out: &mut Vec<Draw>) {
        self.draw_prompt(faces, out);
    }

    fn step_disc(&mut self, right: bool) {
        let Some((at, of)) = self.discs else {
            return;
        };
        let to = match right {
            true => (at + 1) % of,
            false => (at + of - 1) % of,
        };
        self.discs = Some((to, of));
        self.disc_wanted = Some(to);
    }

    pub fn set_palette_live(&mut self, live: bool) {
        self.palette_live = live;
    }

    pub fn palette_live(&self) -> bool {
        self.palette_live
    }

    pub fn take_gb_colors(&mut self) -> Option<GbColors> {
        self.palette_pending.take()
    }

    pub fn core(&self) -> Core {
        self.core
    }

    /// Whether a core can play Preemptive Frames: the cartridge cores, whose states are small
    /// enough to keep every frame. The disc consoles' are not.
    pub fn preempts(core: Core) -> bool {
        match core {
            Core::Pcsx | Core::Nodosumi | Core::Ppsspp => false,
            #[cfg(feature = "nds")]
            Core::Dsperate | Core::MelonDs => false,
            _ => true,
        }
    }

    /// Preemptive Frames for the game playing (Settings > Game): off on the disc consoles and
    /// while two consoles play together.
    pub fn preemptive_frames(&self) -> u8 {
        match Self::preempts(self.core) && !self.link_active() && self.permits(crate::hardcore::Aid::PreemptiveFrames) {
            true => self.state.preemptive_frames.min(2),
            false => 0,
        }
    }

    pub fn set_join_target(&mut self, ap: Option<HostAp>) {
        self.join_target = ap;
    }

    pub fn join_target(&self) -> Option<HostAp> {
        self.join_target
    }

    pub fn joining_early(&self) -> Option<HostAp> {
        self.prejoin.as_ref().map(|p| p.ap)
    }

    /// What says how old an invite is, in place of [`crate::ble::clock`].
    pub fn set_ble_clock(&mut self, clock: impl Fn() -> Millis + Send + 'static) {
        self.ble_clock = Box::new(clock);
    }

    pub fn set_ble(&mut self, ble: Box<dyn Ble>) {
        self.ble = ble;
        self.ble_on = false;
        self.ble_warm = false;
        self.ble_warm_at = None;
        self.kid_listening = false;
    }

    pub fn set_link_spawn(&mut self, spawn: LinkSpawn) {
        self.link_spawn = spawn;
    }

    fn start_role(&mut self, role: LinkRow, since: Millis) {
        match role {
            LinkRow::Host => {
                eprintln!(
                    "slot: invite: host radio asked at {:.0} ms",
                    crate::boot_time::ms()
                );
                self.radio_down();
                let starter = (self.link_spawn)(RadioRole::Host, link_port(), false);
                self.start_link_from(starter, role.client_id(), since);
                if self.starting.is_some() {
                    self.learn_game();
                    self.ble.set(BleWant::Ready);
                    self.ble_on = true;
                }
            }
            LinkRow::Join => self.listen_for_host(since),
            LinkRow::RetroArch | LinkRow::RetroArchHost | LinkRow::Friend => self.look_for_retroarch(role, since),
        }
    }

    fn listen_for_host(&mut self, since: Millis) {
        if self.art_busy() {
            return self.refuse();
        }
        self.learn_game();
        self.join_target = None;
        self.ble.set(BleWant::Listen);
        self.ble_on = true;
        self.join_wait = Some(self.now());
        self.game_menu = Some(GameMenu::Working {
            role: LinkRow::Join,
            step: LinkStep::Waiting,
            since,
        });
    }

    pub fn link_core(&self) -> Option<Core> {
        self.link_core
    }

    fn join_host(&mut self, heard: Heard) {
        if self.seated().is_some()
            && crate::two_players::shares(heard.advert.core)
            && !self.allow_aid(crate::hardcore::Aid::LoadState)
        {
            self.close_game_menu();
            return self.drop_prejoin();
        }
        let ap = HostAp {
            freq_mhz: heard.advert.freq_mhz,
            bssid: heard.advert.bssid,
        };
        self.ble_off();
        self.join_target = Some(ap);
        self.link_core = Some(heard.advert.core);
        self.link_kind_once = Some(heard.advert.kind);
        self.link_hardware = heard.advert.kind;
        if self.seated().is_none() {
            if crate::two_players::buttons_only(heard.advert.core) {
                self.link_player = Some(LinkRow::Join.client_id() as u8);
            }
            self.join_later = Some(heard);
            return;
        }
        self.pick_link_for(LinkRow::Join, Some(ap));
    }

    fn start_join(&mut self, ap: HostAp, since: Millis) {
        let starter = match self.prejoin.take() {
            Some(Prejoin {
                starter: Some(starter),
                ap: early,
                ..
            }) if early == ap => {
                eprintln!(
                    "slot: invite: join released at {:.0} ms",
                    crate::boot_time::ms()
                );
                starter.go();
                starter
            }
            Some(mut p) if p.ap == ap => {
                eprintln!(
                    "slot: invite: join waits for home Wi-Fi to let go at {:.0} ms",
                    crate::boot_time::ms()
                );
                p.go_since = Some(since);
                self.prejoin = Some(p);
                self.game_menu = Some(GameMenu::Working {
                    role: LinkRow::Join,
                    step: LinkStep::Radio,
                    since,
                });
                self.ble_off();
                return;
            }
            _ => {
                self.radio_down();
                (self.link_spawn)(RadioRole::Join(ap), link_port(), false)
            }
        };
        self.start_link_from(starter, LinkRow::Join.client_id(), since);
        self.ble_off();
        if self.starting.is_none() {
            self.close_game_menu();
        }
    }

    fn end_switch(&mut self) {
        let core = self.link_core.take();
        let kind = self.link_kind_once.take();
        self.join_later = None;
        if core.is_some() || kind.is_some() {
            self.switch_back = true;
        }
    }

    fn drop_pending_switch(&mut self) {
        self.join_later = None;
        self.link_core = None;
        self.link_kind_once = None;
        self.link_player = None;
        self.join_target = None;
        self.switch_back = false;
        self.joined_link = false;
        if matches!(self.phase, Phase::Ejecting { .. }) {
            return;
        }
        if let Some(seat) = self.invite_return.take() {
            self.sit(seat);
        }
    }

    fn settle_switch(&mut self) {
        if self.join_later.is_some() && !matches!(self.phase, Phase::Inserting { .. }) {
            self.drop_pending_switch();
        }
        // The game is still in its core under a shut lid: what it needs is done as it opens.
        if matches!(self.phase, Phase::Doze { .. }) {
            return;
        }
        let busy = self.link_active()
            || self.starting.is_some()
            || self.reload.is_some()
            || self.link_reload.is_some()
            || self.game_menu.is_some()
            || self.join_later.is_some();
        if busy {
            return;
        }
        let joined = std::mem::take(&mut self.joined_link);
        self.end_switch();
        // Loaded to join and nobody was: its saves would go on being kept off the card.
        let guest = crate::two_players::guest(self.core, self.link_player);
        self.switch_back |= guest;
        if !std::mem::take(&mut self.switch_back) {
            return;
        }
        if self.seated().is_none() {
            self.link_player = None;
            return;
        }
        let (Some(root), Some(cart)) = (self.root.clone(), self.seated_cart()) else {
            return;
        };
        let (stem, platform) = (cart.stem.clone(), cart.platform);
        let own = slot_store::core_for_platform(&root, &stem, platform, self.gb_core());
        let (_, serial) = self.link_mode(&stem);
        let moved = own != self.core
            || (own == Core::Gpsp && self.link_loaded.is_some_and(|loaded| loaded != serial))
            || guest
            || (joined && crate::two_players::buttons_only(self.core));
        if moved {
            self.link_player = None;
            self.link_reload = Some((stem, serial));
            self.reloading_back = true;
        }
    }

    fn invite_seat(&self, stem: &str, platform: Platform) -> Option<crate::editing::Seat> {
        // With one shelf open to them, the child joins with a game of it or not at all.
        let theirs = self.kid_held_to_shelf().then(|| self.kid_shelf_found());
        let holds = |at: usize| {
            if theirs.is_some_and(|found| found != Some(at)) {
                return None;
            }
            self.shelves[at]
                .1
                .carts
                .iter()
                .position(|c| c.stem == stem && c.platform.hardware() == platform)
                .map(|index| crate::editing::Seat { shelf: at, index })
        };
        std::iter::once(self.shelf_at)
            .chain(0..self.shelves.len())
            .find_map(holds)
    }

    fn drop_ble(&mut self) {
        self.ble_off();
        self.ble = Box::new(crate::ble::NoBle);
    }

    fn ble_off(&mut self) {
        self.session = None;
        self.hosted = None;
        self.join_wait = None;
        if std::mem::take(&mut self.ble_on) {
            self.ble.set(self.ble_rest());
        }
    }

    fn ble_rest(&self) -> BleWant {
        if self.ble_warm {
            BleWant::Ready
        } else {
            BleWant::Off
        }
    }

    fn keep_ble_warm(&mut self) {
        if self.shutting_down() || matches!(self.phase, Phase::Doze { .. }) {
            self.ble_warm_at = None;
            if std::mem::take(&mut self.ble_warm) && !self.ble_on {
                self.ble.set(BleWant::Off);
            }
            return;
        }
        if self.ble_warm || !matches!(self.phase, Phase::Shelf | Phase::Playing { .. }) {
            return;
        }
        let at = *self.ble_warm_at.get_or_insert(self.now() + BLE_WARM_MS);
        if self.now() >= at {
            self.ble_warm = true;
            if !self.ble_on {
                self.ble.set(BleWant::Ready);
            }
        }
    }

    fn learn_game(&mut self) {
        let (Some(root), Some(cart)) = (self.root.clone(), self.seated_cart()) else {
            return;
        };
        // Facts are for link play, which a console with discs has none of: hashing one would read
        // hundreds of megabytes off the card while the game streams from it.
        let cores = crate::two_players::link_cores(cart.platform);
        if cores.is_empty() || crate::patch::shelf::is_patched(cart) {
            return;
        }
        if self.facts.as_ref().is_some_and(|f| f.rom == cart.rom) {
            return;
        }
        let (rom, platform) = (cart.rom.clone(), cart.platform);
        let path = rom.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let known = match crate::art::rom::cached_crc(&root, &path) {
                Ok(crc) => Some((
                    crc,
                    cores
                        .iter()
                        .map(|c| (*c, crate::two_players::match_crc(&root, platform, *c)))
                        .collect(),
                )),
                Err(e) => {
                    eprintln!("slot: invite: could not hash {}: {e}", path.display());
                    None
                }
            };
            let _ = tx.send(known);
        });
        // What a computer refused was another game.
        self.ra_refused = false;
        self.facts = Some(GameFacts {
            rom,
            rx,
            known: None,
        });
    }

    fn game_known(&self) -> Option<&GameKnown> {
        // A patched game has the original's file, and must not pass for it on the other side.
        let rom = crate::patch::shelf::own_rom(self.seated_cart()?)?;
        self.facts
            .as_ref()
            .filter(|f| f.rom == rom)?
            .known
            .as_ref()
    }

    fn local_advert(&self, ap: HostAp) -> Option<Advert> {
        let cart = self.seated_cart()?;
        let (crc, bios) = self.game_known()?;
        Some(Advert {
            session: self.session?,
            game_crc: *crc,
            core: self.core,
            bios_crc: bios_of(bios, self.core),
            kind: self.link_mode(&cart.stem).0,
            freq_mhz: ap.freq_mhz,
            bssid: ap.bssid,
            platform: cart.platform.hardware(),
        })
    }

    fn advertise(&mut self) {
        let Some(ap) = self.hosted else {
            return;
        };
        let Some(advert) = self.local_advert(ap) else {
            return;
        };
        self.hosted = None;
        let nickname = self.nickname();
        eprintln!(
            "slot: invite: host advert {:04x} sent to the driver at {:.0} ms, nickname {nickname:?}",
            advert.session,
            crate::boot_time::ms()
        );
        self.ble.set(BleWant::Advertise {
            advert: crate::invite::encode(&advert),
            scan: crate::invite::scan_response(&nickname),
        });
        self.ble_on = true;
    }

    fn matching_host(&self, now: Millis) -> Option<Heard> {
        let cart = self.seated_cart()?;
        let (crc, bios) = self.game_known()?;
        let spot = Spot::Playing {
            platform: cart.platform.hardware(),
            crc: *crc,
        };
        let ignored = std::collections::HashSet::new();
        best_host(
            &self.heard,
            |a| worth_a_look(a, &spot, &ignored, bios_of(bios, a.core)),
            now,
        )
        .cloned()
    }

    /// Why none of the hosts heard will do, when one of them says so.
    fn unmatched_host(&self, now: Millis) -> Option<LinkFail> {
        let cart = self.seated_cart()?;
        let (crc, bios) = self.game_known()?;
        let spot = Spot::Playing {
            platform: cart.platform.hardware(),
            crc: *crc,
        };
        let any = |want: &dyn Fn(&Advert) -> bool| best_host(&self.heard, want, now).is_some();
        if any(&|a| crate::invite::same_game_only(a, &spot, bios_of(bios, a.core))) {
            return Some(LinkFail::OtherCore);
        }
        any(&|a| crate::invite::other_game(a, &spot)).then_some(LinkFail::OtherGame)
    }

    fn poll_ble(&mut self) {
        let clock = (self.ble_clock)();
        for mut heard in self.ble.heard() {
            let session = heard.advert.session;
            match self.heard.get(&session) {
                Some(old) if heard.nickname.is_none() => heard.nickname = old.nickname.clone(),
                Some(_) => {}
                None => eprintln!(
                    "slot: invite: heard session {session:04x} at {:.0} ms, {}",
                    crate::boot_time::ms(),
                    match &heard.nickname {
                        Some(name) => format!("nickname {name:?}"),
                        None => "no nickname yet".to_string(),
                    }
                ),
            }
            self.first_heard.entry(session).or_insert(heard.at);
            self.heard.insert(session, heard);
        }
        self.heard
            .retain(|_, h| clock.saturating_sub(h.at) <= crate::invite::FRESH_MS);
        let heard = &self.heard;
        self.first_heard.retain(|s, _| heard.contains_key(s));
        if let Some(facts) = &mut self.facts {
            if facts.known.is_none() {
                if let Ok(Some(known)) = facts.rx.try_recv() {
                    facts.known = Some(known);
                }
            }
        }
        self.advertise();
        let Some(waited) = self.join_wait else {
            return;
        };
        if let Some(heard) = self.matching_host(clock) {
            return self.join_host(heard);
        }
        let waited = self.now().saturating_sub(waited);
        let over = waited >= crate::link_net::HOST_BOUND.as_millis() as Millis;
        let fail = match self.unmatched_host(clock) {
            // Not before a host that matches had the time to be heard too.
            Some(LinkFail::OtherCore) if waited >= crate::invite::FRESH_MS => Some(LinkFail::OtherCore),
            // The friend may still be about to host this one.
            why if over => why.or(Some(LinkFail::NobodyCame)),
            _ => None,
        };
        if let Some(fail) = fail {
            self.ble_off();
            let (role, worked) = self.working_role(LinkRow::Join.client_id());
            self.game_menu = Some(GameMenu::Failed {
                role,
                fail,
                worked,
                since: self.now(),
            });
        }
    }

    pub fn invite_card(&self) -> Option<&InviteCard> {
        self.invite.as_ref()
    }

    pub fn set_invite_faces(&mut self, faces: InviteFaces) {
        self.invite_faces = Some(faces);
    }

    fn kid_listens(&self) -> bool {
        self.kid_locked()
            && matches!(self.phase, Phase::Shelf | Phase::Playing { .. })
            && !self.link_active()
            && self.starting.is_none()
            && self.game_menu.is_none()
            && !self.mystery_shown()
            && !self.shutting_down()
            && !self.relaunching()
    }

    fn poll_invites(&mut self) {
        if !self.kid_locked() || self.shutting_down() || self.relaunching() {
            self.invite = None;
        }
        let listen = self.kid_listens();
        if listen && !(self.ble_on && self.kid_listening) {
            self.ble.set(BleWant::Listen);
            self.ble_on = true;
            self.kid_listening = true;
        } else if !listen && self.kid_listening {
            self.kid_listening = false;
            self.ble_off();
        }
        if let Some(card) = &mut self.invite {
            match self.heard.get(&card.session()) {
                None => self.invite = None,
                Some(h) if h.nickname.is_some() && h.nickname != card.heard.nickname => {
                    eprintln!(
                        "slot: invite: card nickname {:?} arrived at {:.0} ms",
                        h.nickname.as_deref().unwrap_or_default(),
                        crate::boot_time::ms()
                    );
                    card.heard.nickname = h.nickname.clone();
                }
                Some(_) => {}
            }
        }
        // The child's shelf can lose the game while its card is up.
        let off = |c: &InviteCard| self.kid_kept_from(&c.stem, c.heard.advert.platform);
        if matches!(self.phase, Phase::Shelf) && self.invite.as_ref().is_some_and(off) {
            self.invite = None;
        }
        if !listen {
            return;
        }
        self.learn_bios();
        self.take_found();
        if self.invite.is_some() {
            return;
        }
        match self.phase {
            Phase::Playing { .. } => self.invite_in_game(),
            Phase::Shelf => self.invite_on_shelf(),
            _ => {}
        }
    }

    fn learn_bios(&mut self) {
        if let Some(bios) = &mut self.kid_bios {
            if bios.known.is_none() {
                if let Ok(list) = bios.rx.try_recv() {
                    bios.known = Some(list);
                }
            }
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut list = Vec::new();
            for platform in [
                Platform::Gba,
                Platform::Gb,
                Platform::Gbc,
                Platform::Nes,
                Platform::Snes,
                Platform::NeoGeo,
            ] {
                for core in crate::two_players::link_cores(platform) {
                    let crc = crate::two_players::match_crc(&root, platform, *core);
                    list.push((platform, *core, crc));
                }
            }
            let _ = tx.send(list);
        });
        self.kid_bios = Some(KidBios { rx, known: None });
    }

    fn kid_bios_of(&self, platform: Platform, core: Core) -> Option<u32> {
        self.kid_bios
            .as_ref()?
            .known
            .as_ref()?
            .iter()
            .find(|(p, c, _)| *p == platform && *c == core)
            .map(|(_, _, crc)| *crc)
    }

    fn named_or_waited(&self, heard: &Heard, clock: Millis) -> bool {
        if heard.nickname.is_some() {
            return true;
        }
        match self.first_heard.get(&heard.advert.session) {
            Some(at) => clock.saturating_sub(*at) >= crate::invite::NAME_WAIT_MS,
            None => true,
        }
    }

    fn open_invite(&mut self, heard: Heard, stem: String) {
        let title = slot_ui::clean_label(&stem);
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.draw_held = None;
        eprintln!(
            "slot: invite: card opened for session {:04x} at {:.0} ms, {} ms after first heard, {}",
            heard.advert.session,
            crate::boot_time::ms(),
            self.first_heard
                .get(&heard.advert.session)
                .map_or(0, |at| (self.ble_clock)().saturating_sub(*at)),
            match &heard.nickname {
                Some(name) => format!("nickname {name:?}"),
                None => "no nickname, showing the fallback".to_string(),
            }
        );
        let (session, ap) = (
            heard.advert.session,
            HostAp {
                freq_mhz: heard.advert.freq_mhz,
                bssid: heard.advert.bssid,
            },
        );
        self.invite = Some(InviteCard {
            heard,
            stem,
            title,
            shown_at: self.now(),
        });
        self.start_prejoin(session, ap);
    }

    fn start_prejoin(&mut self, session: u16, ap: HostAp) {
        if self.art_busy() {
            return;
        }
        self.drop_prejoin();
        self.radio_down();
        self.stop_romm();
        self.release_radio();
        self.prejoin = Some(Prejoin {
            session,
            ap,
            starter: None,
            accepted_at: None,
            go_since: None,
        });
        self.spawn_prejoin();
    }

    fn spawn_prejoin(&mut self) {
        let quiet = match &self.wifi {
            Some((w, _, _)) => !w.busy() && !w.snapshot().held,
            None => true,
        };
        let Some(p) = self.prejoin.as_mut().filter(|p| p.starter.is_none()) else {
            return;
        };
        if !quiet {
            return;
        }
        let (ap, go_since) = (p.ap, p.go_since);
        eprintln!(
            "slot: invite: joining the hotspot early at {:.0} ms",
            crate::boot_time::ms()
        );
        let held = go_since.is_none();
        let starter = (self.link_spawn)(RadioRole::Join(ap), link_port(), held);
        match go_since {
            None => p.starter = Some(starter),
            Some(since) => {
                self.prejoin = None;
                self.start_link_from(starter, LinkRow::Join.client_id(), since);
                if self.starting.is_none() {
                    self.close_game_menu();
                }
            }
        }
    }

    fn drop_prejoin(&mut self) {
        if self.prejoin.take().is_some() && !self.link_active() && self.starting.is_none() {
            self.radio.ask(RadioJob::Cool);
        }
    }

    fn sync_prejoin(&mut self) {
        let Some(p) = &self.prejoin else {
            return;
        };
        let carded = self
            .invite
            .as_ref()
            .is_some_and(|c| c.session() == p.session);
        let pending = p.accepted_at.is_some_and(|at| {
            self.now().saturating_sub(at) < crate::link_net::HOST_BOUND.as_millis() as Millis
        });
        let away = self.shutting_down() || matches!(self.phase, Phase::Doze { .. });
        if away || !(carded || pending) {
            return self.drop_prejoin();
        }
        self.spawn_prejoin();
    }

    fn invite_in_game(&mut self) {
        self.learn_game();
        let Some(cart) = self.seated_cart() else {
            return;
        };
        let stem = cart.stem.clone();
        let platform = cart.platform.hardware();
        let Some((crc, bios)) = self.game_known() else {
            return;
        };
        let spot = Spot::Playing {
            platform,
            crc: *crc,
        };
        let found = best_host(
            &self.heard,
            |a| worth_a_look(a, &spot, &self.ignored, bios_of(bios, a.core)),
            (self.ble_clock)(),
        )
        .cloned();
        if let Some(heard) = found {
            if self.named_or_waited(&heard, (self.ble_clock)()) {
                self.open_invite(heard, stem);
            }
        }
    }

    fn invite_on_shelf(&mut self) {
        let clock = (self.ble_clock)();
        let mut fresh: Vec<&Heard> = self
            .heard
            .values()
            .filter(|h| clock.saturating_sub(h.at) <= crate::invite::FRESH_MS)
            .filter(|h| {
                self.kid_bios_of(h.advert.platform, h.advert.core)
                    .is_some_and(|bios| worth_a_look(&h.advert, &Spot::Shelf, &self.ignored, bios))
            })
            .collect();
        fresh.sort_by_key(|h| std::cmp::Reverse(h.rssi));
        let (mut ask, mut found) = (None, None);
        for heard in fresh {
            match self.looked.get(&heard.advert.session) {
                Some(Some(stem)) if self.kid_kept_from(stem, heard.advert.platform) => {}
                Some(Some(stem)) => {
                    found = Some((heard.clone(), stem.clone()));
                    break;
                }
                Some(None) => {}
                None if ask.is_none() => ask = Some(heard.advert),
                None => {}
            }
        }
        if let Some((heard, stem)) = found {
            if self.named_or_waited(&heard, clock) {
                self.open_invite(heard, stem);
            }
            return;
        }
        if let (Some(advert), None) = (ask, self.finding) {
            self.ask_finder(advert);
        }
    }

    fn ask_finder(&mut self, advert: Advert) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let finder = self
            .finder
            .get_or_insert_with(|| crate::invite_find::GameFinder::spawn(root));
        finder.ask(advert.platform, advert.game_crc);
        eprintln!(
            "slot: invite: finder asked for {:08x} at {:.0} ms",
            advert.game_crc,
            crate::boot_time::ms()
        );
        self.finding = Some((advert.session, advert.game_crc));
    }

    fn take_found(&mut self) {
        let Some(finder) = &mut self.finder else {
            return;
        };
        while let Some((crc, stem)) = finder.answer() {
            if let Some((session, asked)) = self.finding {
                if asked == crc {
                    self.finding = None;
                    self.looked.insert(session, stem);
                }
            }
        }
    }

    fn invite_input(&mut self, action: Action) {
        match action {
            Action::GbaDown(Btn::B) => {
                if let Some(card) = self.invite.take() {
                    self.ignored.insert(card.session());
                }
            }
            Action::GbaDown(Btn::A) => self.accept_invite(),
            Action::VolumeUp | Action::VolumeDown | Action::MuteToggle => {
                self.adjust(action);
            }
            _ => {}
        }
    }

    fn accept_invite(&mut self) {
        let Some(card) = self.invite.take() else {
            return;
        };
        eprintln!(
            "slot: invite: card accepted at {:.0} ms",
            crate::boot_time::ms()
        );
        self.ignored.insert(card.session());
        let now = self.now();
        if let Some(p) = self
            .prejoin
            .as_mut()
            .filter(|p| p.session == card.session())
        {
            p.accepted_at = Some(now);
        }
        if self.seated().is_some() {
            self.flush_resume();
        } else if self.on_shelf() {
            let Some(seat) = self.invite_seat(&card.stem, card.heard.advert.platform) else {
                self.drop_prejoin();
                return;
            };
            self.invite_return = Some(self.here());
            self.sit(seat);
            self.insert(false);
        }
        self.join_host(card.heard);
    }

    pub fn link_reload_done(&mut self) {
        self.reloading_back = false;
        if crate::two_players::shares(self.core) {
            self.cheats_wanted = self.saved_cheat_codes();
        }
        let Some(reload) = self.reload.take() else {
            return;
        };
        if reload.fallback && reload.join.is_some() {
            let worked = self.working_role(LinkRow::Join.client_id()).1;
            self.game_menu = Some(GameMenu::Failed {
                role: LinkRow::Join,
                fail: LinkFail::NobodyCame,
                worked,
                since: self.now(),
            });
            return;
        }
        if reload.fallback {
            self.link_choices.insert(reload.stem, reload.from);
            self.close_game_menu();
            return self.refuse();
        }
        if reload.cancelled {
            return self.close_game_menu();
        }
        let since = match self.game_menu {
            Some(GameMenu::Working { since, .. }) => since,
            _ => self.now(),
        };
        self.begin_role(reload.role, reload.join, since);
    }

    pub fn link_reload_failed(&mut self) {
        let Some(mut reload) = self.reload.take() else {
            if std::mem::take(&mut self.reloading_back) {
                self.refuse_seated();
            }
            return;
        };
        if !reload.fallback {
            if reload.join.is_some() {
                self.link_core = None;
                self.link_kind_once = None;
                self.link_player = None;
            }
            self.link_reload = Some((reload.stem.clone(), reload.from_serial));
            reload.fallback = true;
            self.reload = Some(reload);
            return;
        }
        if reload.join.is_none() {
            self.link_choices.insert(reload.stem, reload.from);
        }
        self.refuse_seated();
    }

    pub fn selected_cart(&self) -> Option<&Cart> {
        self.shelf().carts.get(self.shelf().index)
    }

    pub fn selected_stem(&self) -> Option<&str> {
        self.shelf()
            .carts
            .get(self.shelf().index)
            .map(|c| c.stem.as_str())
    }

    pub fn battery(&self) -> Option<Battery> {
        self.battery
    }

    pub fn poweroff(&mut self) {
        self.settle_saves();
        self.drop_ble();
        if let Some(power) = &mut self.power {
            power.poweroff();
        }
    }

    pub fn apply(&mut self, action: Action) {
        self.finish_state_work_before(action);
        if matches!(self.phase, Phase::Playing { .. }) {
            let aid = match action {
                Action::LoadState => Some(crate::hardcore::Aid::LoadState),
                Action::RewindStart => Some(crate::hardcore::Aid::Rewind),
                _ => None,
            };
            if aid.is_some_and(|aid| !self.allow_aid(aid)) {
                return;
            }
        }
        let now = self.now();
        let eligible = self.idle_tv_eligible();
        if self.idle_tv.wake(now)
            && eligible
            && !matches!(
                action,
                Action::LidClose
                    | Action::LidOpen
                    | Action::PowerPress
                    | Action::PowerTap
                    | Action::PowerHold
                    | Action::PowerOff
                    | Action::BrightnessUp
                    | Action::BrightnessDown
            )
        {
            return;
        }
        self.track_held_dir(action);
        // Any press puts the notice of a game that cannot start away; a release does not, and
        // so not the release of the press that asked for the game.
        if !matches!(
            action,
            Action::GbaUp(_) | Action::MenuChordUp(_) | Action::RewindStop | Action::FfStop
        ) {
            self.hud.hush_notice();
        }
        match action {
            Action::LidClose => return self.close_lid(),
            Action::LidOpen => return self.wake(),
            Action::PowerPress => {
                if self.link_active() {
                    self.end_link();
                    return;
                }
                self.woke_on_press = matches!(self.phase, Phase::Doze { .. });
                if self.woke_on_press {
                    self.wake();
                }
                return self.flush_resume();
            }
            Action::PowerTap => return self.power_press(),
            Action::PowerHold => return self.hold_power(),
            Action::PowerOff => return,
            _ => {}
        }
        if matches!(self.phase, Phase::SetClock { .. }) && self.kid_locked() {
            if matches!(action, Action::GbaDown(Btn::A | Btn::B)) {
                self.confirm_clock();
            }
            return;
        }
        if let Phase::SetClock { picker, .. } = &mut self.phase {
            match action {
                Action::GbaDown(Btn::Left) | Action::ShelfLeft => picker.left(),
                Action::GbaDown(Btn::Right) | Action::ShelfRight => picker.right(),
                Action::GbaDown(Btn::Up) => picker.up(),
                Action::GbaDown(Btn::Down) => picker.down(),
                Action::GbaDown(Btn::A) | Action::Insert => picker.a(),
                Action::GbaDown(Btn::B) if !picker.b() => self.confirm_clock(),
                _ => {}
            }
            return;
        }
        self.lock_kid_on_close();
        let action = match self.kid_locked() {
            true => {
                let at = match self.phase {
                    _ if self.invite.is_some() => crate::kid::KidWhere::Invite,
                    Phase::Shelf if self.on_music() => crate::kid::KidWhere::Music,
                    Phase::Shelf => crate::kid::KidWhere::Shelf,
                    Phase::Playing { .. } => crate::kid::KidWhere::Playing,
                    _ => crate::kid::KidWhere::Other,
                };
                match crate::kid::allowed(at, self.state.kid_mode, action) {
                    Some(kept) => kept,
                    None => return,
                }
            }
            false => action,
        };
        if self.invite.is_some() {
            return self.invite_input(action);
        }
        let server_adjusts = matches!(
            action,
            Action::VolumeUp
                | Action::VolumeDown
                | Action::MuteToggle
                | Action::BrightnessUp
                | Action::BrightnessDown
        );
        let adjusts = self.fetch_art.is_some()
            || self.studio.is_some()
            || (self.server.is_some() && server_adjusts);
        if adjusts && self.adjust(action) {
            return;
        }
        if self.fetch_art.is_some() {
            return self.fetch_art_input(action);
        }
        if self.studio.is_some() {
            return self.studio_input(action);
        }
        if self.server.is_some() {
            return self.server_input(action);
        }
        if self.update.is_some() {
            return self.update_input(action);
        }
        if self.forget_prompt {
            return self.forget_input(action);
        }
        if self.keyboard.is_some() {
            return self.keyboard_input(action);
        }
        if self.repair_prompt {
            match action {
                Action::GbaDown(Btn::A) => self.begin_repair(),
                Action::GbaDown(Btn::B) => self.repair_prompt = false,
                _ => {}
            }
            return;
        }
        if let Some(step) = self.first_step().filter(|_| action != Action::RepairCard) {
            return self.first_step_input(step, action);
        }
        if self.mystery_shown() {
            return self.mystery_input(action);
        }
        if self.save_question.is_some() {
            return self.save_question_input(action);
        }
        if self.copies.is_some() {
            return self.copies_input(action);
        }
        if let Some(mode) = self.kid_prompt {
            match action {
                Action::GbaDown(Btn::A) => self.confirm_kid_mode(mode),
                Action::GbaDown(Btn::B) => self.kid_prompt = None,
                _ => {}
            }
            return;
        }
        if let Some(row) = self.reset_prompt {
            match action {
                Action::GbaDown(Btn::A) => self.reset_page(row),
                Action::GbaDown(Btn::B) => self.reset_prompt = None,
                _ => {}
            }
            return;
        }
        if self.delete_prompt {
            match action {
                Action::GbaDown(Btn::X) => {
                    self.delete_prompt = false;
                    match self.shot_viewer {
                        Some(_) => self.delete_shot(),
                        None => self.delete_selected(),
                    }
                }
                Action::GbaDown(Btn::B) => self.delete_prompt = false,
                _ => {}
            }
            return;
        }
        if action == Action::RepairCard {
            if self.repair_offered() {
                self.flush_resume();
                self.repair_prompt = self.may_stop(Stop::Repair);
            }
            return;
        }
        if self.adjust(action) {
            return;
        }
        match action {
            Action::GbaUp(Btn::Left) => self.shelf_mut().release_left(),
            Action::GbaUp(Btn::Right) => self.shelf_mut().release_right(),
            _ => {}
        }
        if self.game_menu.is_some() {
            return self.game_menu_input(action);
        }
        if let (Some(row), Phase::Playing { .. }) = (self.in_game_menu, &self.phase) {
            if action != Action::Eject && self.cheats.is_some() {
                return self.cheats_input(action);
            }
            if action != Action::Eject && self.notes.is_some() {
                return self.notes_input(action);
            }
            if action != Action::Eject && self.status_list.is_some() {
                return self.status_input(action);
            }
            if action != Action::Eject && self.booklet.is_some() {
                return self.booklet_input(action);
            }
            if action != Action::Eject && self.phone_page_shown() {
                return self.phone_input(action);
            }
            if action != Action::Eject && self.ach.sheet().is_some() {
                return self.achievements_input(action);
            }
            if action != Action::Eject {
                return self.in_game_menu_input(row, action);
            }
        }
        let now = self.now();
        match self.phase {
            Phase::Shelf if self.on_music() && self.edit.is_none() => self.music_input(action),
            Phase::Shelf if self.on_collection_wall() && self.edit.is_none() => self.wall_input(action),
            Phase::Shelf => match action {
                Action::SelectHold
                    if self.edit.is_none()
                        && self.core_picker.is_none()
                        && self.studio.is_none()
                        && self.ordered_collection().is_some() =>
                {
                    self.take_game()
                }
                Action::SelectHold
                    if self.core_picker.is_none() && self.studio.is_none() && !self.on_collection() =>
                {
                    if self.edit.is_none() {
                        let mut edit = crate::editing::Edit::selecting();
                        if let Some(game) = self.selected_game() {
                            edit.toggle(game);
                        }
                        self.edit = Some(edit);
                    }
                }
                // Holding Y puts a game in the player's collections.
                Action::FavoriteHold
                    if self.edit.is_none() && self.core_picker.is_none() && self.studio.is_none() =>
                {
                    self.open_collections()
                }
                // Holding X gives a game its status, where X alone does nothing else.
                Action::ForgetRecentHold
                    if self.edit.is_none()
                        && self.core_picker.is_none()
                        && self.studio.is_none()
                        && self.shelf_at != RECENTS_AT =>
                {
                    self.open_shelf_status()
                }
                _ if self.edit.is_some() && self.core_picker.is_none() => {
                    self.edit_input(action, now)
                }
                Action::SelectTap if self.core_picker.is_none() => self.open_studio(),
                Action::GbaDown(Btn::Start) if self.core_picker.is_none() => {
                    self.open_core_picker()
                }
                _ if self.core_picker.is_some() => self.core_picker_input(action),
                Action::PreviousShelf => self.switch_shelf(-1),
                Action::NextShelf => self.switch_shelf(1),
                Action::PreviousCollection => self.flip_stack(-1),
                Action::NextCollection => self.flip_stack(1),
                Action::Favorite => self.toggle_favorite(),
                Action::ForgetRecent if self.shelf_at == RECENTS_AT => self.forget_recent(),
                Action::GbaDown(Btn::Up) if self.grid_shown() => self.step_grid_row(false),
                Action::GbaDown(Btn::Down) if self.grid_shown() => self.step_grid_row(true),
                Action::ShelfLeft | Action::GbaDown(Btn::Left) if self.grid_shown() => self.step_grid(-1),
                Action::ShelfRight | Action::GbaDown(Btn::Right) if self.grid_shown() => self.step_grid(1),
                Action::GbaDown(Btn::Up) if self.in_list() => self.shelf_mut().left(),
                Action::GbaDown(Btn::Down) if self.in_list() => self.shelf_mut().right(),
                Action::ShelfLeft | Action::GbaDown(Btn::Left) if self.in_list() => self.jump_letter(-1),
                Action::ShelfRight | Action::GbaDown(Btn::Right) if self.in_list() => self.jump_letter(1),
                Action::GbaDown(Btn::Up) => self.jump_letter(-1),
                Action::GbaDown(Btn::Down) => self.jump_letter(1),
                Action::ShelfLeft | Action::GbaDown(Btn::Left) => self.shelf_mut().hold_left(now),
                Action::ShelfRight | Action::GbaDown(Btn::Right) => {
                    self.shelf_mut().hold_right(now)
                }
                Action::QuickMenu => self.open_quick_menu(),
                Action::GbaDown(Btn::A) => {
                    self.play_held = Some(now);
                    self.draw_held = None;
                }
                Action::GbaDown(Btn::B) => match self.wall_above() {
                    // Held, B is not for a draw then: there is no release to wait for.
                    Some(wall) if self.b_has_an_action() => self.open_wall(wall),
                    _ => self.draw_held = (!self.b_has_an_action()).then_some(None),
                },
                Action::GbaUp(Btn::B) => {
                    let short = self.draw_held.take().is_some();
                    if let Some(wall) = self.wall_above().filter(|_| short) {
                        self.open_wall(wall);
                    }
                }
                Action::GbaUp(Btn::A) => {
                    if self.play_held.take().is_some() && !self.unwrap_seated() {
                        self.press_play(!self.state.resume_insert);
                    }
                }
                Action::Insert if !self.unwrap_seated() => {
                    self.press_play(!self.state.resume_insert);
                }
                _ => {}
            },
            Phase::Inserting { .. } if action == Action::Eject => self.eject(),
            Phase::Playing { .. } => match action {
                Action::GbaDown(Btn::L1)
                    if self.slot_owns_the_shoulders()
                        && !self.bound_to_game(Btn::L1)
                        && !self.kid_locked() =>
                {
                    self.set_picture(VideoMode::Stretch)
                }
                Action::GbaDown(Btn::R1)
                    if self.slot_owns_the_shoulders()
                        && !self.bound_to_game(Btn::R1)
                        && !self.kid_locked() =>
                {
                    self.set_picture(VideoMode::Actual)
                }
                Action::Eject => self.eject(),
                Action::GameMenu => self.game_menu_shortcut(),
                Action::QuickMenu => self.tap_in_game_menu(Some(QuickRow::PLAY[0])),
                Action::Polaroids => self.double_tap_states(),
                Action::SaveState => self.state_work(StateWork::Save),
                Action::Screenshot if self.screen >= 1.0 && self.game_visible() => {
                    self.shot_wanted = true
                }
                Action::LoadState => self.state_work(StateWork::LoadNewest),
                Action::Reset => self.reset_game(),
                Action::Guide => self.open_guide(),
                Action::RewindStart if !self.may_rewind() => self.refuse(),
                Action::FfStart if !self.may_fast_forward() => self.refuse(),
                _ => {}
            },
            Phase::Polaroids { .. } if self.guide.is_some() => self.guide_input(action),
            Phase::Polaroids { .. } if self.shot_viewer.is_some() => self.shot_input(action),
            Phase::Polaroids { .. } => match action {
                Action::ShelfLeft | Action::GbaDown(Btn::Left) => self.flick(Polaroids::left),
                Action::ShelfRight | Action::GbaDown(Btn::Right) => self.flick(Polaroids::right),
                Action::GbaDown(Btn::A) => self.state_work(StateWork::LoadSelected),
                Action::GbaDown(Btn::B) | Action::Polaroids => self.close_polaroids(),
                Action::GbaDown(Btn::X) => self.undo(self.now()),
                Action::GbaDown(Btn::Y) => self.ask_to_delete(),
                Action::GbaDown(Btn::Start) => self.toggle_protected(),
                _ => {}
            },
            Phase::About if action == Action::GbaDown(Btn::B) || action == Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::About,
                }
            }
            Phase::About if action == Action::Restart || action == Action::GbaDown(Btn::X) => {
                if self.may_stop(Stop::Restart) {
                    self.begin_restart()
                }
            }
            Phase::QuickMenu { row } => self.quick_menu_input(row, action),
            Phase::Headset { .. } => self.headset_input(action),
            Phase::Networks { .. } => self.networks_input(action),
            Phase::NetworkScan { .. } => self.network_scan_input(action),
            Phase::NetworkPage { .. } => self.network_page_input(action),
            Phase::RommPair => self.pair_input(action),
            _ => {}
        }
    }

    pub(crate) fn open_quick_menu(&mut self) {
        self.search.close();
        self.shelf_has_booklet = self.booklet_of(self.selected_cart()).is_some();
        self.shelf_has_guide = self.guide_of(self.selected_cart()).is_some();
        self.shelf_has_preview = !self.previews_of(self.selected_cart()).is_empty();
        self.shelf_has_description = self.has_description_of(self.selected_cart());
        self.phase = Phase::QuickMenu {
            row: QuickRow::MAIN[0],
        };
    }

    fn quick_menu_input(&mut self, row: QuickRow, action: Action) {
        if let Some(page) = self.button_sheet {
            return self.button_sheet_input(page, action);
        }
        if row == QuickRow::Search && self.search.list_open() {
            return self.search_input(action);
        }
        self.search.close();
        if self.guide.is_some() && self.guide_on_shelf() {
            return self.guide_input(action);
        }
        if action == Action::GbaDown(Btn::Start) && self.offers_button_sheet() {
            self.way_out = self.way_out_of_the_game();
            self.button_sheet = Some(0);
            return;
        }
        if row == QuickRow::CheckGames && self.check.page().is_some() {
            return self.check_input(action);
        }
        if row == QuickRow::GameNotes && self.notes.is_some() {
            return self.notes_input(action);
        }
        if row == QuickRow::KidGames && self.kid_games.is_some() {
            return self.kid_games_input(action);
        }
        if row == QuickRow::Finished && self.collection_list.is_some() {
            return self.collections_input(action);
        }
        if row == QuickRow::Finished {
            return self.status_input(action);
        }
        if matches!(row, QuickRow::GameBooklet | QuickRow::GameBox | QuickRow::GamePreview) && self.booklet.is_some() {
            return self.booklet_input(action);
        }
        if row.binds() {
            match action {
                Action::GbaDown(Btn::A) => return self.start_capture(row),
                Action::GbaDown(Btn::X) => return self.set_binding(row, None),
                Action::GbaDown(Btn::Y) if !self.page_is_default(row) => {
                    self.reset_prompt = Some(row);
                    return;
                }
                Action::GbaDown(Btn::Left | Btn::Right) => return,
                _ => {}
            }
        }
        match (row, action) {
            (QuickRow::WallpaperTint, Action::GbaDown(btn @ (Btn::Left | Btn::Right))) => {
                self.change_setting(row, btn == Btn::Right);
                return self.peek_tint();
            }
            (_, Action::GbaDown(_)) if self.tint_peek.take().is_some() => self.hud.hush(),
            _ => {}
        }
        let row = match action {
            Action::GbaDown(Btn::Up) => row.up(&self.hidden_rows()),
            Action::GbaDown(Btn::Down) => row.down(&self.hidden_rows()),
            Action::GbaDown(Btn::Left) => return self.change_setting(row, false),
            Action::GbaDown(Btn::Right) => return self.change_setting(row, true),
            Action::GbaDown(Btn::A) => return self.open_quick_row(row),
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                let parent = match row {
                    QuickRow::ChooseFrench | QuickRow::ChooseEnglish => return,
                    QuickRow::ConsoleProfile | QuickRow::ConsoleShader | QuickRow::ConsoleScale => Some(self.screen_console),
                    _ => row.parent(),
                };
                self.phase = match parent {
                    Some(row) => Phase::QuickMenu { row },
                    None => Phase::Shelf,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::QuickMenu { row };
    }

    /// Whether the player can come to this shelf: what the search looks through.
    fn on_wall(&self, at: usize) -> bool {
        let (rack, shelf) = &self.shelves[at];
        if self.kid_one_shelf() {
            return at == self.kid_shelf_at();
        }
        let reached = match (self.state.shelf_mode, rack) {
            (_, Rack::AllGames) => false,
            (ShelfMode::Collections, Rack::Of(_)) => false,
            // They stand behind Favorites there.
            (ShelfMode::All, Rack::Collection(_)) => self.wall_there() || !self.shelf_is_hidden(Rack::Favorites),
            _ => true,
        };
        reached && !shelf.carts.is_empty() && !self.shelf_is_hidden(*rack)
    }

    /// Where the search shows a game: its console's shelf first, else the first that has it.
    fn search_seat(&self, platform: Platform, stem: &str) -> Option<(usize, usize)> {
        let own = self.rack_at(Rack::Of(platform));
        own.into_iter()
            .chain((0..self.shelves.len()).filter(|&at| Some(at) != own))
            .filter(|&at| self.on_wall(at))
            .find_map(|at| {
                let carts = &self.shelves[at].1.carts;
                let i = carts.iter().position(|c| c.platform == platform && c.stem == stem)?;
                Some((at, i))
            })
    }

    /// The shelves the search looks through.
    fn wall(&self) -> Vec<usize> {
        (0..self.shelves.len()).filter(|&at| self.on_wall(at)).collect()
    }

    /// The titles are read in the background while the player types.
    fn open_search(&mut self, text: &str) {
        let wall = self.wall();
        self.search.forget();
        self.search.read(wall.iter().flat_map(|&at| &self.shelves[at].1.carts));
        let hint = Some(crate::search::HINT);
        let layout = slot_ui::Layout::General;
        self.open_keyboard(crate::search::TITLE, hint, KeyboardFor::Search, layout, text);
    }

    fn search_typed(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        let wall = self.wall();
        self.search.ask(wall.iter().flat_map(|&at| &self.shelves[at].1.carts), text);
    }

    /// Takes what the search found, unless the player typed on or left since, or the wall is
    /// no longer the one it was found on.
    fn poll_search(&mut self) {
        let Some(answer) = self.search.answer() else {
            return;
        };
        let typed = match &self.keyboard {
            Some((kb, KeyboardFor::Search)) => kb.text().to_string(),
            _ => return,
        };
        if typed != answer.text {
            return;
        }
        let wall = self.wall();
        let now = crate::search_finder::mark(wall.iter().flat_map(|&at| &self.shelves[at].1.carts));
        if answer.mark != now {
            return self.search_typed(typed);
        }
        if let [only] = &answer.games[..] {
            self.keyboard = None;
            return self.show_found(only.platform, &only.stem);
        }
        if answer.games.is_empty() {
            if let Some((kb, _)) = &mut self.keyboard {
                kb.refuse_for_now(crate::search::NOTHING);
            }
            return;
        }
        self.search.open(answer.text, answer.games);
        self.keyboard = None;
    }

    /// Opens the shelf on a found game, without starting it. One gone since is refused.
    fn show_found(&mut self, platform: Platform, stem: &str) {
        let Some((at, i)) = self.search_seat(platform, stem) else {
            return self.refuse();
        };
        self.search.close();
        self.held_dir = None;
        self.phase = Phase::Shelf;
        self.land_on(at);
        self.shelf_mut().select(i);
        self.note_shelf();
    }

    fn search_input(&mut self, action: Action) {
        use crate::search::Step;
        match action {
            Action::GbaDown(Btn::Up) => self.search.step(Step::Up),
            Action::GbaDown(Btn::Down) => self.search.step(Step::Down),
            Action::GbaDown(Btn::L1) => self.search.step(Step::PageUp),
            Action::GbaDown(Btn::R1) => self.search.step(Step::PageDown),
            Action::GbaDown(Btn::A) => {
                if let Some(game) = self.search.chosen() {
                    self.show_found(game.platform, &game.stem);
                }
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                let text = self.search.close();
                self.open_search(&text);
            }
            _ => {}
        }
    }

    /// Reads the card apart, without a question: nothing is written here.
    fn open_check(&mut self) {
        let Some(root) = self.root.clone() else {
            return self.refuse();
        };
        let hidden = self.visibility.clone();
        self.check
            .start(move |stop, progress| slot_store::check_card(&root, &hidden, stop, progress));
    }

    fn check_input(&mut self, action: Action) {
        use crate::search::Step;
        match action {
            Action::GbaDown(Btn::Up) => self.check.step(Step::Up),
            Action::GbaDown(Btn::Down) => self.check.step(Step::Down),
            Action::GbaDown(Btn::L1) => self.check.step(Step::PageUp),
            Action::GbaDown(Btn::R1) => self.check.step(Step::PageDown),
            Action::GbaDown(Btn::A) => self.check.open(self.root.as_deref()),
            // After a repair, the list is made again.
            Action::GbaDown(Btn::B) | Action::QuickMenu if self.check.back() => self.open_check(),
            _ => {}
        }
    }

    pub fn check_games(&self) -> &crate::check_games::CheckGames {
        &self.check
    }

    pub fn check_games_mut(&mut self) -> &mut crate::check_games::CheckGames {
        &mut self.check
    }

    pub fn set_check_faces(&mut self, faces: crate::check_games::Faces) {
        self.check.set_faces(faces);
    }

    pub fn search(&self) -> &crate::search::Search {
        &self.search
    }

    pub fn set_search_faces(&mut self, faces: crate::search::Faces) {
        self.search.set_faces(faces);
    }

    /// Games found by a rescan outside the app (a RomM install), adopted once no edit holds
    /// the shelves.
    pub fn queue_rescan(&mut self, carts: Vec<Cart>) {
        self.romm_carts = Some(carts);
    }

    fn peek_tint(&mut self) {
        let now = self.now();
        let into = (self.tint_peek_alpha(now) * PEEK_IN_MS as f32) as Millis;
        self.tint_peek = Some(now.saturating_sub(into));
        let said = match self.state.wallpaper_tint {
            WallpaperTint::Off => Toast::TintOff,
            WallpaperTint::Low => Toast::TintLow,
            WallpaperTint::Medium => Toast::TintMedium,
            WallpaperTint::High => Toast::TintHigh,
        };
        self.hud.toast(said, now);
    }

    pub fn tint_peek_alpha(&self, now: Millis) -> f32 {
        let Some(at) = self.tint_peek else {
            return 0.0;
        };
        let t = now.saturating_sub(at);
        if slot_ui::readable::still() {
            return if t < PEEK_IN_MS + PEEK_HOLD_MS { 1.0 } else { 0.0 };
        }
        if t < PEEK_IN_MS {
            t as f32 / PEEK_IN_MS as f32
        } else if t < PEEK_IN_MS + PEEK_HOLD_MS {
            1.0
        } else {
            let out = t - PEEK_IN_MS - PEEK_HOLD_MS;
            (1.0 - out as f32 / PEEK_OUT_MS as f32).max(0.0)
        }
    }

    fn draw_tint_peek(&self, out: &mut Vec<Draw>) {
        let alpha = self.tint_peek_alpha(self.now());
        let Some((tex, tex_w)) = self.menu_backdrop().filter(|_| alpha > 0.0) else {
            return;
        };
        let canvas = self.canvas();
        out.push(Draw::Part {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: canvas.h,
            tex,
            alpha,
            uv: canvas.cover(tex_w as f32),
        });
        let tint = tint_alpha(self.state.wallpaper_tint);
        if tint > 0.0 && self.own_wallpaper_shown() {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: canvas.w,
                h: canvas.h,
                colour: [0.0, 0.0, 0.0, tint * alpha],
            });
        }
    }

    fn in_game_menu_input(&mut self, row: QuickRow, action: Action) {
        if row.local_controls() && self.kid_locked() {
            self.in_game_menu = Some(QuickRow::More);
            return;
        }
        if row.local_binds() && action == Action::GbaDown(Btn::Y) {
            self.reset_local_controls();
            return;
        }
        if let Some(page) = self.button_sheet {
            return self.button_sheet_input(page, action);
        }
        if action == Action::GbaDown(Btn::Start) && self.offers_button_sheet() {
            self.button_sheet = Some(0);
            return;
        }
        let skipped = self.in_game_skipped();
        let skipped = &skipped[..];
        if row.binds() {
            match action {
                Action::GbaDown(Btn::A) => return self.start_capture(row),
                Action::GbaDown(Btn::X) => return self.set_binding(row, None),
                Action::GbaDown(Btn::Y) if !self.page_is_default(row) => {
                    self.reset_prompt = Some(row);
                    return;
                }
                Action::GbaDown(Btn::Left | Btn::Right) => return,
                _ => {}
            }
        }
        self.in_game_menu = match action {
            Action::GbaDown(Btn::Up) => Some(row.up(skipped)),
            Action::GbaDown(Btn::Down) => Some(row.down(skipped)),
            Action::GbaDown(Btn::Left) => return self.change_setting(row, false),
            Action::GbaDown(Btn::Right) => return self.change_setting(row, true),
            Action::GbaDown(Btn::A) => return self.open_in_game_row(row),
            Action::GbaDown(Btn::B) => row.parent_in_game(),
            Action::QuickMenu => return self.tap_in_game_menu(None),
            Action::Polaroids => return self.double_tap_states(),
            _ => return,
        };
    }

    /// START opens the sheet from the first page of both menus, where its legend is.
    fn offers_button_sheet(&self) -> bool {
        match self.phase {
            Phase::Playing { .. } => {
                self.in_game_menu_shown().is_some_and(|row| row.page() == QuickRow::PLAY)
            }
            Phase::QuickMenu { row } => {
                row.page() == QuickRow::MAIN
                    && !self.search.list_open()
                    && !self.buttons_here().is_empty()
            }
            _ => false,
        }
    }

    /// Reads the card: once, as the sheet opens.
    fn way_out_of_the_game(&self) -> Option<Line> {
        let platform = self.selected_cart()?.platform;
        // On slot's own core a PSP game has its sheet, as the others.
        if platform == Platform::Psp && !self.ppsspp_ready() {
            return None;
        }
        crate::buttons_here::way_out(platform)
    }

    /// START, MENU or B gives the menu back.
    fn button_sheet_input(&mut self, page: usize, action: Action) {
        let last = self.button_pages() - 1;
        self.button_sheet = match action {
            Action::QuickMenu | Action::GbaDown(Btn::Start | Btn::B) => None,
            Action::GbaDown(Btn::Left) => Some(page.saturating_sub(1)),
            Action::GbaDown(Btn::Right) => Some((page + 1).min(last)),
            _ => return,
        };
    }

    pub fn button_rows(&self) -> Vec<crate::buttons_sheet::Row> {
        let mut lines = self.buttons_here();
        if matches!(self.phase, Phase::QuickMenu { .. }) {
            lines.extend(self.way_out);
        }
        crate::buttons_sheet::rows(&lines, self.playing_platform().is_console())
    }

    fn button_pages(&self) -> usize {
        self.button_rows().len().div_ceil(slot_ui::sheet_rows(self.canvas())).max(1)
    }

    /// The page of the sheet on screen: a row less may take the last one away.
    pub fn button_sheet(&self) -> Option<usize> {
        self.button_sheet.map(|page| page.min(self.button_pages() - 1))
    }

    pub fn set_button_sheet_faces(&mut self, faces: crate::buttons_sheet::SheetFaces) {
        self.button_sheet_faces = Some(faces);
    }

    pub fn set_buttons_legend(&mut self, face: (TexId, u32)) {
        self.buttons_legend = Some(face);
    }

    fn draw_button_sheet(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        slot_ui::draw_menu_ground(canvas, ground, out);
        if !self.two_panels {
            let (gauge, clock) = (self.gauge(), self.shelf_clock);
            slot_ui::draw_corners(canvas, gauge, self.hud_bolt, clock, out);
        }
        let Some(crate::buttons_sheet::SheetFaces { title, page: (tex, w, h) }) =
            self.button_sheet_faces
        else {
            return;
        };
        out.push(Draw::Tex {
            x: canvas.centred(slot_ui::TITLE_W as f32),
            y: (slot_ui::PLATE_H - slot_ui::TITLE_H as f32) / 2.0,
            w: slot_ui::TITLE_W as f32,
            h: slot_ui::TITLE_H as f32,
            tex: title,
            alpha: 1.0,
        });
        // A short last page starts where the others do.
        let rows = self.button_rows().len().min(slot_ui::sheet_rows(canvas));
        let full = rows as f32 * slot_ui::SHEET_PITCH as f32;
        let room = canvas.h - MOUTH_H - slot_ui::SHEET_TOP;
        let wide = (w - slot_ui::MENU_PAD) as f32;
        let s = slot_ui::readable::scale(wide, full, canvas.w - 2.0 * slot_ui::LEGEND_MARGIN, room);
        out.push(Draw::Tex {
            x: canvas.centred(wide * s).floor(),
            y: (slot_ui::SHEET_TOP + (room - full * s) / 2.0).floor(),
            w: w as f32 * s,
            h: h as f32 * s,
            tex,
            alpha: 1.0,
        });
    }

    fn open_in_game_row(&mut self, row: QuickRow) {
        if self.open_local_controls(row) {
            return;
        }
        match row {
            QuickRow::GameFilter | QuickRow::GameFraming | QuickRow::GameProfile | QuickRow::GameTuned | QuickRow::RestoreGameScreen => {
                self.change_game_screen(row, true);
                if row == QuickRow::RestoreGameScreen {
                    self.in_game_menu = Some(QuickRow::GameFilter);
                }
            }
            QuickRow::Resume => self.in_game_menu = None,
            QuickRow::Save => {
                self.in_game_menu = None;
                self.state_work(StateWork::Save);
            }
            QuickRow::Load => {
                self.in_game_menu = None;
                self.state_work(StateWork::LoadNewest);
            }
            QuickRow::UndoSave | QuickRow::UndoLoad | QuickRow::UndoReset => {
                self.in_game_menu = None;
                self.undo(self.now());
            }
            QuickRow::States => self.open_states(),
            QuickRow::Screenshots => self.open_shots(),
            QuickRow::Guide => self.open_guide(),
            QuickRow::Cheats => self.open_cheats(),
            QuickRow::Notes => self.open_notes(self.seated_cart().cloned()),
            QuickRow::GameDescription => self.open_description(false),
            QuickRow::PhonePad => self.open_phone_page(),
            QuickRow::Booklet => self.open_booklet(self.seated_cart().cloned()),
            QuickRow::Achievements => self.open_achievements(),
            QuickRow::GameHardcore => self.change_setting(row, true),
            QuickRow::Finished => self.open_status(self.seated_cart().cloned()),
            QuickRow::ExitGame => self.eject(),
            _ => {
                if let Some(child) = row.child() {
                    self.in_game_menu = Some(self.first_lit(child));
                }
            }
        }
    }

    fn tap_in_game_menu(&mut self, to: Option<QuickRow>) {
        if to.is_none() {
            self.cheats = None;
            self.notes = None;
            self.status_list = None;
            self.ach.close_sheet();
        }
        if to.is_some() && self.in_game_menu.is_none() {
            self.refresh_albums();
            self.hud.hush();
        }
        self.menu_tap = Some((self.now(), self.in_game_menu));
        self.in_game_menu = to;
    }

    fn in_game_menu_shown(&self) -> Option<QuickRow> {
        match self.menu_tap {
            Some((at, None)) if self.now().saturating_sub(at) < MENU_REVEAL_MS => None,
            _ => self.in_game_menu,
        }
    }

    fn double_tap_states(&mut self) {
        if let Some((at, before)) = self.menu_tap.take() {
            if self.now().saturating_sub(at) <= MENU_DOUBLE_TAP_MS {
                self.in_game_menu = before;
            }
        }
        match self.in_game_menu {
            Some(_) => self.open_states(),
            None => self.open_polaroids(),
        }
    }

    fn open_states(&mut self) {
        let before = self.in_game_menu;
        self.in_game_menu = None;
        self.open_polaroids();
        match self.phase {
            Phase::Polaroids { .. } => self.states_from_menu = true,
            _ => self.in_game_menu = before,
        }
    }

    fn open_quick_row(&mut self, row: QuickRow) {
        match row {
            QuickRow::GameFilter | QuickRow::GameFraming | QuickRow::GameProfile | QuickRow::GameTuned | QuickRow::RestoreGameScreen => {
                self.change_game_screen(row, true);
                if row == QuickRow::RestoreGameScreen {
                    self.phase = Phase::QuickMenu { row: QuickRow::GameFilter };
                }
            }
            QuickRow::PlayScreenThisGame => {}
            QuickRow::ChooseFrench | QuickRow::ChooseEnglish => {
                let selected = if row == QuickRow::ChooseFrench { Language::French } else { Language::English };
                let changed = self.state.language != selected;
                self.state.language = selected;
                self.state.language_picked = true;
                self.persist();
                self.phase = clock_screen(self.utc_secs(), &self.state, self.has_saved(), false);
                if changed {
                    self.switch_language();
                }
            }
            QuickRow::ScreenNes | QuickRow::ScreenSnes | QuickRow::ScreenMd
            | QuickRow::ScreenSms | QuickRow::ScreenGg | QuickRow::ScreenPs1 | QuickRow::ScreenDc | QuickRow::ScreenPsp | QuickRow::ScreenNeoGeo | QuickRow::ScreenTic80 => {
                self.screen_console = row;
                let page = QuickRow::ConsoleProfile.shown(&self.hidden_rows());
                self.phase = Phase::QuickMenu { row: page[0] };
            }
            QuickRow::ConsoleProfile | QuickRow::ConsoleShader | QuickRow::ConsoleScale => self.change_setting(row, true),
            QuickRow::Search => self.open_search(""),
            QuickRow::TurnOffMusic => self.turn_off_music(),
            QuickRow::GameNotes => self.open_notes(self.selected_cart().cloned()),
            QuickRow::ShelfDescription => self.open_description(true),
            QuickRow::GameGuide => self.open_guide(),
            QuickRow::GameBooklet => self.open_booklet(self.selected_cart().cloned()),
            QuickRow::GameBox => self.open_box(),
            QuickRow::GamePreview => self.open_preview(),
            QuickRow::KeptCopies => self.open_copies(),
            QuickRow::CheckGames => self.open_check(),
            QuickRow::MysteryBox => self.open_mystery(),
            QuickRow::KidGames => self.open_kid_games(),
            QuickRow::Server | QuickRow::Romm | QuickRow::FetchArt | QuickRow::ReplaceArt
                if !self.wifi_up() =>
            {
                self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
            }
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt if !self.wifi_up() => {
                self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
            }
            QuickRow::DateTime => {
                self.phase = clock_screen(self.utc_secs(), &self.state, self.has_saved(), true);
            }
            QuickRow::About => self.phase = Phase::About,
            QuickRow::FetchArt => self.open_fetch_missing_art(),
            QuickRow::ReplaceArt => self.open_replace_all_art(),
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt => self.open_fetch_box_art(),
            QuickRow::CheckUpdates => self.open_check_for_updates(),
            QuickRow::Server => self.open_server(),
            QuickRow::WifiPower => self.set_wifi_off(!self.state.wifi_off),
            QuickRow::Networks => self.open_networks(),
            QuickRow::Headset => self.open_headset(),
            QuickRow::RommProtocol | QuickRow::RommSelfSigned => self.change_setting(row, true),
            QuickRow::Nickname => {
                let text = self.state.nickname.clone();
                self.open_keyboard(
                    "Nickname",
                    None,
                    KeyboardFor::Nickname,
                    slot_ui::Layout::General,
                    &text,
                );
            }
            QuickRow::RommServer => {
                let text = self.romm.server.clone();
                self.open_keyboard(
                    "Server",
                    None,
                    KeyboardFor::RommServer,
                    slot_ui::Layout::Host,
                    &text,
                );
            }
            QuickRow::RommPort => {
                let text = self.romm.port.map(|p| p.to_string()).unwrap_or_default();
                self.open_keyboard(
                    "Port",
                    None,
                    KeyboardFor::RommPort,
                    slot_ui::Layout::Numeric,
                    &text,
                );
            }
            QuickRow::RommPair => self.pair_romm(),
            QuickRow::RommDisconnect => {
                self.romm_jobs.ask(RommJob::Disconnect(self.romm.clone()));
            }
            QuickRow::NasCopy => self.set_update(Some(UpdateState::Notice(NetNotice::NasCopy))),
            QuickRow::RommStatus | QuickRow::RommPairedServer | QuickRow::SyncPeers => {}
            QuickRow::RaAccount | QuickRow::RaHardcoreInfo => {}
            QuickRow::RaHardcore => self.change_setting(row, true),
            QuickRow::RaSignIn if !self.wifi_up() => {
                self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
            }
            QuickRow::RaSignIn => self.start_ra_sign_in(),
            QuickRow::RaSignOut => self.ra_sign_out(),
            QuickRow::SyncLink | QuickRow::SyncJoin | QuickRow::SyncNow if !self.wifi_up() => {
                self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
            }
            QuickRow::SyncLink => {
                self.start_sync();
                self.ask_sync(crate::sync::SyncCmd::Link);
            }
            QuickRow::SyncJoin => self.open_keyboard(
                "Code",
                None,
                KeyboardFor::SyncCode,
                slot_ui::Layout::Numeric,
                "",
            ),
            // The sync waits for the card to take what is held: say so rather than run forever.
            QuickRow::SyncNow if !self.held_saves.is_empty() => {
                self.hud.toast(Toast::SyncWaits, self.now());
            }
            QuickRow::SyncNow => {
                self.start_sync();
                self.sync_running = true;
                self.ask_sync(crate::sync::SyncCmd::Now);
            }
            QuickRow::SyncUnlink => {
                self.ask_sync(crate::sync::SyncCmd::Unlink);
                self.sync_peers.clear();
                self.sync_code = None;
                self.reseat_sync_cursor();
                self.hud.toast(Toast::SyncUnlinked, self.now());
            }
            QuickRow::Screen
            | QuickRow::ScreenGeneral
            | QuickRow::ScreenThisGame
            | QuickRow::Game
            | QuickRow::ScreenGba
            | QuickRow::ScreenGbc
            | QuickRow::ScreenGb
            | QuickRow::Shortcuts
            | QuickRow::General
            | QuickRow::Accessibility
            | QuickRow::Ambience
            | QuickRow::System
            | QuickRow::Network
            | QuickRow::Romm
            | QuickRow::Ra
            | QuickRow::Sync
            | QuickRow::Wifi
            | QuickRow::Controls
            | QuickRow::ControlsShelf
            | QuickRow::ControlsCollections
            | QuickRow::ControlsInGame => {
                if let Some(row) = row.child() {
                    let row = row.shown(&self.hidden_rows())[0];
                    self.phase = Phase::QuickMenu { row };
                }
            }
            QuickRow::Brightness
            | QuickRow::BlueLight
            | QuickRow::Saturation
            | QuickRow::Contrast
            | QuickRow::PlayBrightness
            | QuickRow::PlayBlueLight
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::ResumeInsert
            | QuickRow::ResumePowerOn
            | QuickRow::Rewind
            | QuickRow::FastForward
            | QuickRow::FastForwardSound
            | QuickRow::GbaColourCorrection
            | QuickRow::GbColourCorrection
            | QuickRow::GbcColourCorrection
            | QuickRow::GbaProfile
            | QuickRow::GbcProfile
            | QuickRow::GbProfile
            | QuickRow::GbaShader
            | QuickRow::GbShader
            | QuickRow::GbcShader
            | QuickRow::GbPalette
            | QuickRow::Rumble
            | QuickRow::LeftStick
            | QuickRow::Theme
            | QuickRow::Recents
            | QuickRow::ShelfMode
            | QuickRow::SortBy
            | QuickRow::ShelfView
            | QuickRow::ShowTitles
            | QuickRow::YearReview
            | QuickRow::ShelfTv
            | QuickRow::LargeText
            | QuickRow::HighContrast
            | QuickRow::ReducedMotion
            | QuickRow::MenuColors
            | QuickRow::CartSounds
            | QuickRow::ButtonSounds
            | QuickRow::ShelfMusic
            | QuickRow::SilentStart
            | QuickRow::TestVersions
            | QuickRow::BatteryDisplay
            | QuickRow::Language
            | QuickRow::Disc
            | QuickRow::PlayerOne
            | QuickRow::PhonePad
            | QuickRow::SnesCore
            | QuickRow::NeoGeoBios
            | QuickRow::NeoGeoRegion
            | QuickRow::GameLanguage
            | QuickRow::Preemptive
            | QuickRow::KidMode
            | QuickRow::KidShelf
            | QuickRow::Wallpaper
            | QuickRow::BootScreen
            | QuickRow::WallpaperTint
            | QuickRow::Resume
            | QuickRow::UndoSave
            | QuickRow::UndoLoad
            | QuickRow::UndoReset
            | QuickRow::States
            | QuickRow::Screenshots
            | QuickRow::Guide
            | QuickRow::Settings
            | QuickRow::Save
            | QuickRow::Load
            | QuickRow::More
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::GbBezel
            | QuickRow::GbcBezel
            | QuickRow::GbaOverlay
            | QuickRow::GbOverlay
            | QuickRow::GbcOverlay
            | QuickRow::Overlay
            | QuickRow::GbaBezel
            | QuickRow::GbaScale
            | QuickRow::GbScale
            | QuickRow::GbcScale
            | QuickRow::GbStretch
            | QuickRow::GbcStretch
            | QuickRow::GbaBlending
            | QuickRow::GbcBlending
            | QuickRow::GbBlending
            | QuickRow::Blending
            | QuickRow::Scale
            | QuickRow::Stretch
            | QuickRow::Bezel
            | QuickRow::ShelfPrev
            | QuickRow::ShelfNext
            | QuickRow::ShelfFavorite
            | QuickRow::ShelfForget
            | QuickRow::ShelfFinish
            | QuickRow::CollPrev
            | QuickRow::CollNext
            | QuickRow::PlayControls
            | QuickRow::GameControls
            | QuickRow::LocalScope
            | QuickRow::LocalLayout
            | QuickRow::LocalScale
            | QuickRow::LocalSwitch
            | QuickRow::LocalTouch
            | QuickRow::LocalStick
            | QuickRow::LocalDrawing
            | QuickRow::LocalRumble
            | QuickRow::RestoreLocalControls
            | QuickRow::LocalUp
            | QuickRow::LocalDown
            | QuickRow::LocalLeft
            | QuickRow::LocalRight
            | QuickRow::LocalA
            | QuickRow::LocalB
            | QuickRow::LocalSelect
            | QuickRow::LocalStart
            | QuickRow::LocalL
            | QuickRow::LocalR
            | QuickRow::LocalTurboA
            | QuickRow::LocalTurboB
            | QuickRow::GameUp
            | QuickRow::GameDown
            | QuickRow::GameLeft
            | QuickRow::GameRight
            | QuickRow::GameA
            | QuickRow::GameB
            | QuickRow::GameSelect
            | QuickRow::GameStart
            | QuickRow::GameL
            | QuickRow::GameR
            | QuickRow::GameTurboA
            | QuickRow::GameTurboB
            | QuickRow::ScSave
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
            | QuickRow::ScGuide
            | QuickRow::Finished
            | QuickRow::Notes
            | QuickRow::Booklet
            | QuickRow::GameDescription
            | QuickRow::Cheats
            | QuickRow::Achievements
            | QuickRow::GameHardcore
            | QuickRow::LidOff => {}
        }
    }

    fn change_setting(&mut self, row: QuickRow, right: bool) {
        if row == QuickRow::LocalLayout {
            return self.step_ds_layout(right);
        }
        if row == QuickRow::LocalScale {
            return self.flip_ds_fill();
        }
        if row == QuickRow::LocalDrawing {
            return self.flip_ds_drawing();
        }
        if row == QuickRow::LocalStick {
            return self.flip_ds_stick();
        }
        if matches!(row, QuickRow::LocalScope | QuickRow::LocalRumble) && self.open_local_controls(row) {
            return;
        }
        if matches!(row, QuickRow::RaHardcore | QuickRow::GameHardcore) {
            self.state.ra_hardcore = !self.state.ra_hardcore;
            if self.state.ra_hardcore {
                self.hud.toast(Toast::HardcoreNext, self.now());
            } else {
                self.hardcore.disable();
                if matches!(self.phase, Phase::Playing { .. }) {
                    self.cheats_wanted = self.saved_cheat_codes();
                }
            }
            self.persist();
            return;
        }
        if matches!(row, QuickRow::GameFilter | QuickRow::GameFraming | QuickRow::GameProfile | QuickRow::GameTuned) {
            return self.change_game_screen(row, right);
        }
        if let Some(platform) = self.profile_row(row) {
            let to = self.profiles.console(platform).step(self.profile_choices(platform), right);
            let result = self.profiles.set_console(self.root.as_deref(), platform, to);
            return self.profile_written(result);
        }
        if self.in_game_menu.is_some() {
            let settings = self.seated_cart().map(|cart| self.game_screens.get(cart)).unwrap_or_default();
            match row {
                QuickRow::Shader if self.seated_cart().is_some_and(|cart| self.over_console_shader(cart).is_some()) => return self.change_game_screen(QuickRow::GameFilter, right),
                QuickRow::Scale | QuickRow::Stretch if settings.framing.is_some() => {
                    return self.change_game_screen(QuickRow::GameFraming, right);
                }
                _ => {}
            }
        }
        if row == QuickRow::Finished {
            return self.open_status(self.seated_cart().cloned());
        }
        if row == QuickRow::Disc {
            self.step_disc(right);
            return;
        }
        if row == QuickRow::PlayerOne {
            self.second_pad.swapped = !self.second_pad.swapped;
            return;
        }
        if row == QuickRow::PhonePad {
            return self.open_phone_page();
        }
        match row {
            QuickRow::RommProtocol => {
                self.romm.protocol = match self.romm.protocol {
                    crate::romm::Protocol::Https => crate::romm::Protocol::Http,
                    crate::romm::Protocol::Http => crate::romm::Protocol::Https,
                };
                return self.save_romm();
            }
            QuickRow::RommSelfSigned => {
                self.romm.self_signed = !self.romm.self_signed;
                return self.save_romm();
            }
            _ => {}
        }
        if row == QuickRow::Headset {
            return self.open_headset();
        }
        if row == QuickRow::WifiPower {
            return self.set_wifi_off(!self.state.wifi_off);
        }
        if row == QuickRow::Blending {
            let to = self
                .blending_in_play()
                .step(Blending::choices(self.core), right);
            match self.playing_platform().hardware() {
                Platform::Gb => self.state.blending_gb = to,
                Platform::Gbc => self.state.blending_gbc = to,
                _ => self.state.blending_gba = to,
            }
            self.persist();
            return;
        }
        if row == QuickRow::Overlay {
            self.cycle_overlay(self.playing_platform(), right);
            self.persist();
            return;
        }
        if let Some(platform) = self.console_picture_row(row) {
            match row {
                QuickRow::Shader | QuickRow::ConsoleShader => {
                    let shader = self.state.console_picture(platform).0.step(&Shader::CONSOLE, right);
                    self.state.set_console_shader(platform, shader);
                }
                _ => { self.state.toggle_console_fill(platform); }
            }
            self.persist();
            return;
        }
        let row = self.playing_row(row);
        if let QuickRow::Saturation | QuickRow::Contrast = row {
            let (level, max) = match row {
                QuickRow::Saturation => (&mut self.state.saturation, SATURATION_MAX),
                _ => (&mut self.state.contrast, CONTRAST_MAX),
            };
            *level = match right {
                true => up(*level, 1, max),
                false => level.saturating_sub(1),
            };
            self.persist_soon();
            return;
        }
        if row == QuickRow::Brightness {
            self.step_brightness(right);
            return;
        }
        if row == QuickRow::BlueLight {
            let now = self.state.blue_light;
            let to = match right {
                true => up(now, 1, BLUE_LIGHT_MAX),
                false => now.saturating_sub(1),
            };
            self.set_level(HudKind::BlueLight, to);
            return;
        }
        if let QuickRow::Palette | QuickRow::GbPalette = row {
            let to = match right {
                true => self.state.gb_colors().next(),
                false => self.state.gb_colors().prev(),
            };
            self.state.set_gb_colors(to);
            self.palette_pending = Some(to);
            self.persist();
            return;
        }
        if let QuickRow::GbaScale | QuickRow::GbScale | QuickRow::GbcScale = row {
            let platform = match row {
                QuickRow::GbaScale => Platform::Gba,
                QuickRow::GbScale => Platform::Gb,
                _ => Platform::Gbc,
            };
            self.cycle_scale(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::GbStretch | QuickRow::GbcStretch = row {
            let platform = match row {
                QuickRow::GbStretch => Platform::Gb,
                _ => Platform::Gbc,
            };
            self.cycle_stretch(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::GbaOverlay | QuickRow::GbOverlay | QuickRow::GbcOverlay = row {
            let platform = match row {
                QuickRow::GbaOverlay => Platform::Gba,
                QuickRow::GbOverlay => Platform::Gb,
                _ => Platform::Gbc,
            };
            self.cycle_overlay(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::GbaBezel | QuickRow::GbBezel | QuickRow::GbcBezel = row {
            let platform = match row {
                QuickRow::GbaBezel => Platform::Gba,
                QuickRow::GbBezel => Platform::Gb,
                _ => Platform::Gbc,
            };
            self.cycle_bezel(platform, right);
            self.persist();
            return;
        }
        if row == QuickRow::Wallpaper {
            self.cycle_wallpaper(right);
            self.persist();
            return;
        }
        if row == QuickRow::BootScreen {
            return self.step_boot_screen(right);
        }
        if row == QuickRow::Recents {
            self.state.show_recents = !self.state.show_recents;
            self.restock_recents();
            self.persist();
            return;
        }
        if row == QuickRow::ShelfMode {
            self.set_shelf_mode(match self.state.shelf_mode {
                ShelfMode::All => ShelfMode::Collections,
                ShelfMode::Collections => ShelfMode::All,
            });
            return;
        }
        if row == QuickRow::SortBy {
            self.state.shelf_sort = self.state.shelf_sort.step(right);
            self.arrange_shelves();
            self.persist();
            return;
        }
        if row == QuickRow::ShelfView {
            return self.step_shelf_view(right);
        }
        if row == QuickRow::KidMode {
            return self.step_kid_mode(right);
        }
        if row == QuickRow::KidShelf {
            return self.step_kid_shelf(right);
        }
        if row == QuickRow::YearReview {
            if let Some(root) = &self.root {
                let written = self.habits.toggle_review(root);
                self.card_writes.wrote("year-review.txt", &written);
            }
            return;
        }
        if row == QuickRow::ShelfTv {
            self.state.shelf_tv = !self.state.shelf_tv;
            self.persist();
            return;
        }
        if row == QuickRow::ShowTitles {
            self.state.show_titles = !self.state.show_titles;
            self.persist();
            return;
        }
        if row == QuickRow::LargeText {
            self.state.large_text = !self.state.large_text;
            self.ask_readable();
            self.persist();
            return;
        }
        if row == QuickRow::HighContrast {
            self.state.high_contrast = !self.state.high_contrast;
            self.ask_readable();
            self.persist();
            return;
        }
        if row == QuickRow::ReducedMotion {
            self.state.reduced_motion = !self.state.reduced_motion;
            self.hud.set_reduced_motion(self.state.reduced_motion);
            self.ask_readable();
            self.persist();
            return;
        }
        if row.page() == QuickRow::AMBIENCE {
            return self.step_ambience(row, right);
        }
        if row == QuickRow::LidOff {
            let n = LID_OFF_MIN.len();
            let at = LID_OFF_MIN
                .iter()
                .position(|m| *m == self.lid_off_min())
                .unwrap_or(1);
            self.state.lid_off_min = Some(
                LID_OFF_MIN[if right {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                }],
            );
            self.persist();
            return;
        }
        let gba_shaders = self.gba_shaders();
        let console_rewind = self.console_rewind_row();
        let s = &mut self.state;
        match row {
            QuickRow::FastForward => {
                let to = ff_next(s.ff_speed, right);
                if to == s.ff_speed {
                    return;
                }
                s.ff_speed = to;
            }
            QuickRow::FastForwardSound => s.ff_sound = !s.ff_sound,
            QuickRow::GbaColourCorrection => {
                s.colour_correction_gba = !s.colour_correction_gba;
                self.colour_pending = Some(self.colour_correction());
            }
            QuickRow::GbColourCorrection => {
                s.colour_correction_gb = !s.colour_correction_gb;
                self.colour_pending = Some(self.colour_correction());
            }
            QuickRow::GbcColourCorrection => {
                s.colour_correction_gbc = !s.colour_correction_gbc;
                self.colour_pending = Some(self.colour_correction());
            }
            QuickRow::GbaShader => {
                let to = s.shader_gba.step(gba_shaders, right);
                if to == s.shader_gba {
                    return;
                }
                s.shader_gba = to;
            }
            QuickRow::GbShader => {
                let to = s.shader_gb.step(&Shader::GB, right);
                if to == s.shader_gb {
                    return;
                }
                s.shader_gb = to;
            }
            QuickRow::GbcShader => {
                let to = s.shader_gbc.step(&Shader::GB, right);
                if to == s.shader_gbc {
                    return;
                }
                s.shader_gbc = to;
            }
            QuickRow::Rumble => s.rumble = !s.rumble,
            QuickRow::LeftStick => s.left_stick_dpad = !s.left_stick_dpad,
            QuickRow::ResumeInsert => s.resume_insert = !s.resume_insert,
            QuickRow::ResumePowerOn => s.resume_power_on = !s.resume_power_on,
            QuickRow::Rewind if console_rewind => s.rewind_console = !s.rewind_console,
            QuickRow::Rewind => s.rewind = !s.rewind,
            QuickRow::GbaBlending => {
                s.blending_gba = s.blending_gba.step(&Blending::ALL, right);
            }
            QuickRow::GbcBlending => {
                s.blending_gbc = s.blending_gbc.step(&Blending::ALL, right);
            }
            QuickRow::GbBlending => {
                s.blending_gb = s.blending_gb.step(&Blending::ALL, right);
            }
            QuickRow::Theme => s.appearance = s.appearance.toggle(),
            QuickRow::BatteryDisplay => s.battery_display = s.battery_display.step(right),
            QuickRow::TestVersions => s.test_versions = !s.test_versions,
            QuickRow::Language => s.language = s.language.toggle(),
            QuickRow::SnesCore => {
                s.snes_core = match s.snes_core {
                    Core::Snes9x => Core::Snes9x2005,
                    _ => Core::Snes9x,
                };
                slot_store::set_default_snes_core(s.snes_core);
            }
            QuickRow::Preemptive => {
                s.preemptive_frames = (s.preemptive_frames.min(2) + if right { 1 } else { 2 }) % 3;
            }
            QuickRow::NeoGeoBios => {
                s.neogeo_bios = s.neogeo_bios.step(right);
                slot_store::set_neo_geo_choice(s.neogeo_bios, s.neogeo_region);
            }
            QuickRow::NeoGeoRegion => {
                s.neogeo_region = s.neogeo_region.step(right);
                slot_store::set_neo_geo_choice(s.neogeo_bios, s.neogeo_region);
            }
            QuickRow::GameLanguage => {
                s.game_language = s.game_language.step(right);
                slot_store::set_game_language(s.game_language, s.language);
            }
            QuickRow::WallpaperTint => s.wallpaper_tint = s.wallpaper_tint.step(right),
            QuickRow::ScreenGeneral
            | QuickRow::Brightness
            | QuickRow::BlueLight
            | QuickRow::Saturation
            | QuickRow::Contrast
            | QuickRow::PlayBrightness
            | QuickRow::PlayBlueLight
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::Wallpaper
            | QuickRow::BootScreen
            | QuickRow::Recents
            | QuickRow::ShelfMode
            | QuickRow::SortBy
            | QuickRow::ShelfView
            | QuickRow::ShowTitles
            | QuickRow::YearReview
            | QuickRow::ShelfTv
            | QuickRow::LargeText
            | QuickRow::HighContrast
            | QuickRow::ReducedMotion
            | QuickRow::MenuColors
            | QuickRow::CartSounds
            | QuickRow::ButtonSounds
            | QuickRow::ShelfMusic
            | QuickRow::SilentStart
            | QuickRow::Accessibility
            | QuickRow::Ambience
            | QuickRow::KidMode
            | QuickRow::KidShelf
            | QuickRow::DateTime
            | QuickRow::About
            | QuickRow::Screen
            | QuickRow::Game
            | QuickRow::Resume
            | QuickRow::UndoSave
            | QuickRow::UndoLoad
            | QuickRow::UndoReset
            | QuickRow::States
            | QuickRow::Screenshots
            | QuickRow::Guide
            | QuickRow::Settings
            | QuickRow::Save
            | QuickRow::Load
            | QuickRow::More
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::GbPalette
            | QuickRow::ScreenGba
            | QuickRow::ScreenGbc
            | QuickRow::ScreenGb
            | QuickRow::GbBezel
            | QuickRow::GbcBezel
            | QuickRow::GbaOverlay
            | QuickRow::GbOverlay
            | QuickRow::GbcOverlay
            | QuickRow::Overlay
            | QuickRow::GbaBezel
            | QuickRow::GbaScale
            | QuickRow::GbScale
            | QuickRow::GbcScale
            | QuickRow::GbStretch
            | QuickRow::GbcStretch
            | QuickRow::Blending
            | QuickRow::Scale
            | QuickRow::Stretch
            | QuickRow::Bezel
            | QuickRow::General
            | QuickRow::Search
            | QuickRow::TurnOffMusic
            | QuickRow::KeptCopies
            | QuickRow::CheckGames
            | QuickRow::MysteryBox
            | QuickRow::KidGames
            | QuickRow::System
            | QuickRow::ShelfPrev
            | QuickRow::ShelfNext
            | QuickRow::ShelfFavorite
            | QuickRow::ShelfForget
            | QuickRow::ShelfFinish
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
            | QuickRow::ConsoleShader
            | QuickRow::ConsoleScale
            | QuickRow::CollPrev
            | QuickRow::CollNext
            | QuickRow::PlayControls
            | QuickRow::Shortcuts
            | QuickRow::GameControls
            | QuickRow::LocalScope
            | QuickRow::LocalLayout
            | QuickRow::LocalScale
            | QuickRow::LocalSwitch
            | QuickRow::LocalTouch
            | QuickRow::LocalStick
            | QuickRow::LocalDrawing
            | QuickRow::LocalRumble
            | QuickRow::RestoreLocalControls
            | QuickRow::LocalUp
            | QuickRow::LocalDown
            | QuickRow::LocalLeft
            | QuickRow::LocalRight
            | QuickRow::LocalA
            | QuickRow::LocalB
            | QuickRow::LocalSelect
            | QuickRow::LocalStart
            | QuickRow::LocalL
            | QuickRow::LocalR
            | QuickRow::LocalTurboA
            | QuickRow::LocalTurboB
            | QuickRow::GameUp
            | QuickRow::GameDown
            | QuickRow::GameLeft
            | QuickRow::GameRight
            | QuickRow::GameA
            | QuickRow::GameB
            | QuickRow::GameSelect
            | QuickRow::GameStart
            | QuickRow::GameL
            | QuickRow::GameR
            | QuickRow::GameTurboA
            | QuickRow::GameTurboB
            | QuickRow::ScSave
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
            | QuickRow::ScGuide
            | QuickRow::Controls
            | QuickRow::ControlsShelf
            | QuickRow::ControlsCollections
            | QuickRow::ControlsInGame
            | QuickRow::LidOff
            | QuickRow::FetchArt
            | QuickRow::ReplaceArt
            | QuickRow::Network
            | QuickRow::Wifi
            | QuickRow::WifiPower
            | QuickRow::Networks
            | QuickRow::CheckUpdates
            | QuickRow::Romm
            | QuickRow::RommProtocol
            | QuickRow::RommServer
            | QuickRow::RommPort
            | QuickRow::RommSelfSigned
            | QuickRow::RommPair
            | QuickRow::RommStatus
            | QuickRow::NasCopy
            | QuickRow::RommPairedServer
            | QuickRow::RommDisconnect
            | QuickRow::Ra
            | QuickRow::RaAccount
            | QuickRow::RaHardcore
            | QuickRow::GameHardcore
            | QuickRow::RaHardcoreInfo
            | QuickRow::RaSignIn
            | QuickRow::RaSignOut
            | QuickRow::Sync
            | QuickRow::SyncPeers
            | QuickRow::SyncNow
            | QuickRow::SyncLink
            | QuickRow::SyncJoin
            | QuickRow::SyncUnlink
            | QuickRow::Nickname
            | QuickRow::Disc
            | QuickRow::PlayerOne
            | QuickRow::PhonePad
            | QuickRow::Headset
            | QuickRow::Finished
            | QuickRow::Notes
            | QuickRow::Booklet
            | QuickRow::GameGuide
            | QuickRow::GameBooklet
            | QuickRow::GameBox
            | QuickRow::GamePreview
            | QuickRow::GameNotes
            | QuickRow::GameDescription
            | QuickRow::ShelfDescription
            | QuickRow::Cheats
            | QuickRow::Achievements
            | QuickRow::ScreenThisGame
            | QuickRow::PlayScreenThisGame
            | QuickRow::GameFilter
            | QuickRow::GameFraming
            | QuickRow::RestoreGameScreen
            | QuickRow::GbaProfile
            | QuickRow::GbcProfile
            | QuickRow::GbProfile
            | QuickRow::ConsoleProfile
            | QuickRow::GameProfile
            | QuickRow::GameTuned
            | QuickRow::Server => return,
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt => return,
        }
        self.persist();
        if row == QuickRow::Language {
            self.switch_language();
        }
    }

    /// Every face slot drew is in the old language, so outside a game slot starts again to draw
    /// them anew; in a game the new words come with the next start.
    fn switch_language(&mut self) {
        slot_ui::i18n::set_lang(ui_lang(self.state.language));
        slot_store::set_game_language(self.state.game_language, self.state.language);
        self.relaunch_for_faces();
    }

    /// Not with a save or a state the card still refuses: it is only in memory, and the rest of the faces
    /// can wait for the next start.
    fn relaunch_for_faces(&mut self) {
        if self.root.is_some() && !matches!(self.phase, Phase::Playing { .. }) {
            self.settle_saves();
            self.relaunching = self.held_saves.is_empty() && self.held_states.is_empty();
        }
    }

    pub fn apply_at(&mut self, action: Action, now: Millis) {
        self.clock = now as f64;
        self.apply(action);
    }

    fn step_shader(&mut self, right: bool) {
        if !matches!(self.phase, Phase::Inserting { .. } | Phase::Playing { .. }) {
            return;
        }
        if self.seated_cart().is_some_and(|cart| self.over_console_shader(cart).is_some()) {
            // The console's own filter is not the one on the screen: it stays as it is.
            if self.kid_locked() {
                return;
            }
            self.change_game_screen(QuickRow::GameFilter, right);
            self.hud.toast(shader_toast(self.screen_shader()), self.now());
            return;
        }
        let platform = self.playing_platform();
        let gba_shaders = self.gba_shaders();
        let (shader, choices) = match platform {
            Platform::Gba | Platform::Gbav => (&mut self.state.shader_gba, gba_shaders),
            #[cfg(feature = "nds")]
            Platform::Nds => (&mut self.state.shader_gba, gba_shaders),
            Platform::Gb => (&mut self.state.shader_gb, &Shader::GB[..]),
            Platform::Gbc => (&mut self.state.shader_gbc, &Shader::GB[..]),
            Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => {
                let shader = self.state.console_picture(platform).0.step(&Shader::CONSOLE, right);
                self.state.set_console_shader(platform, shader);
                self.persist();
                self.hud.toast(shader_toast(shader), self.now());
                return;
            }
        };
        *shader = shader.step(choices, right);
        let said = shader_toast(*shader);
        self.persist();
        self.hud.toast(said, self.now());
    }

    pub(crate) fn adjust(&mut self, action: Action) -> bool {
        if action == Action::MuteToggle {
            self.mute_toggle();
            return true;
        }
        if self.in_game_menu.is_some()
            && matches!(
                action,
                Action::ShaderNext
                    | Action::ShaderPrev
                    | Action::PaletteNext
                    | Action::PalettePrev
                    | Action::ColourCorrectionToggle
            )
        {
            return true;
        }
        if let Action::ShaderNext | Action::ShaderPrev = action {
            self.step_shader(action == Action::ShaderNext);
            return true;
        }
        if let Action::PaletteNext | Action::PalettePrev = action {
            if self.palette_live && matches!(self.phase, Phase::Playing { .. }) {
                let to = match action {
                    Action::PalettePrev => self.state.gb_colors().prev(),
                    _ => self.state.gb_colors().next(),
                };
                self.state.set_gb_colors(to);
                self.palette_pending = Some(to);
                self.persist();
                self.hud.toast(Toast::Palette(to), self.now());
            }
            return true;
        }
        if action == Action::ColourCorrectionToggle && self.playing_platform().is_console() {
            // A home console has no colour correction: the same shortcut switches its picture
            // between the whole screen and a true 4:3 picture with bars at the sides.
            if !matches!(self.phase, Phase::Inserting { .. } | Phase::Playing { .. }) {
                return true;
            }
            let override_active = self.seated_cart().is_some_and(|cart| self.game_screens.get(cart).framing.is_some());
            let fill = if override_active && !self.kid_locked() {
                self.change_game_screen(QuickRow::GameFraming, true);
                self.ps1_fill()
            } else {
                let fill = self.state.toggle_console_fill(self.playing_platform());
                self.persist();
                fill
            };
            let said = match fill {
                true => Toast::PictureFill,
                false => Toast::PictureFit,
            };
            self.hud.toast(said, self.now());
            return true;
        }
        if action == Action::ColourCorrectionToggle {
            let row = match self.playing_platform() {
                Platform::Gba | Platform::Gbav => QuickRow::GbaColourCorrection,
                #[cfg(feature = "nds")]
                Platform::Nds => QuickRow::GbaColourCorrection,
                Platform::Gb => QuickRow::GbColourCorrection,
                Platform::Gbc => QuickRow::GbcColourCorrection,
                Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => QuickRow::GbaColourCorrection,
            };
            self.change_setting(row, true);
            let said = match self.colour_correction() {
                true => Toast::ColourOn,
                false => Toast::ColourOff,
            };
            self.hud.toast(said, self.now());
            return true;
        }
        if let Action::BrightnessUp | Action::BrightnessDown = action {
            self.step_brightness(action == Action::BrightnessUp);
            let now = self.now();
            let muted = self.muted();
            self.hud
                .show(HudKind::Brightness, self.brightness_level(), muted, now);
            return true;
        }
        let s = &self.state;
        let (kind, value) = match action {
            Action::BlueLightUp => (HudKind::BlueLight, up(s.blue_light, 1, BLUE_LIGHT_MAX)),
            Action::BlueLightDown => (HudKind::BlueLight, s.blue_light.saturating_sub(1)),
            Action::VolumeUp => (HudKind::Volume, up(self.level(), VOLUME_STEP, VOLUME_MAX)),
            Action::VolumeDown => (HudKind::Volume, self.level().saturating_sub(VOLUME_STEP)),
            _ => return false,
        };
        if kind == HudKind::Volume {
            self.remember_volume();
        }
        let unmuted = kind == HudKind::Volume && std::mem::take(self.muted_mut());
        let moved = self.set_level(kind, value);
        let (shown, now) = (self.hud_value(kind, value), self.now());
        if kind != HudKind::Volume || !self.plays_in_sight() {
            self.hud.show(kind, shown, self.muted(), now);
        }
        if unmuted && !moved {
            self.persist_soon();
        }
        true
    }

    fn step_brightness(&mut self, brighter: bool) {
        let s = &self.state;
        let dim = match brighter {
            true => s.dim.saturating_sub(1),
            false if s.brightness == 0 => up(s.dim, 1, DIM_MAX),
            false => s.dim,
        };
        if dim != s.dim {
            self.state.dim = dim;
            self.persist_soon();
            return;
        }
        let to = match brighter {
            true => up(s.brightness, 1, BRIGHTNESS_MAX),
            false => s.brightness.saturating_sub(1),
        };
        self.set_level(HudKind::Brightness, to);
    }

    fn set_level(&mut self, kind: HudKind, value: u8) -> bool {
        let level = match kind {
            HudKind::Brightness => &mut self.state.brightness,
            HudKind::BlueLight => &mut self.state.blue_light,
            HudKind::Volume if self.headphones => &mut self.state.volume_hp,
            HudKind::Volume => &mut self.state.volume,
            HudKind::Rewind => return false,
        };
        let moved = *level != value;
        *level = value;
        if let (HudKind::Brightness, Some(power)) = (kind, &mut self.power) {
            power.set_backlight(value + 1);
        }
        if moved {
            self.persist_soon();
        }
        moved
    }

    fn remember_volume(&mut self) {
        if self.vol_before.len() == 2 {
            self.vol_before.remove(0);
        }
        self.vol_before
            .push((self.level(), self.muted(), self.now()));
    }

    fn mute_toggle(&mut self) {
        let now = self.now();
        if let Some((volume, muted, _)) = self
            .vol_before
            .iter()
            .find(|(_, _, at)| now.saturating_sub(*at) <= MUTE_CHORD_MS)
            .copied()
        {
            *self.level_mut() = volume;
            *self.muted_mut() = muted;
        }
        self.vol_before.clear();
        let muted = !self.muted();
        *self.muted_mut() = muted;
        self.hud
            .show(HudKind::Volume, self.output_volume(), muted, now);
        self.persist_soon();
    }

    fn hud_value(&self, kind: HudKind, value: u8) -> u8 {
        match kind {
            HudKind::Volume => self.output_volume(),
            _ => value,
        }
    }

    pub fn show_rewind(&mut self, fill: u8) {
        let now = self.now();
        self.hud.show(HudKind::Rewind, fill, false, now);
    }

    pub fn hide_rewind(&mut self) {
        self.hud.release_rewind();
    }

    pub fn set_ff(&mut self, ff: FfState) {
        self.hud.set_ff(ff);
    }

    pub fn ff_badge(&self) -> Option<Icon> {
        self.hud.badge()
    }

    pub fn blue_light(&self) -> u8 {
        self.state.blue_light
    }

    /// Blue light, saturation and contrast as the screen shows them: a game's profile adds its
    /// own while the game is on it.
    pub fn picture_grade(&self) -> (u8, u8, u8) {
        let own = (self.state.blue_light, self.state.saturation, self.state.contrast);
        let shown = match self.phase {
            Phase::Playing { .. } | Phase::Polaroids { .. } => true,
            // Its screen still goes dark, or already lights up.
            Phase::Ejecting { .. } => self.screen > 0.0,
            _ => self.powering_up(),
        };
        match self.seated_cart().filter(|_| shown) {
            Some(cart) => self.profile_of(cart).grade(own),
            None => own,
        }
    }

    pub fn saturation(&self) -> u8 {
        self.state.saturation
    }

    pub fn contrast(&self) -> u8 {
        self.state.contrast
    }

    pub fn brightness(&self) -> u8 {
        self.state.brightness
    }

    pub fn dim(&self) -> u8 {
        self.state.dim
    }

    pub fn brightness_level(&self) -> u8 {
        DIM_MAX - self.state.dim.min(DIM_MAX) + self.state.brightness
    }

    pub fn volume(&self) -> u8 {
        self.level()
    }

    fn level(&self) -> u8 {
        if self.headphones {
            self.state.volume_hp
        } else {
            self.state.volume
        }
    }

    fn level_mut(&mut self) -> &mut u8 {
        if self.headphones {
            &mut self.state.volume_hp
        } else {
            &mut self.state.volume
        }
    }

    pub fn headphones(&self) -> bool {
        self.headphones
    }

    pub fn muted(&self) -> bool {
        if self.quiet {
            return true;
        }
        if self.headphones {
            self.state.muted_hp
        } else {
            self.state.muted
        }
    }

    fn muted_mut(&mut self) -> &mut bool {
        if self.end_quiet() {
            match self.headphones {
                true => self.state.muted_hp = true,
                false => self.state.muted = true,
            }
        }
        if self.headphones {
            &mut self.state.muted_hp
        } else {
            &mut self.state.muted
        }
    }

    pub fn output_volume(&self) -> u8 {
        if self.muted() {
            0
        } else {
            self.level()
        }
    }

    pub fn hud_icon(&self) -> Icon {
        self.hud.glyph()
    }

    pub fn now(&self) -> Millis {
        self.clock as Millis
    }

    fn flick(&mut self, step: fn(&mut Polaroids)) {
        if let Some(p) = &mut self.polaroids {
            step(p);
        }
    }

    pub fn update(&mut self, dt: f32) {
        match self.phase {
            Phase::Shelf | Phase::QuickMenu { .. } => {}
            _ => self.search.rest(),
        }
        if !matches!(self.phase, Phase::QuickMenu { row: QuickRow::CheckGames }) || self.shutting_down() {
            self.check.close();
        }
        self.clock += dt as f64 * 1000.0;
        self.ds_frame_took(dt);
        self.step_state_work();
        if std::mem::take(&mut self.kid_toast_due) {
            self.hud.toast(Toast::KidUnlocked, self.now());
        }
        self.lock_kid_on_close();
        self.draw_in_new_colors();
        self.take_save_answer();
        if !matches!(self.phase, Phase::QuickMenu { row: QuickRow::KeptCopies }) {
            self.leave_copies();
        }
        self.take_copies();
        self.take_eject_write(false);
        if self.name_pending && self.slot_text().is_none() {
            // Nothing to say on the way here: a game finished later does not bring it back.
            self.name_pending = false;
        } else if self.name_pending && self.shelf_platform.face.is_some() {
            self.name_pending = false;
            self.shelf_named = Some(self.now());
        }
        self.timers();
        self.wall_tick(dt);
        self.poll_retroarch();
        self.poll_link();
        self.poll_ble();
        self.keep_ble_warm();
        self.poll_invites();
        self.poll_search();
        self.check.poll(self.now());
        self.sync_prejoin();
        self.settle_switch();
        self.sync_bottom_backlight();
        let now = self.now();
        let ready = self.core_faces_ready();
        if let Some(picker) = &mut self.core_picker {
            if picker.waiting() && (ready || picker.waited(now) >= FACES_WAIT_MS) {
                picker.start(now);
            }
        }
        if self.core_picker.is_some_and(|p| p.finished(now)) {
            self.core_picker = None;
        }
        if !self.on_shelf() {
            self.shelf_mut().release_hold();
        }
        if let Phase::Unwrap { stem } = &self.phase {
            if self.unwrap_scene.is_none_or(|s| s.done(now)) {
                let stem = stem.clone();
                self.finish_unwrap(&stem);
            }
        }
        let mut touched = false;
        let mut handing = None;
        let at = self.shelf_at;
        let fly = self.fly_rates();
        // Back from PPSSPP, the first pictures of slot each take as long as a whole eject.
        let step = match self.case_in_hand() || matches!(self.phase, Phase::Ejecting { .. }) {
            true => dt.min(CASE_STEP_S),
            false => dt,
        };
        let clicks = self.cart_clicks();
        let list = self.list_shown();
        let next = match &mut self.phase {
            Phase::Shelf => {
                let shelf = &mut self.shelves[at].1;
                shelf.tick(now);
                if list || self.state.reduced_motion {
                    // Settle the cartridges immediately, including behind the list.
                    shelf.select(shelf.index);
                } else {
                    shelf.update(dt);
                }
                None
            }
            Phase::Unwrap { .. } => {
                self.shelves[at].1.update(dt);
                None
            }
            Phase::Inserting {
                cart,
                t,
                core_ready,
                resumed,
                ..
            } => {
                let was = *t;
                *t += match *t < SEATED_AT {
                    true => step * fly.0,
                    false => dt,
                };
                let at = clicks.1 - clicks.0.lead() * fly.0;
                touched = !*resumed && was < at && *t >= at;
                // outside_at stays set while slot steps aside: the session must not load the
                // core for a game another program is about to play.
                if *t >= INSERT_S && !self.relaunching {
                    handing = self.outside_at;
                }
                (*t >= INSERT_S && *core_ready).then(|| Phase::Playing {
                    cart: std::mem::take(cart),
                })
            }
            Phase::Ejecting { t, .. } => {
                if self.screen <= 0.0 {
                    let was = *t;
                    *t += match *t >= 0.0 {
                        true => step * fly.1,
                        false => step,
                    };
                    let at = clicks.3 - clicks.2.lead() * fly.1;
                    touched = was < at && *t >= at;
                }
                (*t >= EJECT_S).then_some(Phase::Shelf)
            }
            _ => None,
        };
        if touched {
            self.sfx = Some(match self.phase {
                Phase::Ejecting { .. } => clicks.2,
                _ => clicks.0,
            });
        }
        if let Some(at) = handing {
            // Seated: another program takes it from here. If it cannot, the core loads a PSP game
            // as usual; no core plays a PC game, which goes back to the shelf.
            let stop = self.shelf().carts.get(at).map(|c| Stop::Game(c.rom.clone()));
            if stop.is_some_and(|stop| !self.may_still_stop(stop)) {
                self.eject();
            } else if !self.hand_over(at) {
                self.outside_at = None;
                match self.seated_platform {
                    Some(Platform::Port) => self.eject(),
                    _ => eprintln!("slot: psp: could not hand the game to PPSSPP, playing on the core"),
                }
            }
        }
        if let Some(phase) = next {
            if matches!(self.phase, Phase::Ejecting { .. }) && self.two_panels && self.ds_seated() {
                self.ds_landed = Some(self.clock);
            }
            self.phase = phase;
            self.refused_from = None;
            if matches!(self.phase, Phase::Shelf) {
                if let Some(seat) = self.invite_return.take() {
                    self.sit(seat);
                }
                self.land_for_kid();
            }
            let seated = match &self.phase {
                Phase::Playing { cart } => Some(cart.clone()),
                _ => None,
            };
            if seated.is_none() {
                self.link_loaded = None;
                self.cheats = None;
            } else if !self.link_active() {
                self.cheats_wanted = self.saved_cheat_codes();
            }
            self.record_cart(seated);
            if let Some(heard) = self.join_later.take() {
                if self.seated().is_some() {
                    self.join_host(heard);
                }
            }
        }
        self.step_screen(dt);
        self.step_footer(dt);
        self.tick_music(dt);
    }

    fn step_screen(&mut self, dt: f32) {
        self.blank_s = match self.blank_panel() {
            Some(_) => self.blank_s + dt,
            None => 0.0,
        };
        let lit = matches!(self.phase, Phase::Playing { .. } | Phase::Polaroids { .. })
            || self.powering_up();
        let step = if lit {
            dt / POWER_ON_S
        } else {
            -dt / POWER_OFF_S
        };
        self.screen = (self.screen + step).clamp(0.0, 1.0);
        let docked = matches!(
            self.phase,
            Phase::Shelf | Phase::Inserting { .. } | Phase::Ejecting { .. }
        );
        let sliding = matches!(
            self.phase,
            Phase::Inserting { .. }
                | Phase::Playing { .. }
                | Phase::Polaroids { .. }
                | Phase::Ejecting { .. }
        );
        let reach = if sliding { dt / POWER_ON_S } else { 1.0 };
        self.lift = match docked {
            true => (self.lift - reach).max(0.0),
            false => (self.lift + reach).min(1.0),
        };
    }

    fn step_footer(&mut self, dt: f32) {
        let shown = match &self.phase {
            Phase::Playing { .. } => self.in_game_menu_shown(),
            Phase::QuickMenu { row } => {
                self.footer = 1.0;
                self.footer_row = Some(*row);
                return;
            }
            Phase::Ejecting { .. } => {
                self.footer = match self.screen > 0.0 {
                    true => (self.footer + dt / POWER_OFF_S).min(1.0),
                    false => 1.0,
                };
                self.footer_row = None;
                return;
            }
            _ => {
                self.footer = 0.0;
                self.footer_row = None;
                return;
            }
        };
        if let Some(row) = shown {
            self.footer_row = Some(row);
        }
        let target = if shown.is_some() { 1.0 } else { 0.0 };
        let step = if self.state.reduced_motion { 1.0 } else { dt / FOOTER_SLIDE_S };
        self.footer = if target > self.footer {
            (self.footer + step).min(target)
        } else {
            (self.footer - step).max(target)
        };
        if self.footer == 0.0 {
            self.footer_row = None;
        }
    }

    fn menu_footer_offset(&self) -> f32 {
        (1.0 - ease(self.footer)) * MOUTH_H
    }

    fn footer_on_carousel_canvas(&self) -> bool {
        !self.framed_panel() || !self.shows_game()
    }

    pub fn screen_footer(&self) -> f32 {
        if matches!(self.phase, Phase::Ejecting { .. })
            && self.screen > 0.0
            && self.footer_on_carousel_canvas()
        {
            MOUTH_H * ease(self.footer)
        } else {
            0.0
        }
    }

    pub fn set_panel(&mut self, panel: (u32, u32)) {
        self.panel = panel;
    }

    /// The panel in pixels, once a window gave its size.
    pub fn panel(&self) -> Option<(u32, u32)> {
        (self.panel != (0, 0)).then_some(self.panel)
    }

    fn legend_y(&self) -> f32 {
        self.canvas().h - MOUTH_H
    }

    pub fn wallpaper_size(&self) -> (u32, u32) {
        let c = Canvas::of(self.panel);
        (c.w as u32, c.h as u32)
    }

    pub fn game_bezel_size(&self) -> (u32, u32) {
        let c = self.canvas();
        match slot_gfx::framed(self.panel) {
            true => (c.w as u32, c.h as u32),
            false => (OUT_W, OUT_H),
        }
    }

    pub fn shows_game(&self) -> bool {
        if matches!(self.phase, Phase::Playing { .. }) && self.in_game_menu_shown().is_some() {
            return false;
        }
        if self.powering_up() {
            return true;
        }
        match &self.phase {
            Phase::Playing { .. } | Phase::Polaroids { .. } => true,
            Phase::Ejecting { .. } => self.overlay_slide() > 0.0,
            Phase::Doze { cart } => cart.is_some(),
            _ => false,
        }
    }

    pub fn canvas(&self) -> Canvas {
        Canvas::of(self.panel)
    }

    pub fn set_sp_strip(&mut self, tex: Option<TexId>) {
        self.sp_strip = tex;
    }

    fn draw_sp_strip(&self, out: &mut Vec<Draw>) {
        let slide = self.overlay_slide();
        let shown = self.shows_game() && self.sp_frame() && self.framed_panel() && slide > 0.0;
        let Some(tex) = self.sp_strip.filter(|_| shown) else {
            return;
        };
        let canvas = self.canvas();
        let drop =
            slot_gfx::lifted_rect(self.panel, slide).1 as f32 * canvas.h / self.panel.1 as f32;
        out.push(Draw::Tex {
            x: 0.0,
            y: drop,
            w: canvas.w,
            h: canvas.h,
            tex,
            alpha: 1.0,
        });
    }

    pub fn overlay_slide(&self) -> f32 {
        match &self.phase {
            Phase::Ejecting { t, .. } => ((-t - (EJECT_HOLD_S - POWER_ON_S)) / POWER_ON_S)
                .clamp(0.0, 1.0)
                .min(self.eject_overlay),
            Phase::Playing { .. } | Phase::Polaroids { .. } | Phase::Doze { cart: Some(_) } => {
                self.lift
            }
            _ => 0.0,
        }
    }

    fn framed_panel(&self) -> bool {
        slot_gfx::framed(self.panel)
    }

    fn draw_powering(&self, out: &mut Vec<Draw>) {
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: self.canvas().w,
            h: self.canvas().h,
            colour: [0.0, 0.0, 0.0, 1.0],
        });
        if self.panel_lit() && self.screen > 0.0 {
            out.push(Draw::Game);
        }
    }

    fn powering_up(&self) -> bool {
        matches!(self.phase, Phase::Inserting { t, resumed: false, .. } if t >= INSERT_S)
    }

    pub fn blank_panel(&self) -> Option<[u8; 3]> {
        let waiting = self.powering_up()
            || (matches!(self.phase, Phase::Playing { .. }) && self.blank_s > 0.0);
        if self.game_ready || !waiting {
            return None;
        }
        let lit = match self.playing_platform() {
            Platform::Gb => [0x9b, 0xa5, 0x82],
            _ => [0xe6, 0xe4, 0xda],
        };
        let k = (self.blank_s / BLANK_WARM_S).min(1.0);
        let level = BLANK_DIM + (1.0 - BLANK_DIM) * (1.0 - (1.0 - k) * (1.0 - k));
        Some(lit.map(|c| (c as f32 * level) as u8))
    }

    fn panel_lit(&self) -> bool {
        self.game_ready || self.blank_panel().is_some()
    }

    pub fn screen_power(&self) -> f32 {
        self.screen
    }

    pub fn set_game_ready(&mut self, ready: bool) {
        self.game_ready = ready;
        if ready {
            self.keep_session_start();
        }
    }

    /// The state the game being opened resumes from, `None` for one that starts afresh.
    pub fn begin_session(&mut self, resume: Option<Vec<u8>>) {
        let ring = match (&self.root, self.seated_cart()) {
            (Some(root), Some(cart)) => {
                Some(StateRing::new(root, cart.platform, self.core, &cart.stem))
            }
            _ => None,
        };
        self.session_start.begin(ring.zip(resume), &self.card_writes);
    }

    /// Once the game has its first picture, which is the one of the moment it resumed at.
    fn keep_session_start(&mut self) {
        let (Some(ring), Some(snapshot)) = (self.session_start.ring(), &self.snapshot) else {
            return;
        };
        if !snapshot.resume_trusted() {
            return self.session_start.drop_it();
        }
        if let Err(e) = self.held_saves.card_in() {
            eprintln!("slot: session start: {e}");
            return self.session_start.drop_it();
        }
        let stamp = self.moment_stamp(ring);
        let thumb = snapshot.thumb().unwrap_or_default();
        self.session_start.keep(thumb, stamp, &self.card_writes);
    }

    pub fn game_ready(&self) -> bool {
        self.game_ready
    }

    pub fn game_visible(&self) -> bool {
        self.panel_lit() && self.screen > 0.0
    }

    pub fn tick_ms(&mut self, now: Millis) {
        self.clock = self.clock.max(now as f64);
        self.timers();
    }

    fn timers(&mut self) {
        self.lid_tick();
        self.step_habits();
        self.step_mystery();
        self.step_first_steps();
        self.step_server();
        let copy = self.on_shelf() && self.seated_cart().is_none() && self.wifi_up()
            && !self.kid_locked() && !self.shutting_down() && !self.card_out && self.panel_lit();
        self.nas_copy.tick(self.root.as_deref(), copy);
        self.achievements_tick();
        self.notes_tick();
        self.status_tick();
        self.collections_tick();
        self.kid_games_tick();
        self.booklet_tick();
        self.phone_tick();
        self.headset_tick();
        self.guide_tick();
        self.below_tick();
        // It goes with the menu, whatever took it away.
        if self.in_game_menu.is_none() && !matches!(self.phase, Phase::QuickMenu { .. }) {
            self.button_sheet = None;
        }
        self.take_art_events();
        self.take_romm_events();
        self.tell_romm_unsaved();
        self.take_ra_sign_in();
        self.romm_tick(self.now());
        self.auto_update_tick();
        self.take_update_events();
        self.take_sync_events();
        self.play_hold();
        self.draw_hold();
        self.repeat_held_dir();
        self.take_shot_list();
        if self.radio_bye.is_some_and(|at| self.now() >= at) {
            self.radio_down();
        }
        if self.shot_writer.take_failures() > 0 {
            self.hud.toast(Toast::ShotFailed, self.now());
        }
        let (now, canvas) = (self.now(), self.canvas());
        if let Some(v) = &mut self.shot_viewer {
            v.tick(now, canvas);
        }
        let offer = self.undo_label();
        if let Some(p) = &mut self.polaroids {
            p.set_undo(offer);
        }
        // A row can leave, or go off, under the cursor: an undo that expires, a link that starts.
        if let Some(row) = self.in_game_menu {
            let pages = [&QuickRow::PLAY[..], &QuickRow::MORE];
            if pages.contains(&row.page()) && self.in_game_skipped().contains(&row) {
                self.in_game_menu = Some(self.first_lit(row));
            }
        }
        if self.doze_expired() {
            self.on_doze_timeout();
        }
        self.settle_loading_mark();
        self.take_pending_save(false);
        self.write_core_save_left();
        if self.session_start.settle(false) {
            self.has_states = !self.album_entries().is_empty();
        }
        self.take_landed_states();
        if self.now() >= self.autosave_at.min(self.resume_at) {
            self.autosave();
        }
        if self.now() >= self.card_check_at {
            self.card_check_at = self.now() + CARD_CHECK_MS;
            self.card_out = self.held_saves.card_out();
            // Without a card, that would be said of the console's own system.
            self.card_read_only =
                !self.card_out && self.power.as_ref().is_some_and(|p| p.card_read_only());
        }
        self.retry_saves();
        self.start_for_bag(self.idle_on_shelf());
        let now = self.now();
        let tv_eligible = self.idle_tv_eligible();
        self.idle_tv.update(now, tv_eligible);
        self.read_unread_again();
        let (all, now) = (self.held_states.all_failing(&self.held_saves), self.now());
        self.failing_names.tick(&all, now);
        let unwritable = self.card_writes.failing() || self.card_read_only || self.card_out;
        // Before the card's own trouble, which stays: it is said once.
        let missing = self.missing_save().is_some() || self.unsaved_outside().is_some();
        if missing {
            let since = *self.missing_since.get_or_insert(self.now());
            if self.now().saturating_sub(since) >= MISSING_MS {
                match self.held_saves.missing() {
                    Some(_) => self.held_saves.let_go_missing(),
                    None => self.outside_saves.let_go(),
                }
                self.missing_since = None;
            }
        } else {
            self.missing_since = None;
        }
        let failing = unwritable || missing;
        if failing != self.hud.alarmed() {
            eprintln!(
                "slot: card: alarm {} (read-only {}, out {})",
                if failing { "on" } else { "off" },
                self.card_read_only,
                self.card_out
            );
            self.log_card(failing);
        }
        self.log_alarm_file(failing);
        self.hud.set_alarm(failing, self.now());
        self.hud.set_alarm_file(self.failing_save().is_some());
        // A repair starts the console again: not the thing to ask for with a save only in memory.
        let repair = self.repair_possible() && !self.kid_locked() && !self.only_in_memory();
        self.hud.set_alarm_toast(
            match (repair, self.charged_to_repair()) {
                _ if missing => Toast::SaveMissing,
                (true, true) => Toast::CardRepair,
                (true, false) => Toast::CardRepairCharge,
                (false, _) => Toast::CardUnwritable,
            },
        );
        if self.now() >= self.battery_at {
            self.battery_at = self.now() + BATTERY_POLL_MS;
            self.battery = self.power.as_ref().and_then(|p| p.battery());
            if let Some(b) = self.battery {
                self.on_battery(b);
            }
        }
        if self.now() >= self.headphones_at {
            self.headphones_at = self.now() + HEADPHONES_POLL_MS;
            let on = self.wears_headphones();
            if on != self.headphones {
                self.headphones = on;
                self.hud.set_headphones(on);
                let now = self.now();
                self.hud
                    .show(HudKind::Volume, self.output_volume(), self.muted(), now);
            }
        }
        if self.now() >= self.charge_at {
            self.charge_at = self.now() + CHARGE_POLL_MS;
            if let (Some(power), Some(b)) = (self.power.as_ref(), self.battery.as_mut()) {
                b.charge = power.charge();
            }
            let state = self.led_state();
            self.set_led(state);
        }
        // Over the game only: the shelf shows the battery in its footer already.
        let low = matches!(self.phase, Phase::Playing { .. })
            && self.in_game_menu.is_none()
            && slot_ui::battery_low(self.battery);
        self.hud.set_low_battery(low);
        if let Some(GameMenu::Linked {
            since,
            opened: false,
            ..
        }) = self.game_menu
        {
            if self.now().saturating_sub(since) >= LINKED_HOLD_MS {
                self.game_menu = None;
            }
        }
        if let Some(GameMenu::Unplug { since, .. }) = self.game_menu {
            if self.now().saturating_sub(since) >= UNPLUG_HOLD_MS {
                self.game_menu = None;
            }
        }
        if let Some(at) = self.link.as_ref().and_then(|s| s.lost_at) {
            if self.now().saturating_sub(at) >= LINK_LOST_MS {
                let lost = match self.link_hardware {
                    LinkKind::Cable => Toast::CableLoose,
                    LinkKind::Wireless => Toast::ConnectionLost,
                };
                let said = match self.save_link_end() {
                    true => lost.with_save_safe(),
                    false => lost,
                };
                self.end_link();
                self.hud.toast(said, self.now());
            }
        }
    }

    pub fn led_state(&self) -> LedState {
        let Some(b) = self.battery else {
            return LedState::Running;
        };
        match b.charge {
            Charge::Charging => LedState::Charging,
            Charge::Full => LedState::Charged,
            _ if b.percent <= BATTERY_LOW => LedState::Low,
            _ => LedState::Running,
        }
    }

    fn set_led(&mut self, state: LedState) {
        if self.shutting_down() && state != LedState::Off {
            return;
        }
        if self.last_led == Some(state) {
            return;
        }
        self.last_led = Some(state);
        if let Some(power) = self.power.as_mut() {
            power.set_led(state);
        }
    }

    fn restock_recents(&mut self) {
        let carts: Vec<Cart> = match self.state.show_recents {
            true => self
                .state
                .recents
                .iter()
                .filter_map(|r| {
                    self.carts()
                        .find(|c| c.platform == r.platform && c.stem == r.stem)
                })
                .cloned()
                .collect(),
            false => Vec::new(),
        };
        self.restock(RECENTS_AT, carts);
        self.mark_hearts();
    }

    fn restock_favorites(&mut self) {
        let favorites = game_set(&self.state.favorites);
        let carts: Vec<Cart> = self
            .carts()
            .filter(|c| favorites.contains(&(c.platform, c.stem.as_str())))
            .cloned()
            .collect();
        let index = self.shelves[FAVORITES_AT].1.index;
        self.restock_in_order(FAVORITES_AT, carts);
        let shelf = &mut self.shelves[FAVORITES_AT].1;
        if self.shelf_at == FAVORITES_AT && !shelf.carts.is_empty() {
            shelf.select(index.min(shelf.carts.len() - 1));
        }
        self.mark_hearts();
    }

    fn restock(&mut self, at: usize, carts: Vec<Cart>) {
        let stocked = &self.shelves[at].1.carts;
        if stocked.len() == carts.len()
            && stocked
                .iter()
                .zip(&carts)
                .all(|(a, b)| a.platform == b.platform && a.stem == b.stem)
        {
            return;
        }
        let old = self.shelves[at].1.restock(carts);
        self.orphaned.extend(old);
        let empty = self.shelves[at].1.carts.is_empty();
        if self.shelf_at == at && empty {
            self.shelf_at = self.fallback_shelf();
        }
    }

    /// What the game is marked as. Finished, which a sync may bring, wins over the rest.
    pub fn mark_of(&self, platform: Platform, stem: &str) -> Mark {
        match self.state.is_finished(platform, stem) {
            true => Mark::Finished,
            false => self.statuses.of(platform, stem).map_or(Mark::None, Mark::Status),
        }
    }

    /// The open list of statuses: what the game has, and the row picked.
    pub fn status_view(&self) -> Option<(Mark, Mark)> {
        self.status_list.as_ref().map(|list| (list.has(), list.picked()))
    }

    fn open_shelf_status(&mut self) {
        self.open_status(self.shelf().carts.get(self.shelf().index).cloned());
        if self.status_list.is_some() {
            self.phase = Phase::QuickMenu { row: QuickRow::Finished };
        }
    }

    fn open_status(&mut self, cart: Option<Cart>) {
        if let Some(cart) = cart {
            let has = self.mark_of(cart.platform, &cart.stem);
            self.status_list = Some(StatusList::open(cart.platform, cart.stem, has));
        }
    }

    fn status_input(&mut self, action: Action) {
        use crate::status_list::Asked;
        let on_shelf = matches!(self.phase, Phase::QuickMenu { .. });
        if action == Action::QuickMenu && !on_shelf {
            return self.tap_in_game_menu(None);
        }
        let asked = match (&mut self.status_list, action) {
            (_, Action::QuickMenu) | (None, _) => Asked::Close,
            (Some(list), _) => list.input(action),
        };
        if asked == Asked::Nothing {
            return;
        }
        let list = self.status_list.take();
        if on_shelf {
            self.phase = Phase::Shelf;
        }
        if let (Asked::Give(mark), Some(list)) = (asked, list) {
            let given = self.give_mark(list.platform, &list.stem, mark);
            let said = if given { mark.toast() } else { Toast::CardUnwritable };
            if on_shelf || !given {
                self.hud.toast(said, self.now());
            }
        }
    }

    /// Marks a game, one mark each; false when the card refused, and it keeps the one it had.
    /// Of the two files, the one that leaves the game Finished is written first: were the power
    /// cut between them, it is still marked.
    fn give_mark(&mut self, platform: Platform, stem: &str, mark: Mark) -> bool {
        let had = self.mark_of(platform, stem);
        if mark == had {
            return true;
        }
        let finished = mark == Mark::Finished;
        // The line stays under a Finished the card has not taken yet.
        if finished && !self.turn_finished(platform, stem) {
            return true;
        }
        if let Some(root) = &self.root {
            let given = (self.held_saves.card_in())
                .and_then(|()| GameStatuses::give(root, platform, stem, mark.status()));
            if let Err(e) = &given {
                eprintln!("slot: status.txt: {e}");
            }
            self.card_writes.wrote("status.txt", &given);
            match given {
                Ok(statuses) => self.statuses = statuses,
                Err(_) if finished => {}
                // A file that does not read gives this game nothing to lose.
                Err(_) if mark == Mark::None && self.statuses.of(platform, stem).is_none() => {}
                Err(_) => return false,
            }
        }
        if had == Mark::Finished {
            self.turn_finished(platform, stem);
        }
        true
    }

    /// Marks a game finished, or takes the mark off; whether the card took it.
    fn turn_finished(&mut self, platform: Platform, stem: &str) -> bool {
        let marked = self.state.toggle_finished(platform, stem);
        self.mark_hearts();
        let kept = self.persist();
        if kept && self.habits.review.enabled() {
            if let Some(root) = &self.root {
                let game = Recent { platform, stem: stem.to_owned() };
                let year = if marked && self.state.clock_set { slot_store::review_year(self.utc_secs()) } else { None };
                let written = slot_store::AnnualReview::write_finish(root, game, year);
                self.card_writes.wrote("year-review.txt", &written);
            }
        }
        kept
    }

    /// The list goes with the game or its menu, whatever took them away.
    fn status_tick(&mut self) {
        let over = match self.phase {
            Phase::Playing { .. } => self.in_game_menu.is_some(),
            Phase::QuickMenu { row } => row == QuickRow::Finished,
            _ => false,
        };
        if !over {
            self.status_list = None;
        }
    }

    fn draw_status_list(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        if let Some(list) = &self.status_list {
            list.draw(self.canvas(), self.quick_menu_faces.as_ref(), self.tick_boxes, ground, out);
        }
    }

    fn toggle_favorite(&mut self) {
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        let (platform, stem) = (cart.platform, cart.stem.clone());
        self.state.toggle_favorite(platform, &stem);
        let shelf_at = self.shelf_at;
        self.restock_favorites();
        self.restock_all_games();
        if self.shelf_at != shelf_at {
            self.shelf_platform = slot_ui::Printed::default();
            self.slot_letter = None;
            self.shelf_named = None;
            self.name_pending = true;
        }
        self.persist();
    }

    fn forget_recent(&mut self) {
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        let (platform, stem) = (cart.platform, cart.stem.clone());
        self.state.forget(platform, &stem);
        let index = self.shelves[RECENTS_AT].1.index;
        self.restock_recents();
        let shelf = &mut self.shelves[RECENTS_AT].1;
        if self.shelf_at == RECENTS_AT && !shelf.carts.is_empty() {
            shelf.select(index.min(shelf.carts.len() - 1));
        } else {
            self.shelf_platform = slot_ui::Printed::default();
            self.slot_letter = None;
            self.shelf_named = None;
            self.name_pending = true;
        }
        self.persist();
    }

    fn record_cart(&mut self, cart: Option<String>) {
        let platform = self.seated_cart().map(|c| c.platform);
        if let (Some(stem), Some(platform)) = (&cart, platform) {
            let first = self.state.recents.first();
            if first.is_none_or(|r| r.platform != platform || r.stem != *stem) {
                let stem = stem.clone();
                self.state.played(platform, &stem);
                self.restock_recents();
                self.persist();
            }
            self.game_started(platform, stem);
            if let Some(root) = &self.root {
                if let Some(cart) = self.seated_cart() {
                    crate::save_backup::whole::played(root, cart);
                }
                self.habits.write(root, &self.state.recents);
            }
            self.arrange_shelves();
        }
        if self.state.cart == cart && self.state.cart_platform == platform {
            return;
        }
        self.state.cart = cart;
        self.state.cart_platform = platform;
        self.persist();
    }

    /// Whether the card has it now.
    fn persist(&self) -> bool {
        let Some(root) = self.root.as_ref().filter(|_| self.server.is_none()) else {
            return false;
        };
        self.state_writer.flush();
        let written =
            self.held_saves.card_in().and_then(|()| write_slot_state(root, &self.state));
        if let Err(e) = &written {
            eprintln!("slot: slot.state: {e}");
        }
        self.card_writes.wrote("slot.state", &written);
        written.is_ok()
    }

    fn persist_soon(&self) {
        if let Some(root) = self.root.as_ref().filter(|_| self.server.is_none()) {
            self.state_writer.save(root, &self.state);
        }
    }

    pub fn flush_state(&self) {
        self.state_writer.flush();
    }

    pub fn on_core_ready(&mut self) {
        let Phase::Inserting {
            cart, core_ready, ..
        } = &mut self.phase
        else {
            return;
        };
        *core_ready = true;
        let cart = cart.clone();
        self.start_ds();
        self.retire_refused_resume(&cart);
    }

    fn retire_refused_resume(&mut self, stem: &str) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if snapshot.resume_trusted() || self.resume_unread {
            return;
        }
        if !self.named_core {
            return;
        }
        self.take_pending_save(true);
        let Some(root) = &self.root else {
            return;
        };
        self.held_saves
            .forget_resume(self.platform, self.core, stem, &self.card_writes);
        let stamp = format_stamp(self.wall_secs());
        match self.held_saves.retire_resume(root, self.platform, self.core, stem, &stamp) {
            Ok(Some(to)) => eprintln!(
                "slot: resume: {} refused this state, moved it to {}",
                self.core.as_str(),
                to.display()
            ),
            Ok(None) => {}
            Err(e) => eprintln!("slot: resume: could not move the refused state aside: {e}"),
        }
    }

    pub fn on_core_failed(&mut self) {
        let caught = self.seat();
        let Phase::Inserting { cart, .. } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        self.refuse_out(cart, caught);
    }

    fn refuse_out(&mut self, cart: String, caught: f32) {
        let t = (1.0 - caught) * EJECT_S;
        self.phase = Phase::Ejecting { cart, t };
        self.refused_from = Some(t);
    }

    pub fn refuse(&mut self) {
        self.refusal = Some(Refusal::started(self.now()));
        self.hud.refuse(self.now());
    }

    pub fn refusal_active(&self, now: Millis) -> bool {
        self.refusal.is_some_and(|r| r.active(now))
    }

    pub fn seat(&self) -> f32 {
        match &self.phase {
            Phase::Shelf => 0.0,
            Phase::Inserting { t, resumed, .. } => {
                if *resumed {
                    1.0
                } else {
                    (t / SEATED_AT).clamp(0.0, 1.0)
                }
            }
            Phase::Ejecting { t, .. } => 1.0 - (t / EJECT_S).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn expects_sound(&self) -> bool {
        matches!(
            self.phase,
            Phase::Inserting { resumed: false, .. } | Phase::Ejecting { .. }
        )
    }

    pub fn set_two_panels(&mut self, on: bool) {
        self.two_panels = on && cfg!(feature = "nds");
    }

    pub fn two_panels(&self) -> bool {
        self.two_panels
    }

    /// Tells every screen what the Accessibility page is set to.
    fn ask_readable(&self) {
        slot_ui::readable::set(slot_ui::readable::Readable {
            large: self.large_text(),
            opaque: self.state.high_contrast,
            still: self.state.reduced_motion,
        });
    }

    pub fn draw(&self, out: &mut Vec<Draw>) {
        self.draw_screen(crate::screen::Screen::Top, out);
    }

    pub fn draw_screen(&self, screen: crate::screen::Screen, out: &mut Vec<Draw>) {
        use crate::screen::Screen;
        self.ask_readable();
        let below = self.menu_on_bottom();
        let single = |out: &mut Vec<Draw>| match self.server_frame() {
            Some((frame, tex)) => self.draw_server(&frame, &tex, out),
            None => self.draw_app(below, out),
        };
        if !self.two_panels {
            if screen == Screen::Top {
                single(out);
            }
            return;
        }
        let ds = self.ds_seated();
        let gaming = matches!(
            self.phase,
            Phase::Inserting { .. } | Phase::Playing { .. } | Phase::Ejecting { .. }
        );
        match (screen, below) {
            (Screen::Top, true) => self.draw_top_under_menu(out),
            (Screen::Bottom, true) => single(out),
            (Screen::Top, false) if self.ds_flying() => self.draw_ds_fling_top(out),
            (Screen::Bottom, false) if self.ds_flying() => self.draw_ds_fling_bottom(out),
            (Screen::Bottom, false) if self.ds_powering_on() => self.draw_ds_power_bottom(out),
            (Screen::Top, false) if ds => single(out),
            (Screen::Top, false) => {
                match gaming && self.game_visible() {
                    true => out.push(Draw::Game),
                    false => self.draw_top_idle(out),
                }
                // The bottom panel is off while it plays: what is said is said here.
                if matches!(self.phase, Phase::Playing { .. }) {
                    self.draw_capture(out);
                    self.draw_said(out);
                }
            }
            (Screen::Bottom, false) if ds => {}
            (Screen::Bottom, false) if self.below_shown() => self.draw_below(out),
            (Screen::Bottom, false) if matches!(self.phase, Phase::Playing { .. }) => {}
            (Screen::Bottom, false) => {
                let from = out.len();
                single(out);
                let mut i = from;
                while i < out.len() {
                    if matches!(out[i], Draw::Game) {
                        out.remove(i);
                    } else {
                        i += 1;
                    }
                }
            }
        }
    }

    /// A CD case is going in or out.
    fn case_in_hand(&self) -> bool {
        self.seated_platform.is_some_and(slot_ui::in_case)
    }

    fn fly_rates(&self) -> (f32, f32) {
        if self.case_in_hand() {
            return (SEATED_AT / slot_ui::CASE_INSERT_S, EJECT_S / slot_ui::CASE_EJECT_S);
        }
        match self.two_panels && self.ds_seated() {
            true => (SEATED_AT / DS_INSERT_FLY_S, EJECT_S / DS_EJECT_FLY_S),
            false => (1.0, 1.0),
        }
    }

    /// The sound of a cart going in and when it is home, then of one coming out and when it lets go.
    fn cart_clicks(&self) -> (Sfx, f32, Sfx, f32) {
        if self.case_in_hand() {
            // With the CD, not with the case that shuts after it.
            let home = slot_ui::CASE_CD_HOME;
            return (Sfx::Insert, SEATED_AT * home, Sfx::Eject, EJECT_S * (1.0 - home));
        }
        #[cfg(feature = "nds")]
        if self.two_panels && self.ds_seated() {
            return (Sfx::DsInsert, SEATED_AT, Sfx::DsEject, DS_PRESS_END * EJECT_S);
        }
        (Sfx::Insert, SEATED_AT, Sfx::Eject, Sfx::Eject.lead())
    }

    fn ds_flying(&self) -> bool {
        self.two_panels
            && self.ds_seated()
            && matches!(self.phase, Phase::Inserting { .. } | Phase::Ejecting { .. })
            && self.screen <= 0.0
            && self.seat() < 1.0
    }

    fn flying_stem(&self) -> Option<&str> {
        match &self.phase {
            Phase::Inserting { cart, .. } | Phase::Ejecting { cart, .. } => Some(cart),
            _ => None,
        }
    }

    fn ds_powering_on(&self) -> bool {
        self.two_panels
            && self.ds_seated()
            && matches!(
                self.phase,
                Phase::Inserting { .. } | Phase::Playing { .. } | Phase::Ejecting { .. }
            )
            && self.seat() >= 1.0
            && self.screen < 1.0
    }

    fn draw_ds_power_bottom(&self, out: &mut Vec<Draw>) {
        self.draw_background(out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
        self.draw_status_footer(out);
        if self.screen > 0.0 && self.panel_lit() {
            out.push(Draw::Game);
        }
    }

    fn ds_inserting(&self) -> bool {
        matches!(self.phase, Phase::Inserting { .. })
    }

    fn draw_ds_fling_top(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        self.draw_background(out);
        slot_ui::draw_slot_back(canvas, self.slot_faces, 1.0, out);
        let seat = self.seat();
        let placed = match self.ds_inserting() {
            true => ds_insert_top(seat),
            false => ds_eject_top(1.0 - seat),
        };
        if let (Some([dy, sx, sy]), Some(stem)) = (placed, self.flying_stem()) {
            if let Some((cart, face)) = self.shelf().find(stem) {
                let [x, y, w, h] = slot_ui::seated_rect(canvas, cart.platform);
                let (w2, h2) = (w * sx, h * sy);
                let foot = y + h + dy;
                self.draw_moving_cart(stem, face, [x + (w - w2) / 2.0, foot - h2, w2, h2], out);
            }
        }
        slot_ui::draw_slot_front(canvas, self.slot_faces, 1.0, out);
        self.draw_status_footer(out);
    }

    fn ds_parted(&self) -> Option<f32> {
        let at = self.ds_landed?;
        let k = ((self.clock - at) / 1000.0) as f32 / DS_PART_S;
        (k < 1.0).then(|| 1.0 - ease(k.max(0.0)))
    }

    fn draw_ds_fling_bottom(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        self.draw_background(out);
        let Some(stem) = self.flying_stem() else {
            return;
        };
        let seat = self.seat();
        let part = match self.ds_inserting() {
            true => ease((seat * DS_INSERT_FLY_S / DS_PART_S).clamp(0.0, 1.0)),
            false => 1.0,
        };
        self.shelf().draw_row_parted(canvas, Some(stem), part, out);
        let placed = match self.ds_inserting() {
            true => ds_insert_bottom(seat),
            false => ds_eject_bottom(1.0 - seat),
        };
        if let Some([lift, sx, sy]) = placed {
            if let Some((cart, face)) = self.shelf().find(stem) {
                let (rest, scale) = self.shelf().selected_at(canvas);
                let (cw, ch) = slot_ui::cart_box(cart.platform);
                let (w, h) = (cw as f32 * scale, ch as f32 * scale);
                let foot = slot_ui::foot_y(canvas, cart.platform);
                let (w2, h2) = (w * sx, h * sy);
                let at = foot - lift * (foot + 8.0);
                self.draw_moving_cart(stem, face, [rest + (w - w2) / 2.0, at - h2, w2, h2], out);
            }
        }
        draw_empty_slot(canvas, self.slot_faces, out);
        self.draw_status_footer(out);
    }

    fn draw_moving_cart(
        &self,
        stem: &str,
        face: Option<TexId>,
        rect: [f32; 4],
        out: &mut Vec<Draw>,
    ) {
        let [x, y, w, h] = rect;
        for tex in self.shelf().behind(stem).into_iter().flatten() {
            out.push(Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha: 1.0,
            });
        }
        match face {
            Some(tex) => out.push(Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha: 1.0,
            }),
            None => {
                let title = self.shelf().find(stem).map(|(cart, _)| slot_ui::label_text(cart));
                let c = slot_ui::label_colour(&title.unwrap_or_else(|| slot_ui::clean_label(stem)));
                let colour = [
                    c[0] as f32 / 255.0,
                    c[1] as f32 / 255.0,
                    c[2] as f32 / 255.0,
                    1.0,
                ];
                out.push(Draw::Rect { x, y, w, h, colour });
            }
        }
    }

    fn draw_status_footer(&self, out: &mut Vec<Draw>) {
        draw_footer(
            self.canvas(),
            self.gauge(),
            self.bolt,
            self.shelf_clock,
            footer_ink(self.light()),
            out,
        );
    }

    fn draw_top_idle(&self, out: &mut Vec<Draw>) {
        self.draw_background(out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
        draw_footer(
            self.canvas(),
            self.gauge(),
            self.bolt,
            self.shelf_clock,
            footer_ink(self.light()),
            out,
        );
    }

    fn sync_bottom_backlight(&mut self) {
        if !self.two_panels {
            return;
        }
        let lit = self.bottom_source() != BottomSource::Black;
        if self.bottom_lit == Some(lit) {
            return;
        }
        self.bottom_lit = Some(lit);
        if let Some(power) = &mut self.power {
            power.set_bottom_backlight(lit);
        }
    }

    pub fn bottom_source(&self) -> BottomSource {
        if !self.two_panels {
            return BottomSource::Black;
        }
        if self.menu_on_bottom() {
            return BottomSource::Compositor;
        }
        if self.ds_seated() && !self.ds_flying() && !self.ds_powering_on() {
            return BottomSource::DsScreen;
        }
        if matches!(self.phase, Phase::Playing { .. }) && !self.ds_seated() && !self.below_shown() {
            return BottomSource::Black;
        }
        BottomSource::Compositor
    }

    fn ds_seated(&self) -> bool {
        #[cfg(feature = "nds")]
        {
            self.seated_cart()
                .is_some_and(|c| c.platform == Platform::Nds)
        }
        #[cfg(not(feature = "nds"))]
        {
            false
        }
    }

    fn menu_on_bottom(&self) -> bool {
        if !self.two_panels {
            return false;
        }
        let menu_phase = matches!(
            self.phase,
            Phase::QuickMenu { .. }
                | Phase::About
                | Phase::Headset { .. }
                | Phase::Networks { .. }
                | Phase::NetworkScan { .. }
                | Phase::NetworkPage { .. }
                | Phase::RommPair
                | Phase::Polaroids { .. }
                | Phase::SetClock { .. }
        );
        let in_game =
            matches!(self.phase, Phase::Playing { .. }) && self.in_game_menu_shown().is_some();
        menu_phase
            || in_game
            || self.game_menu.is_some()
            || self.keyboard.is_some()
            || self.fetch_art.is_some()
            || self.studio.is_some()
            || self.update.is_some()
            || self.repair_prompt
            || self.first_step().is_some()
            || self.mystery_shown()
            || self.kid_prompt.is_some()
            || self.save_question.is_some()
            || self.reset_prompt.is_some()
            || self.forget_prompt
            || self.delete_prompt
            || self.server_frame().is_some()
    }

    pub fn set_box_art(&mut self, faces: Option<BoxArtFaces>) {
        self.box_art = faces;
    }

    pub fn box_art(&self) -> Option<&BoxArtFaces> {
        self.box_art.as_ref()
    }

    pub fn top_previews_game(&self) -> bool {
        !self.ds_seated()
            && matches!(self.phase, Phase::Playing { .. })
            && self.in_game_menu_shown().is_some_and(|r| {
                r == QuickRow::PlayScreen || r.page() == &QuickRow::PLAY_SCREEN[..]
            })
    }

    fn draw_top_under_menu(&self, out: &mut Vec<Draw>) {
        if self.top_previews_game() {
            self.push_game(out);
            return;
        }
        let over_game = matches!(self.phase, Phase::Playing { .. }) && self.game_visible();
        match over_game {
            true => out.push(Draw::Game),
            false => self.draw_background(out),
        }
        #[cfg(feature = "nds")]
        {
            let art = self.box_art.as_ref().filter(|a| {
                self.seated_cart()
                    .is_some_and(|c| c.stem == a.stem && c.platform == a.platform)
            });
            slot_ui::BoxScreen {
                canvas: self.canvas(),
                boxed: art.and_then(|a| a.boxed),
                logo: art.and_then(|a| a.logo),
                over_game,
            }
            .draw(out);
        }
        match self.seated_cart().filter(|_| self.ds_seated()) {
            Some(cart) => self.draw_seated_mouth(&cart.stem, out),
            None => draw_empty_slot(self.canvas(), self.slot_faces, out),
        }
        draw_footer(
            self.canvas(),
            self.gauge(),
            self.bolt,
            self.shelf_clock,
            footer_ink(self.light()),
            out,
        );
    }

    /// The other games as `stem` goes in or comes out. A CD case's lid opens over its neighbour:
    /// they leave it the room, and the shelf's words stay.
    fn draw_row_around(&self, stem: &str, out: &mut Vec<Draw>) {
        let (canvas, seat) = (self.canvas(), self.seat());
        if !self.case_in_hand() {
            return self.shelf().draw_row(canvas, Some(stem), 0.0, seat, 1.0, out);
        }
        let part = slot_ui::case_pose(seat).part;
        self.shelf().draw_row_parted(canvas, Some(stem), part, out);
        self.draw_slot_words(out);
    }

    /// The row's words, over its games; a grid leaves them their room over the slot bar.
    fn draw_slot_words(&self, out: &mut Vec<Draw>) {
        let from = out.len();
        self.draw_words_over_bar(out);
        if !self.grid_shown() {
            slot_ui::words_over_games(self.canvas(), &mut out[from..]);
        }
    }

    /// How many games are finished, or a letter, then the game's title and why it is there.
    fn draw_words_over_bar(&self, out: &mut Vec<Draw>) {
        if !self.grid_shown() {
            slot_ui::draw_slot_title(
                self.canvas(),
                self.shelf_platform,
                self.shelf_platform_h,
                self.slot_name_alpha(),
                out,
            );
        }
        if let Some(reason) = self.shelf_reason {
            let title = self.state.show_titles.then_some((self.shelf_title, self.shelf_title_h));
            let alpha = self.game_words_alpha();
            return slot_ui::draw_title_over_reason(self.canvas(), title, reason, alpha, out);
        }
        if let Some(gauge) = self.shown_trophy_gauge() {
            let canvas = self.canvas();
            slot_ui::draw_title_over_gauge(canvas, self.shelf_title, self.shelf_title_h, self.title_alpha(), out);
            return slot_ui::draw_trophy_gauge(canvas, canvas.w / 2.0, gauge, self.game_words_alpha(), out);
        }
        slot_ui::draw_slot_title(
            self.canvas(),
            self.shelf_title,
            self.shelf_title_h,
            self.title_alpha(),
            out,
        );
    }

    fn draw_app(&self, below: bool, out: &mut Vec<Draw>) {
        let from = out.len();
        self.draw_app_screen(below, out);
        // Some screens say nothing over themselves, but why slot does not stop is said on all.
        let now = self.now();
        if self.hud.said(now) == Some(Toast::OnlyCopy) && !self.hud.drew_toast(&out[from..]) {
            self.hud.draw_message(self.canvas(), now, out);
        }
    }

    fn draw_app_screen(&self, below: bool, out: &mut Vec<Draw>) {
        if let Some(frame) = self
            .idle_tv
            .frame(self.now())
            .filter(|_| !below && self.idle_tv_eligible())
        {
            let frame = if self.state.reduced_motion { 0 } else { frame };
            crate::idle_tv::draw(self.canvas(), frame, out);
            return;
        }
        if self.shutting_down() {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: self.canvas().w,
                h: self.canvas().h,
                colour: [0.0, 0.0, 0.0, 1.0],
            });
            let which = if self.repairing {
                PowerChoice::Repair
            } else if self.restarting {
                PowerChoice::Restart
            } else {
                PowerChoice::PowerOff
            };
            if let Some((tex, w, h)) = self.shutdown_faces.get(which.index()).copied() {
                out.push(Draw::Tex {
                    x: self.canvas().centred(w as f32).floor(),
                    y: ((self.canvas().h as u32 - h) / 2) as f32,
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 1.0,
                });
            }
            return;
        }
        if self.fetch_art.is_some() && !matches!(self.phase, Phase::Doze { .. }) {
            self.draw_fetch_art(out);
            return self.hud.draw(self.canvas(), self.now(), out);
        }
        if self.studio.is_some() && !matches!(self.phase, Phase::Doze { .. }) {
            self.draw_studio(out);
            return self.hud.draw(self.canvas(), self.now(), out);
        }
        if self.update.is_some() {
            return self.draw_update(out);
        }
        if self.repair_prompt {
            return self.draw_prompt(&self.repair_faces, out);
        }
        if let Some(step) = self.first_step() {
            return self.draw_first_step(step, out);
        }
        if self.mystery_shown() {
            return self.draw_mystery_screen(out);
        }
        if self.kid_prompt.is_some() {
            return self.draw_prompt(&self.kid_faces, out);
        }
        if let Some(question) = &self.save_question {
            return self.draw_save_question(question, out);
        }
        if let Some(copies) = self.copies.as_ref().filter(|c| c.shown().is_some()) {
            return self.draw_copies(copies, out);
        }
        if let Some(row) = self.reset_prompt {
            return self.draw_prompt(&self.reset_prompt_faces(row), out);
        }
        if self.asks_to_delete_collection() {
            return self.draw_delete_collection(out);
        }
        if self.forget_prompt {
            return self.draw_prompt(&self.forget_faces, out);
        }
        if self.delete_prompt {
            return match self.shot_viewer {
                Some(_) => {
                    let mut faces = self.delete_shot_faces.clone();
                    if let Some(text) = self.delete_shot_text {
                        for (face, line) in faces.iter_mut().zip(text) {
                            *face = line;
                        }
                    }
                    self.draw_prompt(&faces, out)
                }
                None => self.draw_prompt(&self.delete_faces, out),
            };
        }
        match &self.phase {
            Phase::SetClock {
                picker, from_menu, ..
            } => {
                ClockScreen {
                    picker,
                    faces: self.clock_faces.as_ref(),
                    title: self.clock_title.filter(|_| !from_menu),
                    pointer: self.quick_menu_faces.as_ref().map(|q| q.pointer),
                    ground: self.menu_ground(),
                    canvas: self.canvas(),
                }
                .draw(out);
                draw_empty_slot(self.canvas(), self.slot_faces, out);
                self.draw_clock_legends(picker, *from_menu, out);
                return;
            }
            Phase::QuickMenu { .. } if self.keyboard.is_some() => self.draw_networks(out),
            Phase::QuickMenu { row: QuickRow::Search } if self.search.list_open() => {
                let pointer = self.quick_menu_faces.as_ref().map(|q| q.name_pointer);
                let shake = self.shake_when(true, self.now());
                self.search.draw(self.canvas(), pointer, self.menu_ground(), shake, out);
                if !self.two_panels {
                    slot_ui::draw_corners(
                        self.canvas(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::QuickMenu { row: QuickRow::CheckGames } if self.check.page().is_some() => {
                let pointer = self.quick_menu_faces.as_ref().map(|q| q.name_pointer);
                self.check.draw(self.canvas(), pointer, self.menu_ground(), out);
                if !self.two_panels && self.check.page().is_some_and(|p| p.lists()) {
                    slot_ui::draw_corners(
                        self.canvas(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::QuickMenu { row: QuickRow::GameNotes } if self.notes.is_some() => {
                if let Some(notes) = &self.notes {
                    let pointer = self.quick_menu_faces.as_ref().map(|q| q.name_pointer);
                    notes.draw(self.canvas(), pointer, self.menu_ground(), self.now(), out);
                }
                if !self.two_panels {
                    slot_ui::draw_corners(
                        self.canvas(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::QuickMenu { row } if *row == QuickRow::Finished || self.kid_games.is_some() => {
                match self.collection_list {
                    _ if self.kid_games.is_some() => self.draw_kid_games(self.menu_ground(), out),
                    Some(_) => self.draw_collections(self.menu_ground(), out),
                    None => self.draw_status_list(self.menu_ground(), out),
                }
                if !self.two_panels {
                    slot_ui::draw_corners(
                        self.canvas(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::QuickMenu { row: QuickRow::GameBooklet | QuickRow::GameBox | QuickRow::GamePreview }
                if self.booklet.is_some() =>
            {
                self.draw_booklet(self.menu_ground(), out);
            }
            Phase::QuickMenu { .. } if self.button_sheet.is_some() => {
                self.draw_button_sheet(self.menu_ground(), out);
            }
            Phase::Polaroids { .. }
            | Phase::QuickMenu { row: QuickRow::GameGuide | QuickRow::ShelfDescription }
                if self.guide.is_some() =>
            {
                if let Some((g, _)) = &self.guide {
                    g.draw(self.canvas(), self.gauge(), self.hud_bolt, self.shelf_clock, out);
                }
            }
            Phase::QuickMenu { row } => {
                QuickMenu {
                    row: *row,
                    hidden: &self.hidden_rows(),
                    off: &[],
                    bound: Some(&self.bound_faces()),
                    description: self.description(*row),
                    values: QuickRow::ALL.map(|r| self.quick_value(r)),
                    clock: self.quick_clock_faces,
                    wallpaper: self.quick_wallpaper_faces,
                    networks: self.quick_network_faces,
                    romm: self.quick_romm_faces,
                    sync: self.quick_sync_faces,
                    kid_shelf: self.quick_kid_shelf_faces,
                    nickname: self.quick_nickname_faces,
                    ra: self.quick_ra_faces,
                    boot_screen: self.quick_boot_screen_faces,
                    faces: self.quick_menu_faces.as_ref(),
                    ground: self.menu_ground(),
                    palette: self.quick_palette_faces,
                    gba_bezel: self.quick_bezel_faces[bezel_slot(Platform::Gba)],
                    gb_bezel: self.quick_bezel_faces[bezel_slot(Platform::Gb)],
                    gbc_bezel: self.quick_bezel_faces[bezel_slot(Platform::Gbc)],
                    bezel: None,
                    gba_overlay: self.quick_overlay_faces[overlay_slot(Platform::Gba)],
                    gb_overlay: self.quick_overlay_faces[overlay_slot(Platform::Gb)],
                    gbc_overlay: self.quick_overlay_faces[overlay_slot(Platform::Gbc)],
                    overlay: None,
                    over_game: false,
                    footer_top: self.canvas().h,
                    canvas: self.canvas(),
                }
                .draw_with_accessibility(self.large_text(), self.state.high_contrast, out);
                if !self.two_panels {
                    slot_ui::draw_corners(
                        self.canvas(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
                self.draw_tint_peek(out);
            }
            Phase::Shelf if self.keyboard.is_some() => self.draw_networks(out),
            Phase::Shelf if self.shows_music() => {
                self.draw_background(out);
                self.draw_music(out);
            }
            Phase::Shelf | Phase::Unwrap { .. } => {
                self.draw_background(out);
                if self.header_under_row() {
                    self.draw_header(out);
                }
                match (self.core_picker_shown(), self.selected_stem()) {
                    (Some(picker), Some(stem)) => {
                        let open = ease(picker.openness(self.now()));
                        let dim = 1.0 + (CORE_PICKER_DIM - 1.0) * open;
                        self.shelf().draw_row(
                            self.canvas(),
                            Some(stem),
                            0.0,
                            CORE_PICKER_RECEDE * open,
                            dim,
                            out,
                        );
                        draw_empty_slot(self.canvas(), self.slot_faces, out);
                    }
                    _ => {
                        let list = self.list_shown();
                        if list {
                            self.draw_shelf_list(out);
                        } else if self.grid_shown() {
                            self.draw_grid(out);
                        } else if self.wall_shown() {
                            self.draw_collection_wall(out);
                        } else if self.edit.is_some() {
                            self.draw_picking(out);
                        } else if let Some(part) = self.ds_parted() {
                            self.shelf().draw_row_parted(self.canvas(), None, part, out);
                            draw_empty_slot(self.canvas(), self.slot_faces, out);
                        } else if !self.draw_unwrap(out) {
                            self.shelf().draw(
                                self.canvas(),
                                self.shelf_shake(),
                                self.slot_faces,
                                out,
                            );
                        }
                        if let (Some(_), Some(face)) = (self.empty_shelf(), self.empty_shelf_face) {
                            slot_ui::draw_empty_shelf(self.canvas(), face, out);
                        }
                        if !list {
                            self.draw_slot_words(out);
                        } else if let Some(gauge) = self.shown_trophy_gauge() {
                            let at = slot_ui::list_side_x(self.canvas());
                            slot_ui::draw_trophy_gauge(self.canvas(), at, gauge, 1.0, out);
                        }
                    }
                }
                if !self.header_under_row() {
                    self.draw_header(out);
                }
                if self.edit.is_some() && self.core_picker_shown().is_none() {
                    draw_empty_slot(self.canvas(), self.slot_faces, out);
                    self.draw_picking_legends(out);
                } else {
                    self.draw_shelf_footer(out);
                }
                if let Some(picker) = self.core_picker_shown() {
                    let lift = lift_of(picker.openness(self.now()));
                    // The bar clears its gauge and its clock for the legends, and keeps its slot.
                    slot_ui::draw_slot_front(self.canvas(), self.slot_faces, lift, out);
                }
            }
            Phase::About => {
                slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
                draw_sticker(self.canvas(), self.sticker_face, out);
                self.draw_menu_footer(out);
                return;
            }
            Phase::Headset { .. }
            | Phase::Networks { .. }
            | Phase::NetworkScan { .. }
            | Phase::NetworkPage { .. } => {
                self.draw_networks(out);
                return self.hud.draw(self.canvas(), self.now(), out);
            }
            Phase::RommPair => {
                self.draw_pair(out);
                return self.hud.draw(self.canvas(), self.now(), out);
            }
            Phase::Inserting { .. } if self.powering_up() && self.framed_panel() => {
                self.draw_powering(out)
            }
            Phase::Inserting { cart, .. } if self.powering_up() => {
                self.draw_background(out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Inserting { cart, resumed, .. } => {
                if !resumed {
                    self.draw_background(out);
                    self.draw_row_around(cart, out);
                }
                self.chrome(cart, 0.0, out);
            }
            Phase::Ejecting { .. }
                if self.framed_panel() && (self.shows_game() || self.screen > 0.0) =>
            {
                self.draw_powering(out)
            }
            Phase::Playing { .. } if self.framed_panel() && self.screen < 1.0 => {
                self.draw_powering(out)
            }
            Phase::Ejecting { cart, .. } => {
                self.draw_background(out);
                self.draw_row_around(cart, out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Playing { cart } if self.screen < 1.0 => {
                self.draw_background(out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Playing { .. } if below && !self.ds_seated() => self.draw_background(out),
            Phase::Playing { .. } => self.push_game(out),
            Phase::Polaroids { .. } if self.shot_viewer.is_some() => {
                if let Some(v) = &self.shot_viewer {
                    v.draw(
                        self.canvas(),
                        self.message_plate(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::Polaroids { .. } => {
                self.push_game(out);
                if let Some(p) = &self.polaroids {
                    p.draw_photo(self.canvas(), out);
                    self.draw_sp_strip(out);
                    p.draw_chrome_under(
                        self.canvas(),
                        self.message_plate(),
                        self.gauge(),
                        self.hud_bolt,
                        self.shelf_clock,
                        out,
                    );
                }
            }
            Phase::Doze { .. } => {
                out.push(Draw::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: self.canvas().w,
                    h: self.canvas().h,
                    colour: [0.0, 0.0, 0.0, 1.0],
                });
                self.draw_sp_strip(out);
                return;
            }
        }
        if !matches!(self.phase, Phase::Polaroids { .. }) {
            self.draw_sp_strip(out);
        }
        self.draw_capture(out);
        self.draw_stylus(out);
        let cheat_list = matches!(self.phase, Phase::Playing { .. })
            && self.screen >= 1.0
            && self.in_game_menu_shown().is_some()
            && self.cheats.is_some();
        let sheet_open = matches!(self.phase, Phase::Playing { .. })
            && self.screen >= 1.0
            && self.in_game_menu_shown().is_some()
            && !self.ach.sheet_faces.lines.is_empty();
        let over_menu = matches!(self.phase, Phase::Playing { .. })
            && self.screen >= 1.0
            && self.in_game_menu_shown().is_some();
        if let (Some(notes), true) = (&self.notes, over_menu) {
            match (&self.keyboard, &self.keyboard_tex) {
                (Some((kb, _)), Some(tex)) => slot_ui::draw_keyboard(self.canvas(), None, tex, kb, out),
                _ => {
                    let pointer = self.quick_menu_faces.as_ref().map(|f| f.pointer);
                    notes.draw(self.canvas(), pointer, None, self.now(), out);
                }
            }
        } else if self.status_list.is_some() && over_menu {
            self.draw_status_list(None, out);
        } else if self.button_sheet.is_some() && over_menu {
            self.draw_button_sheet(None, out);
        } else if self.booklet.is_some() && over_menu {
            self.draw_booklet(None, out);
        } else if self.phone_page_shown() && over_menu {
            self.draw_pair_screen(None, out);
        } else if let (Some(list), true) = (&self.cheats, cheat_list) {
            slot_ui::NetworkList {
                lines: &self.cheat_faces,
                icons: None,
                selected: list.selected,
                message: None,
                pointer: self.quick_menu_faces.as_ref().map(|f| f.pointer),
                ground: None,
                canvas: self.canvas(),
            }
            .draw_with_scrolling_label(out, self.now().saturating_sub(list.focused_since));
        } else if let (Some(view), true) = (self.ach.sheet(), sheet_open) {
            let faces = &self.ach.sheet_faces;
            slot_ui::AchievementSheet {
                header: faces.header,
                lines: &faces.lines,
                marks: faces.marks,
                selected: view.selected,
                description: faces.description,
                pointer: self.quick_menu_faces.as_ref().map(|f| f.pointer),
                ground: None,
                over_game: false,
                canvas: self.canvas(),
            }
            .draw_at(out, self.now().saturating_sub(view.focused_since));
        } else if let (Some(row), Phase::Playing { .. }, true) =
            (self.in_game_menu_shown(), &self.phase, self.screen >= 1.0)
        {
            let hidden = self.in_game_hidden();
            let mut hollow = self.hollow_faces.clone();
            let off = self.in_game_off();
            hollow.retain(|(r, _)| off.contains(r));
            let bound = self.bound_faces();
            QuickMenu {
                row,
                bound: Some(&bound),
                description: self.description(row),
                hidden: &hidden,
                off: &hollow,
                values: QuickRow::ALL.map(|r| self.quick_value(r)),
                clock: None,
                wallpaper: None,
                networks: None,
                romm: [None; 4],
                sync: [None; 3],
                kid_shelf: None,
                nickname: None,
                ra: None,
                boot_screen: None,
                faces: self.quick_menu_faces.as_ref(),
                ground: None,
                palette: self.quick_palette_faces,
                gba_bezel: None,
                gb_bezel: None,
                gbc_bezel: None,
                bezel: self.quick_bezel_faces[bezel_slot(self.playing_platform())],
                gba_overlay: None,
                gb_overlay: None,
                gbc_overlay: None,
                overlay: self.quick_overlay_faces[overlay_slot(self.playing_platform())],
                over_game: true,
                footer_top: self.canvas().h - MOUTH_H + self.menu_footer_offset(),
                canvas: self.canvas(),
            }
            .draw_with_accessibility(self.large_text(), self.state.high_contrast, out);
            if row.page() != QuickRow::PLAY_SCREEN && !self.two_panels {
                slot_ui::draw_corners(
                    self.canvas(),
                    self.gauge(),
                    self.hud_bolt,
                    self.shelf_clock,
                    out,
                );
            }
        }
        self.draw_menu_footer(out);
        self.draw_close_footer(out);
        if let Some(picker) = self.core_picker_shown() {
            self.draw_core_picker(&picker, out);
        }
        match self.game_menu {
            Some(_) if self.keyboard.is_some() => self.draw_networks(out),
            Some(menu) => self.draw_game_menu(menu, out),
            None => {}
        }
        self.draw_said(out);
    }

    /// The screenshot asked for: of what is drawn so far, so before anything is said over it.
    fn draw_capture(&self, out: &mut Vec<Draw>) {
        if self.shot_wanted && matches!(self.phase, Phase::Playing { .. }) && self.game_visible() {
            out.push(Draw::Capture);
        }
    }

    /// What is said over everything else: an invitation, an achievement, a message, the alarm.
    fn draw_said(&self, out: &mut Vec<Draw>) {
        if let (Some(card), Some(faces)) = (&self.invite, self.invite_faces) {
            let kind = card.heard.advert.kind;
            let faces = InviteFaces {
                art: self.link_sprites.map(|s| match kind {
                    LinkKind::Cable => (s.plug_join, kind),
                    LinkKind::Wireless => (s.adapter, kind),
                }),
                ..faces
            };
            let canvas = self.canvas();
            crate::invite_card::draw_invite_card(out, &faces, (canvas.w as u32, canvas.h as u32));
        }
        if let Some((face, shown)) = self.ach.popup_shown(self.now()) {
            let shown = slot_ui::readable::progress(shown);
            slot_ui::draw_unlock_popup(self.canvas(), Some(face), shown, self.on_shelf(), out);
        }
        self.hud.draw(self.canvas(), self.now(), out);
    }

    pub fn screen_shake(&self) -> f32 {
        self.shake_at(self.now())
    }

    pub fn shake_at(&self, now: Millis) -> f32 {
        self.shake_when(matches!(self.phase, Phase::Playing { .. }), now)
    }

    pub fn shelf_shake(&self) -> f32 {
        self.shake_when(self.on_shelf() && self.core_picker.is_none(), self.now())
    }

    fn shake_when(&self, mine: bool, now: Millis) -> f32 {
        if !mine {
            return 0.0;
        }
        self.refusal.map_or(0.0, |r| r.offset(now))
    }

    fn push_game(&self, out: &mut Vec<Draw>) {
        if self.game_visible() {
            out.push(Draw::Game);
        }
    }

    pub fn placeholder_bezel(&self) -> Option<[f32; 4]> {
        self.table_panel().then_some(PLACEHOLDER_BEZEL)
    }

    fn table_panel(&self) -> bool {
        let c = self.canvas();
        (c.w as u32, c.h as u32) != (OUT_W, OUT_H) && !slot_gfx::framed(self.panel)
    }

    fn draw_menu_footer(&self, out: &mut Vec<Draw>) {
        // The guide has the whole screen, with its own keys at the bottom.
        if self.guide.is_some() && self.guide_on_shelf() {
            return;
        }
        // An open keyboard has the strip, with its own legends.
        if let Some((kb, _)) = &self.keyboard {
            if let (Phase::Playing { cart }, Some(tex)) = (&self.phase, &self.keyboard_tex) {
                if kb.help() {
                    return self.draw_help_bar(out);
                }
                self.draw_seated_mouth(cart, out);
                slot_ui::draw_keyboard_legends(self.canvas(), tex, out);
            }
            return;
        }
        if self.booklet.as_ref().is_some_and(|(b, ..)| b.help()) {
            return self.draw_help_bar(out);
        }
        let carousel = matches!(self.phase, Phase::QuickMenu { .. } | Phase::About);
        let dy = if carousel {
            0.0
        } else {
            self.menu_footer_offset()
        };
        let start = out.len();
        let row = match &self.phase {
            Phase::Playing { cart } if self.footer > 0.0 => {
                self.draw_seated_mouth(cart, out);
                self.draw_buttons_legend(out);
                self.in_game_menu_shown().or(self.footer_row)
            }
            Phase::QuickMenu { row } => {
                draw_empty_slot(self.canvas(), self.slot_faces, out);
                self.draw_buttons_legend(out);
                Some(*row)
            }
            Phase::About => {
                draw_empty_slot(self.canvas(), self.slot_faces, out);
                self.draw_about_legend(out);
                return;
            }
            _ => return,
        };
        shift_down(&mut out[start..], dy);
        if let Some(row) = row {
            self.draw_menu_legends(row, self.legend_y() + dy, out);
        }
    }

    /// Too wide for the bar beside another: over it, above the button on its right.
    fn draw_buttons_legend(&self, out: &mut Vec<Draw>) {
        let Some(legend) = self.buttons_legend else {
            return;
        };
        if self.button_sheet.is_none() && self.offers_button_sheet() {
            self.draw_legend_over_the_bar(legend, out);
        }
    }

    pub(crate) fn draw_legend_over_the_bar(&self, legend: (TexId, u32), out: &mut Vec<Draw>) {
        let y = self.canvas().h - MOUTH_H - BUTTONS_LEGEND_UP - slot_ui::LEGEND_INK_MID;
        self.draw_side_legend(legend, true, y, out);
    }

    fn draw_close_footer(&self, out: &mut Vec<Draw>) {
        let (cart, offset) = match &self.phase {
            Phase::Ejecting { cart, .. } => (cart, self.menu_footer_offset()),
            // A CD case takes its time: the shelf's footer stays as it goes in.
            Phase::Inserting { cart, resumed: false, .. } if self.case_in_hand() => (cart, 0.0),
            _ => return,
        };
        if !self.footer_on_carousel_canvas() {
            return;
        }
        let start = out.len();
        if self.framed_panel() && self.screen > 0.0 {
            self.draw_seated_mouth(cart, out);
        }
        draw_footer(
            self.canvas(),
            self.gauge(),
            self.bolt,
            self.shelf_clock,
            footer_ink(self.light()),
            out,
        );
        if self.wifi_up() {
            slot_ui::draw_wifi_icon(self.canvas(), self.gauge(), self.wifi_face(), out);
        }
        self.draw_kid_icon(out);
        shift_down(&mut out[start..], offset);
    }

    fn draw_seated_mouth(&self, stem: &str, out: &mut Vec<Draw>) {
        let Some((cart, face)) = self.shelf().find(stem) else {
            return;
        };
        let (rest, scale) = self.shelf().selected_at(self.canvas());
        SlotChrome {
            cart,
            face,
            rest,
            scale,
            seat: 1.0,
            alert: None,
            dim: 0.0,
            screen: 0.0,
            game: false,
            over: true,
            behind: self.shelf().behind(stem),
            slot: self.slot_faces,
            canvas: self.canvas(),
        }
        .draw_mouth(self.shelf().mould_of(stem), out);
    }

    /// The bar under a question or a message over the whole screen: the game seated in its slot
    /// stays there.
    fn draw_prompt_bar(&self, out: &mut Vec<Draw>) {
        match self.seated_cart() {
            Some(cart) => self.draw_seated_mouth(&cart.stem, out),
            None => draw_empty_slot(self.canvas(), self.slot_faces, out),
        }
    }

    /// The bar under a page of help, and the way out of it.
    fn draw_help_bar(&self, out: &mut Vec<Draw>) {
        self.draw_prompt_bar(out);
        if let Some(faces) = &self.quick_menu_faces {
            let [back, ..] = if self.light() { faces.legend_light } else { faces.legend };
            self.draw_side_legend(back, false, self.legend_y(), out);
        }
    }

    /// The lines of a question or of a message over the whole screen, and the bar under them: on
    /// black, or in the pixel style in the messages' frame over the menus' ground.
    fn draw_question(&self, lines: &[(TexId, u32, u32)], out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        let gaps = REPAIR_GAP * lines.len().saturating_sub(1) as u32;
        let total = lines.iter().map(|l| l.2).sum::<u32>() + gaps;
        let widest = lines.iter().map(|l| l.1).max().unwrap_or(0);
        let widest = widest.saturating_sub(2 * slot_ui::MENU_PAD) as f32;
        let room_w = canvas.w - 2.0 * (slot_ui::FRAME_MARGIN + slot_ui::FRAME_SIDE);
        let room_h = canvas.h - MOUTH_H - 2.0 * (slot_ui::FRAME_MARGIN + slot_ui::FRAME_PAD);
        // All the lines alike: the first one stays the largest.
        let s = slot_ui::readable::scale(widest, total as f32, room_w, room_h);
        let total = total as f32 * s;
        let mut y = {
            slot_ui::draw_menu_ground(canvas, self.menu_ground(), out);
            slot_ui::draw_middle_frame(canvas, widest * s, total, out)
        };
        for &(tex, w, h) in lines {
            let (w, h) = (w as f32 * s, h as f32 * s);
            out.push(Draw::Tex { x: canvas.centred(w).floor(), y: y.floor(), w, h, tex, alpha: 1.0 });
            y += h + REPAIR_GAP as f32 * s;
        }
        self.draw_prompt_bar(out);
    }

    /// A question over the whole screen: its lines, then the legends [`crate::prompt_faces`] ends
    /// it with, on the bar every other screen has.
    fn draw_prompt(&self, faces: &[(TexId, u32, u32)], out: &mut Vec<Draw>) {
        let [lines @ .., no, yes, no_light, yes_light] = faces else {
            return;
        };
        self.draw_question(lines, out);
        let (no, yes) = match self.light() {
            true => (no_light, yes_light),
            false => (no, yes),
        };
        self.draw_side_legend((no.0, no.1), false, self.legend_y(), out);
        self.draw_side_legend((yes.0, yes.1), true, self.legend_y(), out);
    }

    fn draw_save_question(
        &self,
        question: &crate::save_question::SaveQuestion,
        out: &mut Vec<Draw>,
    ) {
        let [title, there, mine, kept, no, yes, no_light, yes_light, game @ ..] =
            &self.save_question_faces[..]
        else {
            return;
        };
        let choices = match question.picked() {
            Pick::InPlace => there,
            Pick::Mine => mine,
        };
        let game = question.words().game.as_ref().and(game.first());
        let lines = [Some(title), game, Some(choices), Some(kept)];
        let mut faces: Vec<_> = lines.into_iter().flatten().copied().collect();
        // The answer is under way: no button does anything.
        if question.working() {
            return self.draw_question(&faces, out);
        }
        faces.extend([no, yes, no_light, yes_light]);
        self.draw_prompt(&faces, out);
    }

    fn draw_copies(&self, copies: &CopiesScreen, out: &mut Vec<Draw>) {
        let [lines @ .., back, give, back_light, give_light] = &self.copies_faces[..] else {
            return;
        };
        self.draw_question(lines, out);
        if copies.working() {
            return;
        }
        let (back, give) = match self.light() {
            true => (back_light, give_light),
            false => (back, give),
        };
        self.draw_side_legend((back.0, back.1), false, self.legend_y(), out);
        if copies.on_copy() {
            self.draw_side_legend((give.0, give.1), true, self.legend_y(), out);
        }
    }

    fn draw_about_legend(&self, out: &mut Vec<Draw>) {
        let Some(faces) = &self.quick_menu_faces else {
            return;
        };
        let [back, _, _, _, restart, ..] = match self.light() {
            true => faces.legend_light,
            false => faces.legend,
        };
        self.draw_side_legend(back, false, self.legend_y(), out);
        self.draw_side_legend(restart, true, self.legend_y(), out);
    }

    fn draw_menu_legends(&self, row: QuickRow, y: f32, out: &mut Vec<Draw>) {
        if self.capturing() {
            if let Some(legend) = self.capture_legend {
                self.draw_side_legend(legend[self.light() as usize], false, y, out);
            }
            return;
        }
        let Some(faces) = &self.quick_menu_faces else {
            return;
        };
        let [back, change, open, resume, _, set, clear, reset] = match self.light() {
            true => faces.legend_light,
            false => faces.legend,
        };
        if self.button_sheet.is_some() {
            self.draw_side_legend(back, false, y, out);
            if let (Some(clock), 2..) = (self.clock_legends, self.button_pages()) {
                self.draw_side_legend(clock[self.light() as usize][2], true, y, out);
            }
            return;
        }
        if QuickRow::LANGUAGE_SETUP.contains(&row) {
            self.draw_side_legend(open, true, y, out);
            return;
        }
        if row == QuickRow::ShelfFinish {
            self.draw_side_legend(back, false, y, out);
            return;
        }
        if row.binds() {
            // The short way out whether Reset is there or not: the word stays put when it comes.
            let back = self.picking_faces.map_or(back, |f| f[self.light() as usize][0]);
            let left = match self.page_is_default(row) {
                true => &[back][..],
                false => &[back, reset],
            };
            self.draw_legend_sides(left, &[clear, set], y, 1.0, out);
            return;
        }
        if row == QuickRow::Search && self.search.list_open() {
            if let Some([back, show]) = self.search.legends(self.light()) {
                self.draw_side_legend(back, false, y, out);
                self.draw_side_legend(show, true, y, out);
            }
            return;
        }
        if row == QuickRow::CheckGames && self.check.page().is_some() {
            if let Some([back, details]) = self.check.legends(self.light()) {
                self.draw_side_legend(back, false, y, out);
                if !self.check.legend_words()[1].is_empty() {
                    self.draw_side_legend(details, true, y, out);
                }
            }
            return;
        }
        if row == QuickRow::Cheats && self.cheats.is_some() {
            self.draw_side_legend(back, false, y, out);
            self.draw_side_legend(change, true, y, out);
            return;
        }
        if let (
            QuickRow::Booklet | QuickRow::GameBooklet | QuickRow::GameBox | QuickRow::GamePreview,
            Some((b, ..)),
        ) = (row, &self.booklet)
        {
            return b.draw_legends(self.canvas(), self.light(), y, out);
        }
        if let (QuickRow::Notes | QuickRow::GameNotes, Some(notes)) = (row, &self.notes) {
            self.draw_side_legend(back, false, y, out);
            let write = match (notes.selected(), self.clock_legends) {
                (1.., Some(clock)) => clock[self.light() as usize][3],
                _ => open,
            };
            if notes.opens() {
                self.draw_side_legend(write, true, y, out);
            }
            return;
        }
        if row == QuickRow::KidGames && self.kid_games.is_some() {
            return self.draw_kid_games_legends(back, y, out);
        }
        if row == QuickRow::Finished && self.collection_list.is_some() {
            return self.draw_collection_legends(back, y, out);
        }
        if row == QuickRow::Finished && self.status_list.is_some() {
            self.draw_side_legend(back, false, y, out);
            if let Some(clock) = self.clock_legends {
                self.draw_side_legend(clock[self.light() as usize][0], true, y, out);
            }
            return;
        }
        if row == QuickRow::Achievements && self.ach.sheet().is_some() {
            self.draw_side_legend(back, false, y, out);
            return;
        }
        if self.phone_page_shown() {
            return self.draw_phone_legends(back, y, out);
        }
        let left = match row.page() == QuickRow::PLAY {
            true => resume,
            false => back,
        };
        self.draw_side_legend(left, false, y, out);
        let right = match (row.acts(), self.clock_legends) {
            (true, Some(clock)) => clock[self.light() as usize][0],
            _ if row.opens() => open,
            _ => change,
        };
        self.draw_side_legend(right, true, y, out);
    }

    fn draw_clock_legends(&self, picker: &ClockPicker, from_menu: bool, out: &mut Vec<Draw>) {
        let (Some(faces), Some(clock)) = (&self.quick_menu_faces, self.clock_legends) else {
            return;
        };
        let [back, change, open, ..] = match self.light() {
            true => faces.legend_light,
            false => faces.legend,
        };
        let [ok, turn, page, edit, finish] = clock[self.light() as usize];
        let back = if from_menu { back } else { finish };
        let right = match (picker.highlighted(), picker.editing(), picker.row()) {
            (Some(_), _, _) => &[page, ok][..],
            (None, true, _) => &[turn, ok],
            (None, false, ClockRow::Date | ClockRow::Time) => &[edit],
            (None, false, ClockRow::Zone) => &[open],
            (None, false, ClockRow::Clock | ClockRow::NetworkTime) => &[change],
        };
        self.draw_legend_sides(&[back], right, self.legend_y(), 1.0, out);
    }

    /// The legends on each side of the slot, left to right, all as opaque as one another.
    fn draw_legend_sides(
        &self,
        left: &[(TexId, u32)],
        right: &[(TexId, u32)],
        y: f32,
        alpha: f32,
        out: &mut Vec<Draw>,
    ) {
        for (side, legends) in [(false, left), (true, right)] {
            let legends: Vec<_> = legends.iter().map(|l| (*l, alpha)).collect();
            slot_ui::draw_bar_legends(self.canvas(), self.light(), &legends, side, y, out);
        }
    }

    fn draw_picking(&self, out: &mut Vec<Draw>) {
        let Some(edit) = &self.edit else {
            return;
        };
        let canvas = self.canvas();
        let now = self.now();
        let shelf = self.shelf();
        let turn = |i: usize| {
            let c = &shelf.carts[i];
            match edit.is_checked(c.platform, &c.stem) {
                true => crate::editing::soft_jiggle(now, (i % 2) as f32 * 0.45),
                false => 0.0,
            }
        };
        let shift = |i: usize| {
            let cart = &shelf.carts[i];
            if self.moving() && i == shelf.index {
                return self.in_hand();
            }
            let scale = if self.editing_visibility && crate::patch::shelf::hidden(&self.visibility, cart) {
                0.86
            } else {
                1.0
            };
            (0.0, 0.0, scale)
        };
        shelf.draw_row_turned(canvas, None, 1.0, &turn, &shift, out);
    }

    fn draw_picking_legends(&self, out: &mut Vec<Draw>) {
        use crate::editing::Edit;
        if self.moving() {
            return self.draw_moving_legends(out);
        }
        let (Some(edit), Some(faces)) = (&self.edit, self.picking_faces) else {
            return;
        };
        let ink = self.light() as usize;
        let [leave, tick, untick, visibility, hide, show, _] = faces[ink];
        let Edit::Selecting { checked, .. } = edit else {
            return;
        };
        let shelf = self.shelf();
        let front_checked =
            shelf.carts.get(shelf.index).is_some_and(|c| edit.is_checked(c.platform, &c.stem));
        let dim_unless = |enabled| if enabled { 1.0 } else { PICK_DIM_ALPHA };
        // Nothing to check on a card with no game.
        let check = (if front_checked { untick } else { tick }, dim_unless(!shelf.carts.is_empty()));
        let side = |legends: &[_], right, out: &mut Vec<Draw>| {
            slot_ui::draw_bar_legends(self.canvas(), self.light(), legends, right, self.legend_y(), out);
        };
        if self.editing_visibility {
            let hidden = |game: &Recent| self.visibility.game_hidden(game.platform, &game.stem);
            let (to_show, to_hide) =
                (checked.iter().any(hidden), checked.iter().any(|game| !hidden(game)));
            // Both keys always work, and the bar has room for one: Hide, unless there is nothing
            // checked but hidden games to show again.
            let act = if to_show && !to_hide { show } else { hide };
            side(&[(leave, 1.0), check], false, out);
            side(&[(act, dim_unless(to_hide || to_show))], true, out);
            // Start hides the shelf, not the games on it: its legend, too wide for the bar beside
            // another, stands over the shelf. Where no shelf can be hidden, Show has the place
            // when Hide has the bar. A collection has its name there, and says Hide alone with a
            // hidden game and a shown one both checked: a choice, the rule of the consoles'
            // shelves, where Y shows the games again without a legend too.
            let over = match self.active_visibility_shelf() {
                Some(_) => Some(faces[0][6]),
                None => (to_show && to_hide && !self.on_collection()).then_some(faces[0][5]),
            };
            let now = self.now();
            let said = self.hud.toast_visible(now) || self.hud.visible(now);
            if let Some(legend) = over {
                // On a plate, any wallpaper may be under it. The words said there bring theirs,
                // and have the place to themselves.
                out.push(Draw::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: self.canvas().w,
                    h: slot_ui::PLATE_H,
                    colour: self.hud.plate_under(now),
                });
                let y = slot_ui::PLATE_H / 2.0 - slot_ui::LEGEND_INK_MID;
                if !said {
                    slot_ui::draw_legends(self.canvas(), &[(legend, 1.0)], true, y, out);
                }
            }
            return;
        }
        side(&[(leave, 1.0), check], false, out);
        if !self.kid_locked() {
            side(&[(visibility, 1.0)], true, out);
        }
    }

    pub fn picked_count(&self) -> Option<usize> {
        let crate::editing::Edit::Selecting { checked, .. } = self.edit.as_ref()? else {
            return None;
        };
        Some(checked.len())
    }

    pub fn set_picking_faces(&mut self, faces: [[(TexId, u32); 7]; 2]) {
        self.picking_faces = Some(faces);
    }

    pub fn set_capture_legend(&mut self, legend: [(TexId, u32); 2]) {
        self.capture_legend = Some(legend);
    }

    fn draw_side_legend(&self, face: (TexId, u32), right: bool, y: f32, out: &mut Vec<Draw>) {
        slot_ui::draw_bar_legends(self.canvas(), self.light(), &[(face, 1.0)], right, y, out);
    }

    fn chrome(&self, stem: &str, dim: f32, out: &mut Vec<Draw>) {
        let Some((cart, face)) = self.shelf().find(stem) else {
            return;
        };
        let alpha = self.alert_alpha();
        let (rest, scale) = self.shelf().selected_at(self.canvas());
        SlotChrome {
            cart,
            face,
            rest,
            scale,
            seat: self.seat(),
            alert: self.alert_face.filter(|_| alpha > 0.0).map(|t| (t, alpha)),
            dim,
            screen: self.screen,
            game: self.panel_lit(),
            over: !self.powering_up()
                && !matches!(
                    &self.phase,
                    Phase::Inserting { resumed: true, .. }
                        | Phase::Playing { .. }
                        | Phase::Ejecting { .. }
                ),
            behind: self.shelf().behind(stem),
            slot: self.slot_faces,
            canvas: self.canvas(),
        }
        .draw_as(self.shelf().mould_of(stem), out);
    }

    pub fn alert_visible(&self) -> bool {
        self.alert_alpha() > 0.0
    }

    pub fn alert_alpha(&self) -> f32 {
        let (Some(from), Phase::Ejecting { t, .. }) = (self.refused_from, &self.phase) else {
            return 0.0;
        };
        let span = EJECT_S - from;
        if span <= 0.0 {
            return 0.0;
        }
        let u = ((t - from) / span).clamp(0.0, 1.0);
        ((ALERT_GONE - u) / (ALERT_GONE - ALERT_HOLD)).clamp(0.0, 1.0)
    }

    pub fn set_alert_face(&mut self, face: TexId) {
        self.alert_face = Some(face);
    }

    pub fn set_repair_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.repair_faces = faces;
    }

    pub fn set_delete_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.delete_faces = faces;
    }

    pub fn delete_prompt(&self) -> bool {
        self.delete_prompt
    }

    pub fn set_reset_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.reset_faces = faces;
    }

    pub fn set_shutdown_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.shutdown_faces = faces;
    }

    pub fn set_core_interior_face(&mut self, interior: TexId) {
        self.core_interior_face = Some(interior);
    }

    pub fn set_core_board_faces(&mut self, board: TexId, lid: TexId) {
        self.core_board_face = Some(board);
        self.core_lid_face = Some(lid);
        self.core_faces_for = self.selected_cart().map(|c| (c.platform, c.stem.clone()));
    }

    pub fn set_core_part_faces(
        &mut self,
        sockets: Vec<TexId>,
        chips: Vec<TexId>,
        blank: TexId,
        shadow: TexId,
    ) {
        self.core_socket_faces = sockets;
        self.core_chip_faces = chips;
        self.core_blank_chip_face = Some(blank);
        self.core_chip_shadow_face = Some(shadow);
    }

    pub fn set_core_gb_part_faces(&mut self, sockets: Vec<TexId>, chips: Vec<TexId>, blank: TexId) {
        self.core_gb_socket_faces = sockets;
        self.core_gb_chip_faces = chips;
        self.core_gb_blank_chip_face = Some(blank);
    }

    pub fn set_core_legend_faces(&mut self, dark: Vec<(TexId, u32)>, light: Vec<(TexId, u32)>) {
        self.core_legend_faces = [dark, light];
    }

    pub fn set_link_menu_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.link_menu_faces = faces;
    }

    pub fn set_link_linked_face(&mut self, face: (TexId, u32, u32)) {
        self.link_linked_face = Some(face);
    }

    pub fn set_link_step_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.link_step_faces = faces;
    }

    pub fn set_link_fail_faces(
        &mut self,
        faces: Vec<(TexId, u32, u32)>,
        hints: Vec<Option<(TexId, u32, u32)>>,
    ) {
        self.link_fail_faces = faces;
        self.link_fail_hint_faces = hints;
    }

    pub fn set_link_fail_wireless_faces(&mut self, faces: Vec<Option<(TexId, u32, u32)>>) {
        self.link_fail_wireless_faces = faces;
    }

    pub fn set_link_legend_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.link_legend_faces = faces;
    }

    pub fn set_link_sprites(&mut self, sprites: LinkSprites) {
        self.link_sprites = Some(sprites);
    }

    pub fn set_link_shot(&mut self, tex: Option<TexId>) {
        self.link_shot = tex;
    }

    pub fn set_link_port(&mut self, tex: TexId) {
        if let Some(sprites) = &mut self.link_sprites {
            sprites.port.tex = tex;
        }
    }

    pub fn link_sprites_ready(&self) -> bool {
        self.link_sprites.is_some()
    }

    /// What the pixel style's core names are to be drawn for, when they are not yet.
    pub fn core_names_wanted(&self) -> Option<CoreNamesFor> {
        let picker = self.core_picker_shown()?;
        let seats = self.core_seats();
        let wanted = CoreNamesFor {
            pair: picker.pair(),
            seats,
            zoom: seats.zoom(self.core_board(1.0).0),
            turned: self.shelf().selected_shell().is_some(),
        };
        let made = self.core_names.as_ref().is_some_and(|n| n.made_for == wanted);
        (!made).then_some(wanted)
    }

    pub fn set_core_names(&mut self, names: CoreNames) {
        self.core_names = Some(names);
    }

    fn core_picker_shown(&self) -> Option<CorePicker> {
        self.core_picker.filter(|p| !p.waiting())
    }

    fn draw_lid_shadow(&self, lid: Placed, progress: f32, out: &mut Vec<Draw>) {
        let Some(tex) = self.core_chip_shadow_face else {
            return;
        };
        let lift = lift_of(progress);
        let k = lid.w / lid_at(self.canvas(), 1.0).0.w;
        let (w, h) = (LID_SHADOW_W * k, LID_SHADOW_H * k);
        out.push(Draw::Tex {
            x: lid.x + (lid.w - w) / 2.0,
            y: lid.y + lid.h + LID_SHADOW_DROP * k - h / 2.0,
            w,
            h,
            tex,
            alpha: LID_SHADOW_ALPHA * lift,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_board_chip(
        &self,
        board: Placed,
        seats: Seats,
        pair: [Core; 2],
        sockets: &[TexId],
        chip: Chip,
        faces: &[TexId],
        blank: Option<TexId>,
        names: Option<&CoreNames>,
        lift: f32,
        out: &mut Vec<Draw>,
    ) {
        let zoom = seats.zoom(board);
        // A console with one emulator shows its one socket, between the two.
        let single = pair[0] == pair[1];
        let mid = |u: [f32; 2]| (u[0] + u[1]) / 2.0;
        for (place, core) in pair.into_iter().enumerate() {
            if single && place == 0 {
                continue;
            }
            let Some(tex) = sockets.get(core.index()).copied() else {
                continue;
            };
            let su = match single {
                true => mid(seats.socket_u),
                false => seats.socket_u[place],
            };
            let (x, y) = seats.at(board, su, seats.socket_v);
            out.push(Draw::Tex {
                x: x.round(),
                y: y.round(),
                w: seats.socket_size.0 * zoom,
                h: seats.socket_size.1 * zoom,
                tex,
                alpha: 1.0,
            });
            if let Some(n) = names {
                out.extend(n.over(&n.sockets, core, (x, y), zoom, (0.0, 0.5)));
            }
        }
        let u = match single {
            true => mid(seats.chip_u),
            false => seats.chip_u[0] + (seats.chip_u[1] - seats.chip_u[0]) * chip.across,
        };
        if chip.lift > 0.0 {
            if let Some(tex) = self.core_chip_shadow_face {
                let (du, dv) = seats.shadow_uv;
                let (cx, cy) = seats.at(board, u + du, seats.chip_v + dv);
                let k = zoom * seats.scale;
                let (w, h) = (SHADOW_W as f32 * k, SHADOW_H as f32 * k);
                out.push(Draw::Tex {
                    x: cx - w / 2.0,
                    y: cy - h / 2.0,
                    w,
                    h,
                    tex,
                    alpha: 0.6 * chip.lift * lift,
                });
            }
        }
        let face = match chip.seated {
            Some(core) => faces.get(core.index()).copied(),
            None => blank,
        };
        if let Some(tex) = face {
            let (x, y) = seats.at(board, u, seats.chip_v - HOP_LIFT * chip.lift);
            let body = Placed {
                x: x + chip.shake,
                y,
                w: seats.chip_size.0 * zoom,
                h: seats.chip_size.1 * zoom,
            };
            let at = grown(body, TURN_PAD as f32 * zoom * seats.scale);
            out.push(Draw::Turned {
                x: at.x.round(),
                y: at.y.round(),
                w: at.w,
                h: at.h,
                tex,
                alpha: 1.0,
                turn: chip.tip,
            });
            if let (Some(n), Some(core)) = (names, chip.seated) {
                out.extend(n.over(&n.chips, core, (body.x, y), zoom, (chip.tip, 1.0)));
            }
        }
    }

    fn core_seats(&self) -> Seats {
        let Some(cart) = self.selected_cart() else {
            return seats(None);
        };
        match is_card(cart.platform) {
            true => slot_ui::CARD_SEATS,
            false => slot_ui::console_seats(cart.platform)
                .unwrap_or(seats(self.shelf().selected_shell())),
        }
    }

    /// The open cart's board and its lid, `progress` of the way from the shelf.
    fn core_board(&self, progress: f32) -> (Placed, (Placed, f32)) {
        let (rest, scale) = self.shelf().selected_at(self.canvas());
        let shell = self.shelf().selected_shell();
        // A console cart opens on its own board, a disc or UMD on its console's mainboard, from its outline.
        // So does a DS card: it is not a GBA cart's shape either.
        let boxed = self
            .selected_cart()
            .filter(|c| c.platform.is_console() || is_card(c.platform))
            .map(|c| (c.platform, slot_ui::cart_box(c.platform)));
        let canvas = self.canvas();
        match boxed {
            Some((platform, b)) => {
                let shelf = shelf_cart_boxed(canvas, platform, rest, scale);
                let board = slot_ui::board_opening(canvas, platform, shelf, progress);
                let lid = match is_card(platform) {
                    true => lid_from_boxed(canvas, b, shelf, progress),
                    false => slot_ui::lid_opening(canvas, platform, shelf, progress),
                };
                (board, lid)
            }
            None => {
                let shelf = shelf_cart_shaped(canvas, shell, rest, scale);
                let board = board_from_shaped(canvas, shell, shelf, progress);
                (board, lid_from_shaped(canvas, shell, shelf, progress))
            }
        }
    }

    fn draw_core_picker(&self, picker: &CorePicker, out: &mut Vec<Draw>) {
        let now = self.now();
        let progress = picker.openness(now);
        let lift = lift_of(progress);
        let shell = self.shelf().selected_shell();
        let (board, (lid, turn)) = self.core_board(progress);
        let ready = self.core_faces_ready();

        if ready {
            // Under the board, what it lies in: a cart's back shell, a disc console's housing.
            if let Some(tex) = self.core_interior_face {
                out.push(Draw::Tex {
                    x: board.x,
                    y: board.y,
                    w: board.w,
                    h: board.h,
                    tex,
                    alpha: 1.0,
                });
            }
            if let Some(tex) = self.core_board_face {
                out.push(Draw::Tex {
                    x: board.x,
                    y: board.y,
                    w: board.w,
                    h: board.h,
                    tex,
                    alpha: 1.0,
                });
            }
            let (sockets, chips, blank) = match shell {
                Some(_) => (
                    &self.core_gb_socket_faces,
                    &self.core_gb_chip_faces,
                    self.core_gb_blank_chip_face,
                ),
                None => (
                    &self.core_socket_faces,
                    &self.core_chip_faces,
                    self.core_blank_chip_face,
                ),
            };
            self.draw_board_chip(
                board,
                self.core_seats(),
                picker.pair(),
                sockets,
                picker.chip(now),
                chips,
                blank,
                self.core_names.as_ref(),
                lift,
                out,
            );
        }

        self.draw_lid_shadow(lid, progress, out);

        if ready {
            if let Some(tex) = self.core_lid_face {
                let at = grown(lid, TURN_PAD as f32 * lid.w / CART_W as f32);
                out.push(Draw::Turned {
                    x: at.x,
                    y: at.y,
                    w: at.w,
                    h: at.h,
                    tex,
                    alpha: 1.0,
                    turn,
                });
            }
        } else if let Some((_, Some(tex))) = self
            .selected_stem()
            .and_then(|stem| self.shelf().find(stem))
        {
            out.push(Draw::Turned {
                x: lid.x,
                y: lid.y,
                w: lid.w,
                h: lid.h,
                tex,
                alpha: 1.0,
                turn,
            });
        }

        if let [cancel, act @ ..] = &self.core_legend_faces[self.light() as usize][..] {
            self.draw_legend_sides(&[*cancel], act, self.legend_y(), lift, out);
        }
    }

    fn draw_game_menu(&self, menu: GameMenu, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        if let Some(tex) = self.link_shot {
            out.push(Draw::Tex {
                x: 0.0,
                y: 0.0,
                w: canvas.w,
                h: self.canvas().h,
                tex,
                alpha: 1.0,
            });
        }
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: self.canvas().h,
            colour: [0.0, 0.0, 0.0, slot_ui::readable::veil(LINK_SCRIM[3])],
        });
        if let Some(sprites) = &self.link_sprites {
            let role_w = self.link_menu_faces.iter().map(|f| f.1).max().unwrap_or(0) as f32;
            crate::link_screen::draw_link_art(
                self.canvas(),
                menu,
                self.link_hardware,
                self.now(),
                sprites,
                role_w,
                out,
            );
        }
        let line = match menu {
            GameMenu::Pick(role) => self.link_menu_faces.get(role.index()).copied(),
            GameMenu::Working { step, .. } => self
                .link_step_faces
                .get(step.shown(self.radio.warmed()).index())
                .copied(),
            GameMenu::Linked { .. } => self.link_linked_face,
            GameMenu::Failed { fail, .. } => fail.shown().and_then(|i| {
                let wireless = match self.link_hardware {
                    LinkKind::Wireless => self.link_fail_wireless_faces.get(i).copied().flatten(),
                    LinkKind::Cable => None,
                };
                wireless.or_else(|| self.link_fail_faces.get(i).copied())
            }),
            GameMenu::Unplug { .. } => None,
        };
        if let Some((tex, w, h)) = line {
            out.push(Draw::Tex {
                x: canvas.centred(w as f32).round(),
                y: LINK_TEXT_Y,
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
            let hint = match menu {
                GameMenu::Pick(role) => self.friend_face(role),
                GameMenu::Working { step: LinkStep::RetroArchHost, .. } => self.ra_host_face,
                GameMenu::Failed { fail, .. } => fail
                    .shown()
                    .and_then(|i| self.link_fail_hint_faces.get(i).copied().flatten()),
                _ => None,
            };
            if let Some((hint_tex, hw, hh)) = hint {
                out.push(Draw::Tex {
                    x: canvas.centred(hw as f32).round(),
                    y: LINK_TEXT_Y + h as f32 + REPAIR_GAP as f32,
                    w: hw as f32,
                    h: hh as f32,
                    tex: hint_tex,
                    alpha: 1.0,
                });
            }
        }
        let switchable = self.seated().is_some_and(|stem| self.link_switchable(stem));
        let (left, right): (&[LinkLegend], &[LinkLegend]) = match menu {
            GameMenu::Pick(_) if switchable => (&[LinkLegend::Cancel], &[LinkLegend::Mode]),
            GameMenu::Pick(_) => (&[LinkLegend::Cancel], &[LinkLegend::Link]),
            GameMenu::Working { .. } => (&[LinkLegend::Cancel], &[]),
            GameMenu::Linked { opened: true, .. } => (&[LinkLegend::Back], &[LinkLegend::EndLink]),
            GameMenu::Linked { .. } => (&[], &[]),
            GameMenu::Failed { .. } => (&[], &[LinkLegend::Ok]),
            GameMenu::Unplug { .. } => (&[], &[]),
        };
        let (left, right) = (self.link_faces(left), self.link_faces(right));
        self.draw_legend_sides(&left, &right, self.legend_y(), 1.0, out);
    }

    fn link_faces(&self, keys: &[LinkLegend]) -> Vec<(TexId, u32)> {
        keys.iter()
            .filter_map(|k| self.link_legend_faces.get(k.index()).copied())
            .collect()
    }

    fn auto_link(&self, stem: &str) -> Option<(&Cart, LinkKind)> {
        let cart = self
            .shelf()
            .carts
            .iter()
            .find(|c| c.stem == stem && self.seated_platform.is_none_or(|p| c.platform == p))?;
        let auto = link_kind(&cart.code, &cart.title, slot_store::header_clean(&cart.rom));
        Some((cart, auto))
    }

    /// Whether slot's card is in its slot.
    pub(crate) fn card_is_in(&self) -> bool {
        self.held_saves.card_in().is_ok()
    }

    fn on_shelf(&self) -> bool {
        matches!(self.phase, Phase::Shelf)
    }

    pub fn browsed_rom(&self) -> Option<&std::path::Path> {
        if !self.on_shelf() {
            return None;
        }
        let shelf = self.shelf();
        shelf.carts.get(shelf.index).map(|c| c.rom.as_path())
    }

    /// The player starts the game in front: asks first which save to go on with, when two
    /// consoles played it each on its own.
    fn press_play(&mut self, clean: bool) {
        match self.save_to_ask(clean) {
            Some(question) => {
                self.play_held = None;
                self.shelf_mut().release_hold();
                self.save_question = Some(question);
            }
            None => self.insert(clean),
        }
    }

    fn save_to_ask(&mut self, clean: bool) -> Option<crate::save_question::SaveQuestion> {
        let root = self.root.clone()?;
        if !self.on_shelf()
            || self.kid_locked()
            || crate::save_choice::store::load(&root).is_empty()
            // The notes of another card are not for the games of this one.
            || self.held_saves.card_in().is_err()
        {
            return None;
        }
        // A save the card refused is the one in place: written after the answer, it would undo
        // it. A card that still refuses it could not put the other one back either.
        self.settle_saves();
        if !self.held_saves.is_empty() {
            return None;
        }
        let at = self.shelf().index;
        let cart = self.shelf_mut().carts.get_mut(at).map(|c| {
            c.read_header();
            c.clone()
        })?;
        let choice = crate::save_choice::pending(&root, &cart)?;
        if self.launch_blocked(at).is_some() {
            return None;
        }
        let (zone, clock_24h) = (self.state.zone, self.clock_24h());
        let date = |utc| save_date(utc, zone, clock_24h);
        Some(crate::save_question::SaveQuestion::new(&root, &choice, cart, clean, date))
    }

    /// The kept copies of the game in front, or why there is nothing to show.
    fn open_copies(&mut self) {
        let (Some(root), Some(cart)) = (self.root.clone(), self.selected_cart().cloned()) else {
            return self.refuse();
        };
        // What the card still refuses is newer than all it has, and would be written over it.
        self.settle_saves();
        match self.copies_may_go_back().and_then(|()| CopiesScreen::open(&root, cart)) {
            Ok(screen) => self.copies = Some(screen),
            Err(e) => self.copy_not_given(&e),
        }
    }

    /// Only on the card slot started with, once every save of its games is there.
    fn copies_may_go_back(&self) -> std::io::Result<()> {
        self.held_saves.card_in()?;
        match self.held_saves.is_empty() {
            true => Ok(()),
            false => Err(std::io::Error::other("a save is still to be written")),
        }
    }

    fn copies_input(&mut self, action: Action) {
        let Some(copies) = self.copies.as_mut().filter(|c| !c.working()) else {
            return;
        };
        match action {
            Action::GbaDown(Btn::Up) => copies.step(false),
            Action::GbaDown(Btn::Down) => copies.step(true),
            Action::GbaDown(Btn::B) | Action::QuickMenu => self.copies = None,
            Action::GbaDown(Btn::A) if copies.on_copy() => {
                let allowed = self.copies_may_go_back();
                let (Some(root), Some(copies)) = (&self.root, &mut self.copies) else {
                    return;
                };
                if let Err(e) = allowed.and_then(|()| copies.put_back(root)) {
                    self.copy_not_given(&e);
                }
            }
            _ => {}
        }
    }

    /// The list once it is read, and the shelf once a copy is back in place.
    fn take_copies(&mut self) {
        use crate::copies_screen::Done;
        use crate::save_restore::folders::Why;
        let (zone, clock_24h) = (self.state.zone, self.clock_24h());
        let date = |utc| save_date(utc, zone, clock_24h);
        match self.copies.as_mut().and_then(|c| c.done(date)) {
            None | Some(Done::Listed) => {}
            Some(Done::Empty(why)) => {
                let is_chd = |c: &Cart| c.rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("chd"));
                let said = match why {
                    None => Toast::NoCopies,
                    Some(Why::TooBig) => Toast::SaveTooBig,
                    Some(Why::NotKnown) if self.selected_cart().is_some_and(is_chd) => Toast::SaveOfChd,
                    Some(Why::NotKnown) => Toast::SaveNotKnown,
                };
                self.copies = None;
                self.hud.toast(said, self.now());
            }
            Some(Done::Given(Err(e))) => self.copy_not_given(&e),
            Some(Done::Given(Ok(()))) => {
                self.copies = None;
                self.phase = Phase::Shelf;
                self.hud.toast(Toast::SavePutBack, self.now());
            }
        }
    }

    fn copy_not_given(&mut self, e: &std::io::Error) {
        eprintln!("slot: copies: not given back: {e}");
        self.copies = None;
        let said = match e.kind() {
            std::io::ErrorKind::FileTooLarge => Toast::SaveTooBig,
            _ => Toast::SaveNotChanged,
        };
        self.hud.toast(said, self.now());
    }

    /// The list goes as if B was pressed; a copy on its way back is waited for.
    fn leave_copies(&mut self) {
        if let Some(copies) = self.copies.take() {
            copies.leave();
        }
    }

    fn save_question_input(&mut self, action: Action) {
        let Some(question) = self.save_question.as_mut().filter(|q| !q.working()) else {
            return;
        };
        match action {
            Action::GbaDown(Btn::Up) => question.point(Pick::InPlace),
            Action::GbaDown(Btn::Down) => question.point(Pick::Mine),
            Action::GbaDown(Btn::B) => self.save_question = None,
            Action::GbaDown(Btn::A) => {
                let Some(root) = &self.root else {
                    return;
                };
                // Asked about one card, answered on another: that one is left alone.
                let answered = self.held_saves.card_in().and_then(|()| question.answer(root));
                if let Err(e) = answered {
                    self.save_not_changed(&e);
                }
            }
            _ => {}
        }
    }

    /// The answer once it is carried out: the game goes in, or stays out if the card said no.
    /// Another save may be waiting for it: a PSP game is asked about all those of its console.
    fn take_save_answer(&mut self) {
        let Some(done) = self.save_question.as_mut().and_then(|q| q.done()) else {
            return;
        };
        if let Err(e) = done {
            return self.save_not_changed(&e);
        }
        if let Some(question) = self.save_question.take() {
            // The shelf may have been read again meanwhile.
            let shelf = self.shelf();
            if shelf.carts.get(shelf.index).is_some_and(|cart| question.is_for(cart)) {
                self.press_play(question.clean);
            }
        }
    }

    fn save_not_changed(&mut self, e: &std::io::Error) {
        eprintln!("slot: save choice: not done, still to ask: {e}");
        self.save_question = None;
        self.hud.toast(Toast::SaveNotChanged, self.now());
    }

    /// The question goes as if B was pressed; an answer already given is waited for.
    fn leave_save_question(&mut self) {
        if let Some(question) = self.save_question.take() {
            question.leave();
        }
    }

    fn insert(&mut self, clean: bool) {
        if !self.on_shelf() {
            return;
        }
        // A guest's game goes in over the question.
        self.leave_save_question();
        self.finish_writes();
        let at = self.shelf().index;
        let Some((cart, platform, rom)) = self.shelf_mut().carts.get_mut(at).map(|c| {
            c.read_header();
            (c.stem.clone(), c.platform, c.rom.clone())
        }) else {
            return;
        };
        let gb_core = self.gb_core();
        let writer = self.root.as_ref().zip(self.shelf().carts.get(at));
        let writer = writer.and_then(|(root, cart)| Writer::of(root, cart, gb_core));
        // A game that cannot start says why and stays on the shelf.
        self.launch_notice = self.launch_blocked(at);
        // A PSP game goes in as any other, then is handed to PPSSPP once it is seated; a PC
        // game to its own launcher, the same way.
        let outside = match platform {
            Platform::Psp => self.ppsspp_ready(),
            Platform::Port => true,
            _ => false,
        };
        // slot stops for those. A held A asks once here too.
        let stop = Stop::Game(rom);
        if self.launch_notice.is_none() && outside && !self.may_stop(stop.clone()) {
            self.play_held = None;
            self.draw_held = None;
            return self.refuse();
        }
        // Who asked twice has answered for the card too.
        if self.launch_notice.is_none() && !(outside && self.last_copy.accepted(&stop)) {
            let read_only = self.power.as_ref().is_some_and(|p| p.card_read_only());
            self.launch_notice = self.root.as_ref().and_then(|root| {
                self.outside_saves.against(root, writer, &cart, read_only)
            });
        }
        if self.launch_notice.is_some() {
            // A held A asks once: the game is not asked for again at every frame.
            self.play_held = None;
            self.draw_held = None;
            self.hud.notify(self.now());
            return self.refuse();
        }
        self.hud.hush_notice();
        // The cart goes in from where it stands, and comes back there.
        if self.shelf().gliding() {
            self.shelf_mut().select(at);
        }
        self.outside_at = outside.then_some(at);
        if let Some(root) = &self.root {
            self.outside_saves.begin(root, writer, &cart);
        }
        let going = self.shelf().carts.get(at).filter(|_| outside);
        self.day_copy = match (&self.root, going) {
            (Some(root), Some(cart)) => DayCopy::start(root, cart, self.held_saves.card_in()),
            _ => None,
        };
        self.seated_platform = Some(platform);
        eprintln!(
            "slot: launch: insert {cart} at {:.1} ms",
            crate::boot_time::ms()
        );
        self.play_held = None;
        self.draw_held = None;
        self.refusal = None;
        self.refused_from = None;
        self.session_start.drop_it();
        self.stop_romm();
        if let Some(mark) = self.loading.as_ref().filter(|_| self.outside_at.is_none()) {
            mark.set(&cart);
            self.marked = true;
            self.playing_since = None;
        }
        self.hardcore.launch(self.state.ra_hardcore);
        let clean = self.hardcore.clean_launch(clean);
        if !self.permits(crate::hardcore::Aid::LoadState) {
            self.hud.toast(Toast::HardcoreFresh, self.now());
        }
        self.phase = Phase::Inserting {
            cart,
            t: 0.0,
            core_ready: false,
            resumed: false,
            clean,
        };
    }

    /// What keeps the game at `at` from starting, as the screen says it: a BIOS its core
    /// needs, a file its .cue or .m3u names, a .chd that is not one. A few file lookups, timed
    /// in the log; nothing is written.
    fn launch_blocked(&self, at: usize) -> Option<slot_ui::LaunchNotice> {
        self.cart_blocked(self.shelf().carts.get(at)?)
    }

    fn cart_blocked(&self, cart: &Cart) -> Option<slot_ui::LaunchNotice> {
        let root = self.root.as_ref()?;
        let began = std::time::Instant::now();
        let core = crate::core::installed(root, cart.core(root, self.gb_core()));
        let rom = match cart.rom.is_absolute() {
            true => cart.rom.clone(),
            false => root.join(&cart.rom),
        };
        let blockers = slot_store::launch_blockers(root, &rom, cart.platform, core);
        eprintln!(
            "slot: launch: checked {} in {:.1} ms, {} against it",
            cart.stem,
            began.elapsed().as_secs_f64() * 1e3,
            blockers.len()
        );
        // A sheet can name a hundred files: the log keeps the first few.
        for blocker in blockers.iter().take(5) {
            eprintln!("slot: launch: {blocker:?}");
        }
        if blockers.len() > 5 {
            eprintln!("slot: launch: and {} more", blockers.len() - 5);
        }
        slot_ui::LaunchNotice::of(&blockers).or_else(|| {
            let old = cart.platform == Platform::Port && !crate::port_handoff::pad_is_told(&run_dir());
            old.then(|| {
                eprintln!("slot: launch: no udevd, the game would answer no button");
                slot_ui::LaunchNotice::old_baseos(&cart.stem)
            })
        })
    }

    /// The words of the game that could not start, for the face that draws them.
    pub fn launch_notice(&self) -> Option<&slot_ui::LaunchNotice> {
        self.launch_notice.as_ref()
    }

    /// Says why a game that was going in comes back out.
    pub fn say_launch_notice(&mut self, notice: slot_ui::LaunchNotice) {
        self.launch_notice = Some(notice);
        self.hud.notify(self.now());
    }

    /// Back on the shelf with no core left: what it wrote as it closed is on the card, or is not.
    pub fn core_closed(&mut self) {
        self.second_pad.swapped = false;
        self.phone_off();
        if let Some(root) = &self.root {
            self.outside_saves.ended(root, || self.held_saves.card_in());
        }
    }

    pub fn outside_saves_mut(&mut self) -> &mut crate::outside_saves::OutsideSaves {
        &mut self.outside_saves
    }

    pub fn launch_notice_shown(&self) -> bool {
        self.hud.notice_visible(self.now())
    }

    pub fn set_launch_notice_face(&mut self, tex: TexId) {
        self.hud.set_notice_face(tex);
    }

    /// A PSP game goes to Anbernic's own PPSSPP when the card has it (System/PPSSPP/): it
    /// draws with the GPU, which the core slot hosts cannot. slot leaves a note for
    /// launch_frontend.sh and steps aside; the script runs the game and starts slot again.
    fn ppsspp_ready(&self) -> bool {
        let Some(root) = &self.root else {
            return false;
        };
        if !root.join("System/PPSSPP/PPSSPPSDL").is_file()
            || !root.join("System/external/psp.sh").is_file()
        {
            return false;
        }
        // psp.sh leaves this when PPSSPP could not start at all: the core plays instead.
        if root.join("System/PPSSPP/broken").exists() {
            eprintln!("slot: psp: PPSSPP is marked broken, playing on the core");
            return false;
        }
        true
    }

    /// The game going in is played outside slot (PPSSPP, `port.sh`): no core is loaded for it.
    pub fn hands_over(&self) -> bool {
        self.outside_at.is_some()
    }

    fn hand_over(&mut self, at: usize) -> bool {
        let Some(root) = self.root.clone() else {
            return false;
        };
        let Some(cart) = self.shelf().carts.get(at).cloned() else {
            return false;
        };
        let shader = self.game_screens.get(&cart).shader
            .filter(|shader| matches!(shader, Shader::Off | Shader::Lcd | Shader::LcdPsp))
            .map_or("", Shader::name);
        let (platform, stem) = (cart.platform, cart.stem.clone());
        let rom = cart.rom.clone();
        let rom = match rom.is_absolute() {
            true => rom,
            false => root.join(rom),
        };
        let run = run_dir();
        let (note, kind, to) = match cart.platform {
            Platform::Port => (crate::port_handoff::note(&rom, self.output_volume()), "port", "port.sh"),
            _ => (
                format!("psp\n{}\n{shader}\n{}\n", rom.display(), self.state.zone.posix()),
                "psp",
                "PPSSPP",
            ),
        };
        if let Err(e) = crate::loading_mark::write_new(&run.join("slot-external"), &note) {
            eprintln!("slot: {kind}: could not leave the note for {to}: {e}");
            return false;
        }
        if kind == "psp" {
            crate::game_picture::leave(&run, &root, &cart);
            if let Err(e) = crate::tuned::put(&root, self.tuned_table, &cart) {
                eprintln!("slot: psp: not tuned: {e}");
            }
            self.ach.leave(&run, &cart.rom);
        }
        eprintln!("slot: {kind}: handing {} to {to}", rom.display());
        if let Some(copy) = self.day_copy.take() {
            copy.wait();
        }
        // Nothing is left seated: started again, slot opens on the shelf, never on this game,
        // or every return would hand it straight back.
        self.state.cart = None;
        self.state.cart_platform = None;
        self.state.played(platform, &stem);
        crate::save_backup::whole::played(&root, &cart);
        self.game_started(platform, &stem);
        self.remember_shelf();
        self.settle_saves();
        let game = Recent { platform, stem };
        crate::outside_time::leave(&run, &game, crate::outside_time::clock());
        crate::outside_back::leave(&run, &game);
        self.outside_saves.leave(&run);
        self.relaunching = true;
        true
    }

    pub fn starting_clean(&self) -> bool {
        matches!(self.phase, Phase::Inserting { clean: true, .. })
    }

    fn play_hold(&mut self) {
        let Some(at) = self.play_held else {
            return;
        };
        if !self.on_shelf() {
            self.play_held = None;
            return;
        }
        if self.now().saturating_sub(at) >= PLAY_HOLD_MS && !self.unwrap_seated() {
            self.press_play(!self.kid_locked() || !self.state.resume_insert);
        }
    }

    /// B is taken by the player's own binding, alone or in a two-button shortcut: the same rule
    /// as `Gestures::starts_a_chord`. After SELECT, MENU or START it is not, B alone stays free.
    /// Read in the parent's whole table: kid mode takes actions away, and the gestures no longer
    /// keep B back for them, but B stays what the parent made it and does nothing.
    fn b_has_an_action(&self) -> bool {
        use slot_input::Mod;
        let table = crate::input::Table::new(&self.controls, &self.shortcuts, &self.carousel);
        table.entries().iter().any(|e| {
            e.contexts.has(slot_input::Context::Shelf)
                && match e.chord.modifier {
                    None => e.chord.button == Btn::B,
                    Some(Mod::Button(Btn::B)) => true,
                    Some(Mod::Button(first)) => e.chord.button == Btn::B && first != Btn::Start,
                    Some(Mod::Select | Mod::Menu) => false,
                }
        })
    }

    pub(crate) fn drop_draw_hold(&mut self) {
        self.draw_held = None;
    }

    fn draw_hold(&mut self) {
        let now = self.now();
        let Some(held) = &mut self.draw_held else {
            return;
        };
        let at = *held.get_or_insert(now);
        let bare = self.idle_on_shelf()
            && self.invite.is_none()
            && self.input_context() == slot_input::Context::Shelf;
        if !bare {
            self.draw_held = None;
            return;
        }
        if now.saturating_sub(at) >= PLAY_HOLD_MS {
            self.draw_held = None;
            self.draw_a_game();
        }
    }

    /// Glides to a game of this shelf drawn at random. A starts it, as any other.
    fn draw_a_game(&mut self) {
        let shelf = self.shelf();
        if shelf.carts.is_empty() {
            return;
        }
        let drawn = crate::shelf_draw::draw(
            (0..shelf.carts.len()).collect(),
            shelf.index,
            u64::from_le_bytes(crate::sync::proto::random()),
            |i| shelf.carts[i].rom.exists(),
        );
        let Some(to) = drawn else {
            return self.refuse();
        };
        self.held_dir = None;
        self.shelf_mut().glide_to(to);
        // A letter or a count still up is not about this game.
        self.slot_letter = None;
        self.shelf_named = None;
        self.name_pending = false;
    }

    /// The game playing quit from its own menu: back to the shelf, as Eject does.
    pub fn game_closed_itself(&mut self) {
        if matches!(self.phase, Phase::Playing { .. }) {
            eprintln!("slot: the game closed by itself");
            self.eject();
        }
    }

    fn eject(&mut self) {
        self.outside_at = None;
        if !matches!(self.phase, Phase::Playing { .. }) {
            self.outside_saves.forget();
        }
        self.shot_wanted = false;
        self.eject_overlay = match self.shows_game() {
            true => self.overlay_slide(),
            false => 0.0,
        };
        self.in_game_menu = None;
        // A CD case called back on its way turns round where it is.
        let t = match self.case_in_hand() && self.seat() < 1.0 {
            true => (1.0 - self.seat()) * EJECT_S,
            false => -EJECT_HOLD_S,
        };
        let cart = match &mut self.phase {
            Phase::Playing { cart } | Phase::Inserting { cart, .. } => std::mem::take(cart),
            _ => return,
        };
        self.end_link();
        self.close_game_menu();
        self.flush_eject(&cart);
        // Before the shelf shows: no game moves while the player looks.
        self.arrange_shelves();
        if let Some(root) = &self.root {
            self.habits.write(root, &self.state.recents);
        }
        self.pending = None;
        self.kept_before_load_at = None;
        self.refusal = None;
        self.refused_from = None;
        self.phase = Phase::Ejecting { cart, t };
    }

    fn flush_eject(&mut self, stem: &str) {
        self.finish_writes();
        let began = std::time::Instant::now();
        let Some(job) = self.save_job(stem, true, "eject") else {
            return;
        };
        let got = began.elapsed();
        self.state_writer.flush();
        let flushed = began.elapsed();
        self.save_churns = 0;
        let slot = self.state.clone();
        let (held, card_writes) = (self.held_saves.clone(), self.card_writes.clone());
        let write = move || {
            let bytes = match &job.resume {
                Resume::Write(state) => state.len(),
                _ => 0,
            };
            let ok = held.eject(job, &slot, &card_writes);
            eprintln!(
                "slot: eject: state {bytes} bytes in {:.0} ms, writer flushed at {:.0} ms, written at {:.0} ms",
                got.as_secs_f64() * 1e3,
                flushed.as_secs_f64() * 1e3,
                began.elapsed().as_secs_f64() * 1e3
            );
            ok
        };
        match std::thread::Builder::new()
            .name("slot-eject".into())
            .spawn(write)
        {
            Ok(h) => self.eject_write = Some(h),
            Err(e) => eprintln!("slot: eject: no writer thread: {e}"),
        }
    }

    fn take_eject_write(&mut self, wait: bool) {
        let done = self
            .eject_write
            .as_ref()
            .is_some_and(|h| wait || h.is_finished());
        if !done {
            return;
        }
        if let Some(h) = self.eject_write.take() {
            if h.join().unwrap_or(false) {
                self.state.cart = None;
                self.state.cart_platform = None;
            }
        }
    }

    fn updating(&self) -> bool {
        matches!(
            self.update,
            Some(
                UpdateState::Downloading(..)
                    | UpdateState::Cancelling(..)
                    | UpdateState::Closing(_)
            )
        )
    }

    pub(crate) fn doze(&mut self) {
        self.cancel_fetch_art();
        self.stop_romm();
        self.abandon_server();
        let had_wifi = self.wifi_up();
        if !self.updating() {
            self.release_radio();
        }
        if self.link_active() {
            self.end_link();
        }
        self.radio_down();
        if !self.updating() {
            self.update = None;
        }
        self.close_game_menu();
        self.core_picker = None;
        if self.rest_note() {
            self.keyboard = None;
            self.notes = None;
        }
        self.shut_booklet();
        self.rest_below();
        self.search.rest();
        self.check.close();
        self.forget_prompt = false;
        self.leave_save_question();
        self.leave_copies();
        self.shot_wanted = false;
        if matches!(self.phase, Phase::Doze { .. }) {
            return;
        }
        let began = std::time::Instant::now();
        self.state_writer.flush();
        self.flush_resume();
        self.settle_habits();
        let took = began.elapsed();
        let cart = match &mut self.phase {
            Phase::Playing { cart } | Phase::Polaroids { cart } => Some(std::mem::take(cart)),
            _ => None,
        };
        let row = self.album_row();
        self.shut_guide();
        self.shot_viewer = None;
        if std::mem::take(&mut self.states_from_menu) {
            self.in_game_menu = Some(row);
        }
        self.polaroids = None;
        let game = cart.is_some();
        self.phase = Phase::Doze { cart };
        self.lid_closed(took, game, had_wifi);
        self.dozed_at = self.now();
        self.radio.ask(RadioJob::Cool);
        if let Some(power) = &mut self.power {
            match self.under_lid.on() {
                true => power.close_awake(),
                false => power.on_close(),
            }
        }
    }

    /// The time before power off counts from now.
    pub(crate) fn hold_doze(&mut self) {
        self.dozed_at = self.now();
    }

    /// The rest of the sleep that [`Power::close_awake`] left out.
    pub(crate) fn sleep_on(&mut self) {
        if let Some(power) = &mut self.power {
            power.sleep();
        }
    }

    fn wake(&mut self) {
        let Phase::Doze { cart } = &mut self.phase else {
            return;
        };
        self.phase = match cart.take() {
            Some(cart) => Phase::Playing { cart },
            // A note the card refused is still at its keyboard.
            None if self.notes.is_some() => Phase::QuickMenu {
                row: QuickRow::GameNotes,
            },
            None => Phase::Shelf,
        };
        if let Some(power) = &mut self.power {
            power.on_open();
        }
        self.lid_opened();
    }

    pub fn on_doze_timeout(&mut self) {
        // Nobody is there to be told: it sleeps on, till the card takes the save or the state, or
        // the battery runs out.
        if !matches!(self.phase, Phase::Doze { .. }) || self.only_copy() {
            return self.lid_held_back();
        }
        self.finish_writes();
        if !self.only_copy() {
            self.begin_power_off();
        }
    }

    fn power_press(&mut self) {
        if std::mem::take(&mut self.woke_on_press) {
            return;
        }
        match self.phase {
            Phase::Doze { .. } => self.wake(),
            _ => {
                self.lid.by_power();
                self.doze()
            }
        }
    }

    fn hold_power(&mut self) {
        self.flush_resume();
        if self.shutting_down() || self.may_stop(Stop::PowerOff) {
            self.begin_power_off();
        }
    }

    /// Something of the player's is nowhere but in memory: it goes if slot stops.
    pub(crate) fn only_copy(&self) -> bool {
        self.only_in_memory()
    }

    /// Whether what the player asks for, and stops slot, may go on. The card gets a last try.
    fn may_stop(&mut self, stop: Stop) -> bool {
        self.settle_saves();
        let (exposed, now) = (self.only_copy(), self.now());
        let goes = self.last_copy.ask(stop, exposed, now);
        self.say_only_copy(goes)
    }

    /// [`Self::may_stop`] for what was let through and stops slot only now.
    fn may_still_stop(&mut self, stop: Stop) -> bool {
        self.settle_saves();
        let (exposed, now) = (self.only_copy(), self.now());
        let goes = self.last_copy.still(stop, exposed, now);
        self.say_only_copy(goes)
    }

    fn say_only_copy(&mut self, goes: bool) -> bool {
        if !goes {
            eprintln!("slot: not stopped: a save or a state is only in memory");
            self.hud.toast(Toast::OnlyCopy, self.now());
        } else if self.hud.said(self.now()) == Some(Toast::OnlyCopy) {
            self.hud.hush();
        }
        goes
    }

    fn begin_repair(&mut self) {
        self.repair_prompt = false;
        if self.shutting_down() || !self.may_still_stop(Stop::Repair) {
            return;
        }
        self.repairing = true;
        self.act_at = self.now() + SHUTDOWN_SHOW_MS;
        self.set_led(LedState::Off);
    }

    fn begin_restart(&mut self) {
        self.release_radio();
        if self.shutting_down() {
            return;
        }
        self.remember_shelf();
        self.restarting = true;
        self.act_at = self.now() + SHUTDOWN_SHOW_MS;
        self.set_led(LedState::Off);
    }

    fn open_core_picker(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        // No core plays it: there is nothing to choose.
        if cart.platform == Platform::Port {
            return self.refuse();
        }
        let seat = cart.core(&root, self.state.gb_core);
        let choices = if cart.platform == Platform::NeoGeo {
            [seat; 2]
        } else {
            Core::pair(cart.platform)
        };
        let now = self.now();
        let mut picker = CorePicker::open(choices, seat, now);
        if self.core_faces_ready() {
            picker.start(now);
        }
        self.core_picker = Some(picker);
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.draw_held = None;
    }

    fn core_faces_ready(&self) -> bool {
        let (Some((platform, stem)), Some(cart)) = (&self.core_faces_for, self.selected_cart())
        else {
            return false;
        };
        cart.platform == *platform && cart.stem == *stem
    }

    fn core_picker_input(&mut self, action: Action) {
        let press = match action {
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => Press::Left,
            Action::GbaDown(Btn::Right) | Action::ShelfRight => Press::Right,
            Action::GbaDown(Btn::A) => Press::Keep,
            Action::GbaDown(Btn::B) => Press::Back,
            _ => return,
        };
        let now = self.now();
        let Some(picker) = &mut self.core_picker else {
            return;
        };
        match picker.press(press, now) {
            Outcome::Write(core) => self.write_core(core),
            Outcome::Refused => self.hud.refuse(now),
            Outcome::Nothing => {}
        }
    }

    fn open_game_menu(&mut self) {
        if self.game_menu.is_some() {
            return;
        }
        if self.link_active() {
            return self.refuse();
        }
        if let Some(why) = self.no_link() {
            self.hud.toast(why, self.now());
            return;
        }
        self.link_hardware = match self.seated() {
            Some(stem) if self.core != Core::Mgba => self.link_mode(stem).0,
            _ => LinkKind::Cable,
        };
        self.radio_down();
        self.radio.ask(RadioJob::Warm);
        self.learn_game();
        self.read_friend();
        if !self.offers(self.last_role) {
            self.last_role = LinkRow::Host;
        }
        self.game_menu = Some(GameMenu::Pick(self.last_role));
    }

    /// Why the game in the slot cannot be linked, if it cannot.
    fn no_link(&self) -> Option<Toast> {
        // Two versions of a game would take each other for the same one.
        if self.seated_cart().is_some_and(crate::patch::shelf::is_patched) {
            return Some(Toast::NoLink);
        }
        if !self.has_wifi_hardware() {
            return Some(Toast::NoWifi);
        }
        if crate::two_players::shares(self.core) {
            // A link loads the game again, and hardcore would start it over.
            let barred = !self.permits(crate::hardcore::Aid::LoadState);
            return barred.then_some(Toast::HardcoreBlocked);
        }
        if self.core == Core::Gambatte {
            return Some(Toast::NeedsMgba);
        }
        if self.core == Core::Mgba {
            let wireless = self
                .seated()
                .is_some_and(|stem| self.link_mode(stem).0 == LinkKind::Wireless);
            return wireless.then_some(Toast::NeedsGpsp);
        }
        if self.platform != Platform::Gba {
            return Some(Toast::NoLink);
        }
        let carried = self
            .seated()
            .and_then(|stem| self.auto_link(stem))
            .is_some_and(|(cart, _)| link_carried(&cart.code, &cart.title));
        if !carried {
            return Some(Toast::NoLink);
        }
        (self.core != Core::Gpsp).then_some(Toast::NeedsGpsp)
    }

    fn game_menu_shortcut(&mut self) {
        let Some(client_id) = self.link_client_id() else {
            return self.open_game_menu();
        };
        let now = self.now();
        self.game_menu = Some(GameMenu::Linked {
            role: LinkRow::from_client_id(client_id),
            worked: now,
            since: now,
            opened: true,
        });
    }

    fn end_link_from_menu(&mut self) {
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.save_link_end();
        self.end_link();
        self.hud.toast(Toast::LinkEnded, self.now());
        self.unplug(role);
    }

    fn unplug(&mut self, role: LinkRow) {
        self.game_menu = Some(GameMenu::Unplug {
            role,
            since: self.now(),
        });
    }

    pub fn set_radio_jobs(&mut self, jobs: Box<dyn RadioJobs>) {
        self.radio = jobs;
    }

    pub fn set_update_jobs(&mut self, jobs: Box<dyn UpdateJobs>) {
        self.update_jobs = jobs;
    }

    pub fn studio(&self) -> Option<&crate::studio::Studio> {
        self.studio.as_ref()
    }

    fn open_studio(&mut self) {
        let wifi = self.wifi_up();
        let shelf = self.shelf();
        let picked = shelf.carts.get(shelf.index).cloned();
        // A PC game comes with its label, and no picture is known for it elsewhere.
        if picked.as_ref().is_some_and(|c| c.platform == Platform::Port) {
            return self.refuse();
        }
        if picked
            .as_ref()
            .is_some_and(|c| self.studio_saving.as_deref() == Some(c.stem.as_str()))
        {
            return;
        }
        // A picture about to be replaced is not the studio's to keep.
        let kept = picked.as_ref().filter(|_| !shelf.wants_face(shelf.index));
        let face = kept.and_then(|_| shelf.face(shelf.index));
        // Nothing is seen through a case: the studio lays there what a clear cart shows.
        let clear = kept.filter(|cart| !slot_ui::in_case(cart.platform));
        let under = clear.map_or([None; 2], |cart| shelf.behind(&cart.stem));
        if let Some(cart) = picked {
            self.studio_from = crate::studio_view::shelf_rect(self.canvas(), &cart);
            self.studio_shelf_face = face;
            self.studio_shelf_under = under;
            self.studio_opened = self.now();
            self.studio_marker = None;
            use slot_ui::house_label::LabelTag;
            let mut studio = crate::studio::Studio::new(cart, wifi);
            studio.marker_below =
                crate::studio_view::marker_rest(self.canvas().w, &studio.cart).deg != 0.0;
            let tag = self.root.as_deref().and_then(|root| {
                let label = crate::art::make::label_path(root, &studio.cart);
                slot_ui::house_label::label_tag(&crate::art::make::read_art(&label).ok()?)
            });
            match tag {
                Some(LabelTag::Logo(ground)) => studio.adopt_logo(ground),
                Some(LabelTag::Text(ground)) => studio.adopt_text(ground),
                None => {}
            }
            if let Some(root) = self.root.as_deref().filter(|_| slot_ui::disc_case(studio.cart.platform)) {
                let worn = slot_store::box_front(root, studio.cart.platform, &studio.cart.stem);
                let fronts = crate::art::front_choices::on_card(root, &studio.cart);
                studio.fronts = crate::studio_fronts::FrontRow::new(fronts, worn);
            }
            self.studio = Some(studio);
            self.studio_art = None;
            self.studio_session += 1;
            self.studio_tex = None;
            self.studio_chips = None;
            self.studio_scene = None;
            self.studio_slips.clear();
            self.studio_prints = 0;
            self.studio_shuffled = f64::NEG_INFINITY;
            self.shelf_mut().release_hold();
            self.play_held = None;
            self.draw_held = None;
            self.studio_fetched = false;
            self.studio_applied = false;
            if wifi {
                self.fetch_studio_art();
            }
        }
    }

    fn fetch_studio_art(&mut self) {
        let Some(cart) = self.studio.as_ref().map(|s| s.cart.clone()) else {
            return;
        };
        self.studio_fetched = true;
        self.art_pending += 1;
        self.hold_wifi();
        self.art_jobs.ask(ArtJob::StudioFetch(cart));
    }

    pub fn set_wifi(&mut self, wifi: crate::wifi::Wifi) {
        self.wifi = Some((wifi, std::time::Instant::now(), self.now()));
        self.wifi_held = false;
        self.wifi_scanning = false;
        self.wifi_boot_blocked = false;
    }

    pub fn wifi(&self) -> &crate::wifi::Snapshot {
        static NONE: std::sync::OnceLock<crate::wifi::Snapshot> = std::sync::OnceLock::new();
        match &self.wifi {
            Some((w, _, _)) => w.snapshot(),
            None => NONE.get_or_init(crate::wifi::Snapshot::default),
        }
    }

    pub fn wifi_send(&mut self, cmd: crate::wifi::Cmd) {
        if let Some((w, _, _)) = &mut self.wifi {
            w.send(cmd);
        }
    }

    fn hold_wifi(&mut self) {
        if !std::mem::replace(&mut self.wifi_held, true) {
            self.wifi_send(crate::wifi::Cmd::Hold);
        }
    }

    fn poll_wifi(&mut self) {
        let now = self.now();
        let Some((w, at, from)) = &mut self.wifi else {
            return;
        };
        w.poll(*at + std::time::Duration::from_millis(now.saturating_sub(*from)));
        if self.wifi_held && !w.busy() && !w.snapshot().held {
            self.wifi_held = false;
            self.wifi_wanted_at = Some(now + WIFI_RETRY_MS);
        }
        if let Phase::QuickMenu { row } = self.phase {
            if row.page() == QuickRow::ROMM && self.update.is_none() && !self.wifi_up() {
                self.keyboard = None;
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Romm,
                };
                self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
            }
        }
        if matches!(self.phase, Phase::RommPair) && self.update.is_none() && !self.wifi_up() {
            self.cancel_pairing();
            self.phase = Phase::QuickMenu {
                row: QuickRow::Romm,
            };
            self.set_update(Some(UpdateState::Notice(NetNotice::NoNetwork)));
        }
    }

    pub fn take_core_stale(&mut self) -> bool {
        std::mem::take(&mut self.core_stale)
    }

    pub fn release_radio(&mut self) {
        self.wifi_wanted_at = None;
        if std::mem::take(&mut self.wifi_held) {
            self.wifi_send(if self.state.wifi_off {
                crate::wifi::Cmd::PowerOff
            } else {
                crate::wifi::Cmd::Release
            });
        }
    }

    pub(crate) fn wifi_busy(&self) -> bool {
        self.wifi.as_ref().is_some_and(|(w, _, _)| w.busy())
    }

    pub fn wifi_up(&self) -> bool {
        let snap = self.wifi();
        snap.status.state == crate::wifi::State::Completed && snap.status.ip.is_some()
    }

    pub(crate) fn wifi_wanted(&self) -> bool {
        if self.ra_join.is_some() || self.phone_needs_wifi() || self.ra_bye.is_some_and(|at| self.now() < at) {
            return !self.state.wifi_off && self.has_saved() && !self.shutting_down();
        }
        matches!(
            self.phase,
            Phase::Shelf
                | Phase::QuickMenu { .. }
                | Phase::About
                | Phase::SetClock { .. }
                | Phase::Headset { .. }
                | Phase::Networks { .. }
                | Phase::NetworkScan { .. }
                | Phase::NetworkPage { .. }
                | Phase::RommPair
                | Phase::Unwrap { .. }
        ) && self.seated_cart().is_none()
            && !self.link_active()
            && self.prejoin.is_none()
            && !self.shutting_down()
            && !self.state.wifi_off
            && (self.has_saved()
                || matches!(
                    self.phase,
                    Phase::Networks { .. } | Phase::NetworkScan { .. } | Phase::NetworkPage { .. }
                ))
    }

    pub fn gb_core(&self) -> Core {
        self.state.gb_core
    }

    pub fn wifi_is_off(&self) -> bool {
        self.state.wifi_off
    }

    pub fn set_wifi_off(&mut self, off: bool) {
        if self.state.wifi_off == off {
            return;
        }
        self.state.wifi_off = off;
        self.persist();
        if off {
            self.wifi_wanted_at = None;
            self.wifi_held = false;
            self.wifi_boot_blocked = true;
            self.wifi_send(crate::wifi::Cmd::PowerOff);
        } else if self.wifi_wanted() {
            self.hold_wifi();
        }
    }

    pub fn wifi_configured(&self) -> bool {
        self.root.as_deref().is_some_and(crate::update::wifi_conf)
    }

    pub fn connect_wifi(&mut self) {
        if self.wifi_wanted() {
            self.hold_wifi();
        }
    }

    pub fn set_wifi_probe(&mut self, wlan0: PathBuf) {
        self.wifi_probe = Some((wlan0, 0));
    }

    fn has_wifi_hardware(&self) -> bool {
        self.wifi_probe.as_ref().is_none_or(|(p, _)| p.exists())
    }

    fn probe_wifi(&mut self) {
        let now = self.now();
        let Some((path, next)) = &mut self.wifi_probe else {
            return;
        };
        if now < *next {
            return;
        }
        match path.exists() {
            true => self.wifi_probe = None,
            false => *next = now + WIFI_PROBE_MS,
        }
    }

    fn steer_wifi(&mut self) {
        self.probe_wifi();
        let scan = matches!(self.phase, Phase::NetworkScan { .. })
            && self.keyboard.is_none()
            && !self.state.wifi_off;
        if scan != self.wifi_scanning {
            self.wifi_scanning = scan;
            if let Some((w, _, _)) = &mut self.wifi {
                w.want_scans(scan);
            }
        }
        self.poll_wifi();
        if self.state.wifi_off
            && !self.wifi_boot_blocked
            && self.wifi.is_some()
            && matches!(self.phase, Phase::Shelf)
        {
            self.wifi_boot_blocked = true;
            self.wifi_send(crate::wifi::Cmd::PowerOff);
        }
        if !self.wifi_wanted() {
            if !self.updating() {
                self.release_radio();
            }
            return;
        }
        let now = self.now();
        if self.wifi_up() && now.saturating_sub(self.wifi_sampled) >= WIFI_SAMPLE_MS {
            self.wifi_sampled = now;
            if let Some(rssi) = crate::update::wifi_rssi() {
                self.wifi_bars = crate::update::signal_bars(rssi);
            }
        }
        if self.wifi_held {
            return;
        }
        let now = self.now();
        let since = *self.wifi_wanted_at.get_or_insert(now);
        if now.saturating_sub(since) >= WIFI_SETTLE_MS {
            self.hold_wifi();
        }
    }

    fn reface(&mut self, stem: &str) {
        for (_, shelf) in self.shelves.iter_mut() {
            for i in 0..shelf.carts.len() {
                if shelf.carts[i].stem == stem {
                    shelf.outdate_face(i);
                }
            }
        }
        self.core_stale = true;
    }

    fn tick_marker(&mut self, now: f64) {
        let want = self.studio_writing.is_some()
            || self.studio.as_ref().is_some_and(|s| {
                matches!(s.screen, crate::studio::Screen::Sheet { .. })
                    && s.sheet.contains(&crate::studio::LabelKind::Hand)
            });
        let ready = self.studio_tex.as_ref().is_some_and(|t| t.hand.is_some());
        let out = self.studio_marker.is_some_and(|(out, _)| out);
        let want = want && (out || self.studio_scene.is_none());
        match self.studio_marker {
            None if ready => {
                let since = if want { now } else { f64::NEG_INFINITY };
                self.studio_marker = Some((want, since));
            }
            Some((was, _)) if was != want => self.studio_marker = Some((want, now)),
            _ => {}
        }
    }

    fn marker_out(&self) -> (f32, f32) {
        use crate::studio::{MARKER_SLIDE_MS, UNCAP_MS};
        let Some((out, since)) = self.studio_marker else {
            return (0.0, 0.0);
        };
        let t = (self.now() as f64 - since) as f32;
        let part = |from: f32, len: f32| ease(((t - from) / len).clamp(0.0, 1.0));
        if out {
            (part(0.0, MARKER_SLIDE_MS), part(MARKER_SLIDE_MS, UNCAP_MS))
        } else {
            (
                1.0 - part(UNCAP_MS, MARKER_SLIDE_MS),
                1.0 - part(0.0, UNCAP_MS),
            )
        }
    }

    fn tick_tray(&mut self, now: f64) {
        use crate::studio::LabelKind;
        if let Some(t0) = self.studio_writing {
            let writing = self.studio.as_ref().is_some_and(|s| s.writing());
            if !writing {
                self.studio_writing = None;
            } else if now - t0 >= crate::studio::WRITE_MS + self.write_lead() {
                self.studio_writing = None;
                let done = self.studio.as_mut().and_then(|s| s.written());
                if let Some(crate::studio::Effect::Apply(kind)) = done {
                    self.studio_apply(kind);
                }
            }
        }
        self.tick_marker(now);
        if self.studio_scene.is_some() {
            return;
        }
        let Some(studio) = &self.studio else {
            return;
        };
        if !matches!(studio.screen, crate::studio::Screen::Sheet { .. }) {
            self.studio_slips.clear();
            return;
        }
        let picked = match studio.screen {
            crate::studio::Screen::Sheet { at } => studio.sheet.get(at).copied(),
            _ => None,
        };
        if picked != self.studio_picked.map(|(kind, _)| kind) {
            self.studio_picked = picked.map(|kind| (kind, now));
        }
        let Some(studio) = &self.studio else {
            return;
        };
        let cart = &studio.cart;
        let t = crate::studio_view::tray(self.canvas().w, cart);
        let sheet = studio.sheet.clone();
        let ready: Vec<LabelKind> = [
            LabelKind::Existing,
            LabelKind::Real,
            LabelKind::Logo,
            LabelKind::Hand,
        ]
        .into_iter()
        .filter(|k| self.studio_face(*k).is_some())
        .collect();
        let before = self.studio_slips.len();
        crate::studio::tray_step(
            &mut self.studio_slips,
            &sheet,
            &|k| ready.contains(&k),
            now,
            t.slip_h,
            t.bottom,
        );
        if self.studio_slips.len() > before {
            self.studio_prints += 1;
        }
    }

    pub fn studio_slip_count(&self) -> usize {
        self.studio_slips.len()
    }

    pub fn studio_session(&self) -> u64 {
        self.studio_session
    }

    pub fn studio_preview(&self) -> Option<crate::studio_faces::PreviewJob> {
        let studio = self.studio.as_ref()?;
        let mut cart = studio.cart.clone();
        cart.shell = studio.shell;
        cart.label = None;
        let art = self.studio_art.as_ref();
        Some(crate::studio_faces::PreviewJob {
            session: self.studio_session,
            gen: 0,
            cart,
            ground: studio.preview_ground(),
            text: studio.wearing_text(),
            marker: studio.writing() || studio.sheet.contains(&crate::studio::LabelKind::Hand),
            real: art.and_then(|a| a.real.clone()),
            logo: art.and_then(|a| a.logo.clone()),
            wheel: art.and_then(|a| a.wheel.clone()),
            existing: studio.cart.label.clone(),
            front: studio.fronts.shown().map(|f| f.file.clone()),
            look: art.and_then(|a| a.look.clone()),
            writing: self.studio_write.is_some(),
        })
    }

    pub fn set_studio_tex(&mut self, tex: StudioTex) {
        let worn = tex
            .faces
            .iter()
            .any(|(k, _)| *k == crate::studio::LabelKind::Existing);
        if let Some(studio) = self.studio.as_mut().filter(|s| s.cart.label.is_some()) {
            if !worn {
                studio.label_unreadable();
            }
        }
        self.studio_tex = Some(tex);
    }

    pub fn studio_tex(&self) -> Option<&StudioTex> {
        self.studio_tex.as_ref()
    }

    pub fn set_studio_chips(&mut self, chips: (TexId, u32, u32)) {
        self.studio_chips = Some(chips);
    }

    pub fn set_studio_paper(&mut self, liner: TexId, disc: TexId) {
        self.studio_liner = Some(liner);
        self.studio_disc = Some(disc);
    }

    pub fn set_studio_legend(
        &mut self,
        key: (crate::studio::Legend, bool, bool),
        face: (TexId, u32),
    ) {
        self.studio_legends.insert(key, face);
    }

    pub fn studio_wanted_text(&self) -> Vec<(String, crate::studio_view::Style)> {
        use crate::studio_view::{view, Item};
        let Some(studio) = &self.studio else {
            return Vec::new();
        };
        let mut wanted: Vec<_> = view(studio, self.canvas().w)
            .items
            .into_iter()
            .filter_map(|i| match i {
                Item::Text { text, style, .. } => Some((text, style)),
                _ => None,
            })
            .collect();
        wanted.retain(|k| !self.studio_text.contains_key(k));
        wanted
    }

    pub fn set_studio_text(
        &mut self,
        key: (String, crate::studio_view::Style),
        face: (TexId, u32, u32),
    ) {
        if key.0.len() == 7 && key.0.starts_with('#') {
            if let Some(old) = self.studio_hex.replace(key.clone()) {
                self.orphaned
                    .extend(self.studio_text.remove(&old).map(|f| f.0));
            }
        }
        self.studio_text.insert(key, face);
    }

    fn studio_face(&self, kind: crate::studio::LabelKind) -> Option<TexId> {
        use crate::studio::LabelKind;
        let tex = self.studio_tex.as_ref()?;
        let find = |k| tex.faces.iter().find(|(f, _)| *f == k).map(|(_, t)| *t);
        match kind {
            LabelKind::Existing => find(LabelKind::Existing).or(find(LabelKind::Hand)),
            _ => find(kind),
        }
    }

    /// The label well `studio_face(kind)`'s face was drawn with.
    fn studio_well(&self, kind: crate::studio::LabelKind) -> [u32; 4] {
        use crate::studio::LabelKind;
        let own = self.studio_tex.as_ref().and_then(|tex| {
            let find = |k| tex.wells.iter().find(|(f, _)| *f == k).map(|(_, w)| *w);
            let face = |k| tex.faces.iter().any(|(f, _)| *f == k);
            match kind {
                LabelKind::Existing if !face(LabelKind::Existing) => find(LabelKind::Hand),
                _ => find(kind),
            }
        });
        let shaped = || self.studio.as_ref().map(|s| s.shaped());
        own.or_else(|| shaped().map(|c| crate::studio_view::well_of(&c)))
            .unwrap_or_default()
    }

    fn studio_shown(&self) -> crate::studio::LabelKind {
        self.studio
            .as_ref()
            .map_or(crate::studio::LabelKind::Hand, |s| s.shown_label())
    }

    fn studio_case_rect(&self) -> [f32; 4] {
        let Some(studio) = &self.studio else {
            return [0.0; 4];
        };
        let [x, y, w, h] = crate::studio_view::case_rect(self.canvas().w, studio.cart.platform);
        [x, y + self.canvas().inset_y(), w, h]
    }

    fn studio_cart_rect(&self) -> [f32; 4] {
        let Some(studio) = &self.studio else {
            return [0.0; 4];
        };
        let l = crate::studio_view::layout(self.canvas().w, studio.cart.platform);
        [
            l.cart_x,
            l.cart_y + self.canvas().inset_y(),
            l.cart_w,
            l.cart_h,
        ]
    }

    #[allow(clippy::too_many_arguments)]
    fn studio_put_text(
        &self,
        text: &str,
        style: crate::studio_view::Style,
        align: crate::studio_view::Align,
        x: f32,
        y: f32,
        alpha: f32,
        scale: f32,
        out: &mut Vec<Draw>,
    ) {
        use crate::studio_view::Align;
        let Some(&(tex, w, h)) = self.studio_text.get(&(text.to_string(), style)) else {
            return;
        };
        let (w, h) = (w as f32 * scale, h as f32 * scale);
        let pad = slot_ui::MENU_PAD as f32 * scale;
        let x = match align {
            Align::Left => x - pad,
            Align::Center => x - w / 2.0,
            Align::Right => x - w + pad,
        };
        out.push(Draw::Tex {
            x: x.floor(),
            y,
            w,
            h,
            tex,
            alpha,
        });
    }

    fn draw_studio(&self, out: &mut Vec<Draw>) {
        use crate::studio_view::{view, Item};
        let Some(studio) = &self.studio else {
            return;
        };
        let canvas = self.canvas();
        let since = self.studio_closing.unwrap_or(self.studio_opened);
        let t = (self.now().saturating_sub(since) as f32 / STUDIO_SLIDE_MS).min(1.0);
        let t = slot_ui::readable::progress(t);
        if self.studio_closing.is_some() || t < 1.0 {
            let e = if self.studio_closing.is_some() {
                1.0 - ease(t)
            } else {
                ease(t)
            };
            self.draw_background(out);
            self.shelf()
                .draw_row(canvas, Some(&studio.cart.stem), 0.0, 0.0, 1.0, out);
            self.draw_studio_ground((e - 1.0) * self.canvas().h, out);
            self.draw_studio_cart(out);
            return draw_empty_slot(canvas, self.slot_faces, out);
        }
        self.draw_studio_ground(0.0, out);
        let shown = view(studio, canvas.w);
        let applying = self.studio_scene.is_some()
            && matches!(studio.screen, crate::studio::Screen::Sheet { .. });
        for item in &shown.items {
            let start = out.len();
            match item {
                Item::Cart => self.draw_studio_cart(out),
                Item::Sheet => self.draw_studio_sheet(out),
                Item::Text { .. } if applying => {}
                Item::Text {
                    text,
                    style,
                    align,
                    x,
                    y,
                    alpha,
                    scale,
                } => self.studio_put_text(text, *style, *align, *x, *y, *alpha, *scale, out),
                Item::Rect { x, y, w, h, color } => out.push(Draw::Rect {
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                    colour: *color,
                }),
                Item::Chip {
                    cell,
                    row,
                    x,
                    y,
                    selected,
                } => self.draw_studio_chip(*cell, *row, *x, *y, *selected, out),
            }
            if !matches!(item, Item::Cart) {
                shift_down(&mut out[start..], canvas.inset_y());
            }
        }
        draw_empty_slot(canvas, self.slot_faces, out);
        if let (Some(scene), Some(tex)) = (&self.studio_scene, &self.studio_tex) {
            self.draw_apply_cart(scene, tex, true, out);
        }
        self.draw_studio_legends(studio, out);
    }

    fn draw_studio_chip(
        &self,
        cell: u32,
        row: u32,
        x: f32,
        y: f32,
        selected: bool,
        out: &mut Vec<Draw>,
    ) {
        let Some((tex, w, h)) = self.studio_chips else {
            return;
        };
        let size = crate::studio_faces::CHIP as f32;
        // In the pixel style the chosen chip keeps its size, its ring the disc's own.
        let (grow, rim) = match selected {
            false => (0.0, 0.0),
            true => (0.0, crate::studio_faces::CELL as f32),
        };
        if let (true, Some(disc)) = (selected, self.studio_disc) {
            let ring = size + 2.0 * (grow + rim);
            out.push(Draw::Tex {
                x: x - grow - rim,
                y: y - grow - rim,
                w: ring,
                h: ring,
                tex: disc,
                alpha: 1.0,
            });
        }
        let cell_w = crate::studio_faces::CHIP as f32 / w as f32;
        let cell_h = crate::studio_faces::CHIP as f32 / h as f32;
        out.push(Draw::Part {
            x: x - grow,
            y: y - grow,
            w: size + 2.0 * grow,
            h: size + 2.0 * grow,
            tex,
            alpha: 1.0,
            uv: [cell as f32 * cell_w, row as f32 * cell_h, cell_w, cell_h],
        });
    }

    fn draw_studio_legends(&self, studio: &crate::studio::Studio, out: &mut Vec<Draw>) {
        use crate::studio::{Legend, Screen};
        let mut legends = studio.legends();
        if let Screen::Sheet { at } = studio.screen {
            let now = self.now() as f64;
            let picked = studio.sheet.get(at).copied();
            let ready = self
                .studio_slips
                .iter()
                .any(|s| Some(s.kind) == picked && !s.moving(now));
            if !ready || self.studio_scene.is_some() {
                legends.retain(|l| *l != Legend::Apply);
            }
            if self.studio_scene.is_some() {
                legends.retain(|l| *l != Legend::Write);
            }
        }
        // Back alone on the left, or two on each side.
        let (left, right) = legends.split_at(legends.len().div_ceil(2));
        let faces = |on: &[Legend], left: bool| -> Vec<_> {
            let key = |l: &Legend| (*l, left, self.light());
            on.iter().filter_map(|l| self.studio_legends.get(&key(l)).copied()).collect()
        };
        let (left, right) = (faces(left, true), faces(right, false));
        self.draw_legend_sides(&left, &right, self.legend_y(), 1.0, out);
    }

    fn draw_studio_cart(&self, out: &mut Vec<Draw>) {
        let since = self.studio_closing.unwrap_or(self.studio_opened);
        let t = (self.now().saturating_sub(since) as f32 / STUDIO_SLIDE_MS).min(1.0);
        let t = slot_ui::readable::progress(t);
        let e = if self.studio_closing.is_some() {
            1.0 - ease(t)
        } else {
            ease(t)
        };
        let on_case = self.studio.as_ref().is_some_and(|s| s.on_case());
        let (to, tilt) = match on_case {
            true => (self.studio_case_rect(), 0.0),
            false => (self.studio_cart_rect(), crate::studio_view::CART_TILT),
        };
        let from = self.studio_from;
        let at = |i: usize| from[i] + (to[i] - from[i]) * e;
        let rect = [at(0), at(1), at(2), at(3)];
        let centre = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
        let corners = crate::studio_view::turned(rect, centre, tilt * e);
        let quad = |tex: TexId| Draw::Quad {
            corners,
            tex,
            uv: [0.0, 0.0, 1.0, 1.0],
            alpha: 1.0,
        };
        let Some(tex) = &self.studio_tex else {
            for under in self.studio_shelf_under.into_iter().flatten() {
                out.push(quad(under));
            }
            if let Some(face) = self.studio_shelf_face {
                out.push(quad(face));
            }
            return;
        };
        if on_case {
            out.extend(self.studio_face(crate::studio::LabelKind::Case).map(quad));
            return;
        }
        for under in tex.under.into_iter().flatten() {
            out.push(quad(under));
        }
        if let Some(scene) = &self.studio_scene {
            return self.draw_apply_cart(scene, tex, false, out);
        }
        if let (Some(t0), Some(hand)) = (self.studio_writing, &tex.hand) {
            let gone = self.now() as f64 - t0;
            let peel = crate::studio::PEEL_MS;
            if gone < peel {
                out.push(quad(tex.bare));
                let worn = self.studio.as_ref().map(|s| s.wearing);
                let worn = worn.filter(|k| self.studio_face(*k).is_some());
                let worn = worn.unwrap_or(crate::studio::LabelKind::Existing);
                if let Some(old) = self.studio_face(worn) {
                    self.draw_peel(tex, old, self.studio_well(worn), gone, out);
                }
                return;
            }
            out.push(quad(hand.blank));
            return self.draw_ink(hand, tex, rect, t0, out);
        }
        let shown = self.studio_face(self.studio_shown());
        if let Some(face) = shown.or(self.studio_face(crate::studio::LabelKind::Existing)) {
            out.push(quad(face));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn studio_sticker(
        &self,
        face: TexId,
        tex: &StudioTex,
        well: [u32; 4],
        rect: [f32; 4],
        flat: f32,
        curl: f32,
        pose: slot_ui::sticker_curl::Pose,
        out: &mut Vec<Draw>,
    ) {
        let (fw, fh) = (tex.w as f32, tex.h as f32);
        let focus = [self.canvas().w / 2.0, 240.0];
        for strip in slot_ui::sticker_curl::strips(rect, flat, curl, &pose, focus) {
            let (t, uv) = match (strip.back, self.fetch_paper) {
                (true, Some(paper)) => (paper, [0.0, 0.0, 1.0, 1.0]),
                _ => (
                    face,
                    [
                        (well[0] as f32 + strip.uv[0] * well[2] as f32) / fw,
                        well[1] as f32 / fh,
                        strip.uv[2] * well[2] as f32 / fw,
                        well[3] as f32 / fh,
                    ],
                ),
            };
            out.push(Draw::Quad {
                corners: strip.corners,
                tex: t,
                uv,
                alpha: 1.0,
            });
        }
    }

    fn draw_peel(
        &self,
        tex: &StudioTex,
        old: TexId,
        well: [u32; 4],
        gone: f64,
        out: &mut Vec<Draw>,
    ) {
        use crate::studio::{apply_stage, ApplyStage};
        use slot_ui::sticker_curl::Pose;
        if self.studio.is_none() {
            return;
        }
        let [x, y, w, h] = self.studio_cart_rect();
        let (sx, sy) = (w / tex.w as f32, h / tex.h as f32);
        let rect = [
            x + well[0] as f32 * sx,
            y + well[1] as f32 * sy,
            well[2] as f32 * sx,
            well[3] as f32 * sy,
        ];
        let centre = [x + w / 2.0, y + h / 2.0];
        let tilt = crate::studio_view::CART_TILT;
        let seat = crate::studio_view::turned(rect, centre, tilt)[0];
        let (dx, dy) = (seat[0] - rect[0], seat[1] - rect[1]);
        let (stage, p) = apply_stage(gone);
        let (flat, curl, pose) = match stage {
            ApplyStage::Peel => {
                let q = p * p;
                let seated = Pose {
                    x: dx,
                    y: dy,
                    z: 0.0,
                    turn_deg: tilt,
                    scale: 1.0,
                };
                (1.0 - q, 150.0 + 270.0 * q, seated)
            }
            ApplyStage::Toss => {
                let (q, arc) = (p * p, (p * std::f32::consts::PI).sin());
                let pose = Pose {
                    x: dx - 520.0 * q,
                    y: dy - 60.0 * q - 50.0 * arc,
                    z: 90.0 * arc,
                    turn_deg: tilt - 24.0 * q,
                    scale: 1.0,
                };
                (0.0, 420.0, pose)
            }
            _ => return,
        };
        self.studio_sticker(old, tex, well, rect, flat, curl, pose, out);
    }

    fn draw_apply_cart(
        &self,
        scene: &crate::studio::ApplyScene,
        tex: &StudioTex,
        top: bool,
        out: &mut Vec<Draw>,
    ) {
        use crate::studio::{apply_stage, ApplyStage};
        use crate::studio_view::{tray, SLIP_PAD, TRAY_TOP};
        use slot_ui::sticker_curl::Pose;
        let Some(studio) = &self.studio else {
            return;
        };
        let [x, y, w, h] = self.studio_cart_rect();
        let (sx, sy) = (w / tex.w as f32, h / tex.h as f32);
        let t = tray(self.canvas().w, &studio.cart);
        let spot = [
            t.x + SLIP_PAD,
            TRAY_TOP + self.canvas().inset_y() + scene.used_y + SLIP_PAD,
        ];
        let centre = [x + w / 2.0, y + h / 2.0];
        let tilt = crate::studio_view::CART_TILT;
        let cart = crate::studio_view::turned([x, y, w, h], centre, tilt);
        // Each sticker sits in the well of the mould its face was drawn on.
        let seat_in = |well: [u32; 4]| {
            let rect = [
                x + well[0] as f32 * sx,
                y + well[1] as f32 * sy,
                well[2] as f32 * sx,
                well[3] as f32 * sy,
            ];
            let seat = crate::studio_view::turned(rect, centre, tilt)[0];
            let seated = Pose {
                x: seat[0] - rect[0],
                y: seat[1] - rect[1],
                z: 0.0,
                turn_deg: tilt,
                scale: 1.0,
            };
            (well, rect, seat, seated)
        };
        let (old_well, old_rect, _, old_seated) = seat_in(self.studio_well(scene.was));
        let (well, rect, seat, seated) = seat_in(self.studio_well(scene.chosen));
        let pose_at = |p: f32| {
            let arc = (p * std::f32::consts::PI).sin();
            Pose {
                x: seated.x + (spot[0] - seat[0]) * p,
                y: seated.y + (spot[1] - seat[1]) * p - 30.0 * arc,
                z: 90.0 * arc,
                turn_deg: tilt * (1.0 - p),
                scale: 1.0 + (t.sticker_w / rect[2] - 1.0) * p,
            }
        };
        let (stage, p) = apply_stage(self.now() as f64 - scene.started);
        let (Some(old), Some(new)) = (self.studio_face(scene.was), self.studio_face(scene.chosen))
        else {
            return;
        };
        let inked = match scene.was {
            crate::studio::LabelKind::Hand => true,
            crate::studio::LabelKind::Existing => {
                self.studio.as_ref().is_some_and(|s| s.cart.label.is_none())
            }
            _ => false,
        };
        let base = if inked { old } else { tex.bare };
        if !top {
            out.push(Draw::Quad {
                corners: cart,
                tex: base,
                uv: [0.0, 0.0, 1.0, 1.0],
                alpha: 1.0,
            });
            return;
        }
        let stick = |t: TexId, flat: f32, curl: f32, pose: Pose, out: &mut Vec<Draw>| {
            self.studio_sticker(t, tex, well, rect, flat, curl, pose, out)
        };
        let peel = |flat: f32, curl: f32, pose: Pose, out: &mut Vec<Draw>| {
            self.studio_sticker(old, tex, old_well, old_rect, flat, curl, pose, out)
        };
        match stage {
            ApplyStage::Peel | ApplyStage::Toss if inked => {}
            ApplyStage::Peel => {
                let q = p * p;
                peel(1.0 - q, 150.0 + 270.0 * q, old_seated, out);
            }
            ApplyStage::Toss => {
                let (q, arc) = (p * p, (p * std::f32::consts::PI).sin());
                let pose = Pose {
                    x: old_seated.x - 520.0 * q,
                    y: old_seated.y - 60.0 * q - 50.0 * arc,
                    z: 90.0 * arc,
                    turn_deg: tilt - 24.0 * q,
                    scale: 1.0,
                };
                peel(0.0, 420.0, pose, out);
            }
            ApplyStage::Lift => stick(new, 1.0 - p, 150.0, pose_at(1.0), out),
            ApplyStage::ToCart => stick(new, 0.0, 150.0, pose_at(1.0 - p), out),
            ApplyStage::Roll => stick(new, p, 150.0, seated, out),
        }
    }

    fn draw_studio_ground(&self, top: f32, out: &mut Vec<Draw>) {
        let w = self.canvas().w;
        let h = self.canvas().h;
        out.push(Draw::Rect {
            x: 0.0,
            y: top,
            w,
            h,
            colour: [0.122, 0.267, 0.216, 1.0],
        });
        let line = |x: f32, y: f32, w: f32, h: f32, a: f32| Draw::Rect {
            x,
            y,
            w,
            h,
            colour: [0.82, 0.92, 0.78, a],
        };
        for i in 0..(w as usize / 24 + 1) {
            let a = if i % 5 == 0 { 0.34 } else { 0.13 };
            out.push(line(i as f32 * 24.0, top, 1.0, h, a));
        }
        for i in 0..(h as usize / 24 + 1) {
            let a = if i % 5 == 0 { 0.34 } else { 0.13 };
            out.push(line(0.0, top + i as f32 * 24.0, w, 1.0, a));
        }
    }

    fn draw_slip(
        &self,
        kind: Option<crate::studio::LabelKind>,
        y: f32,
        shift: f32,
        zoom: f32,
        out: &mut Vec<Draw>,
    ) {
        use crate::studio_view::{tray, SLIP_PAD};
        let (Some(studio), Some(liner)) = (&self.studio, self.studio_liner) else {
            return;
        };
        let t = tray(self.canvas().w, &studio.cart);
        let (w, h) = (t.slip_w * zoom, t.slip_h * zoom);
        let (mut x, mut y) = (t.x + shift - (w - t.slip_w) / 2.0, y - (h - t.slip_h) / 2.0);
        let (mut w, mut h) = (w, h);
        (x, y, w, h) = (x.round(), y.round(), w.round(), h.round());
        out.push(Draw::Rect {
            x: x + 1.0,
            y: y + 3.0,
            w,
            h,
            colour: [0.0, 0.0, 0.0, 0.4],
        });
        out.push(liner_part([x, y, w, h], 0.0, liner));
        let (Some(kind), Some(tex)) = (kind, &self.studio_tex) else {
            return;
        };
        let Some(face) = self.studio_face(kind) else {
            return;
        };
        let well = self.studio_well(kind);
        let (fw, fh) = (tex.w as f32, tex.h as f32);
        out.push(Draw::Part {
            x: x + SLIP_PAD * zoom,
            y: y + SLIP_PAD * zoom,
            w: t.sticker_w * zoom,
            h: t.sticker_h * zoom,
            tex: face,
            alpha: 1.0,
            uv: [
                well[0] as f32 / fw,
                well[1] as f32 / fh,
                well[2] as f32 / fw,
                well[3] as f32 / fh,
            ],
        });
    }

    fn write_lead(&self) -> f64 {
        crate::studio::PEEL_MS
    }

    fn write_progress(&self, t0: f64) -> f32 {
        ((self.now() as f64 - t0 - self.write_lead()) / crate::studio::WRITE_MS).clamp(0.0, 1.0)
            as f32
    }

    fn label_quad(&self, tex: &StudioTex, rect: [f32; 4]) -> ([f32; 4], [f32; 2], f32) {
        let Some(studio) = &self.studio else {
            return ([0.0; 4], [0.0; 2], 0.0);
        };
        let well = crate::studio_view::well_of(&studio.shaped());
        let (sx, sy) = (rect[2] / tex.w as f32, rect[3] / tex.h as f32);
        let label = [
            rect[0] + well[0] as f32 * sx,
            rect[1] + well[1] as f32 * sy,
            well[2] as f32 * sx,
            well[3] as f32 * sy,
        ];
        (
            label,
            [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0],
            crate::studio_view::CART_TILT,
        )
    }

    fn draw_ink(
        &self,
        hand: &HandTex,
        tex: &StudioTex,
        rect: [f32; 4],
        t0: f64,
        out: &mut Vec<Draw>,
    ) {
        let frames = hand.pens.len();
        if frames == 0 {
            return;
        }
        let ink_p = ((self.write_progress(t0) - WRITE_LEAD) / WRITE_SPAN).clamp(0.0, 1.0);
        if ink_p <= 0.0 {
            return;
        }
        let f = ((ink_p * frames as f32).ceil() as usize).clamp(1, frames) - 1;
        let cols = crate::studio_faces::HAND_COLS;
        let (cw, ch) = hand.cell;
        let (aw, ah) = (hand.size.0 as f32, hand.size.1 as f32);
        let (cx, cy) = ((f as u32 % cols) * cw, (f as u32 / cols) * ch);
        let (label, centre, tilt) = self.label_quad(tex, rect);
        out.push(Draw::Quad {
            corners: crate::studio_view::turned(label, centre, tilt),
            tex: hand.atlas,
            uv: [
                cx as f32 / aw,
                cy as f32 / ah,
                cw as f32 / aw,
                ch as f32 / ah,
            ],
            alpha: 1.0,
        });
    }

    fn draw_marker(&self, out: &mut Vec<Draw>) {
        use crate::studio_view::{marker_len, marker_rest, turned};
        let (Some(studio), Some(tex)) = (&self.studio, &self.studio_tex) else {
            return;
        };
        let Some(hand) = tex.hand.as_ref() else {
            return;
        };
        let mh = marker_len(self.canvas().w, studio.cart.platform);
        let mw = mh * slot_ui::hand::MARKER_W as f32 / slot_ui::hand::MARKER_H as f32;
        let laid = marker_rest(self.canvas().w, &studio.cart);
        let rest = [laid.at[0], laid.at[1] + self.canvas().inset_y()];
        let small = laid.len / mh;
        let cap = [laid.cap[0], laid.cap[1] + self.canvas().inset_y()];
        let picked = match studio.screen {
            crate::studio::Screen::Sheet { at } => studio.sheet.get(at).copied(),
            _ => None,
        };
        let held = picked == Some(crate::studio::LabelKind::Hand);
        let sprite = |centre: [f32; 2], deg: f32, k: f32, tex: TexId, out: &mut Vec<Draw>| {
            let (w, h) = (mw * k, mh * k);
            let box_ = [centre[0] - w / 2.0, centre[1] - h / 2.0, w, h];
            out.push(Draw::Quad {
                corners: turned(box_, centre, deg),
                tex,
                uv: [0.0, 0.0, 1.0, 1.0],
                alpha: 1.0,
            });
        };
        let Some(t0) = self.studio_writing else {
            let (slide, uncap) = self.marker_out();
            if slide <= 0.0 {
                return;
            }
            let settled = slide >= 1.0 && uncap >= 1.0;
            let held = held && settled;
            let lift = if held { -10.0 } else { 0.0 };
            if !settled {
                let drop = (1.0 - slide) * (self.canvas().h - rest[1] + mh * small);
                let body = [rest[0], rest[1] + drop];
                let r = laid.deg.to_radians();
                let pull = (uncap * std::f32::consts::PI).sin() * mh * small * 0.12;
                let off = [
                    body[0] - r.sin() * pull + (cap[0] - body[0]) * uncap,
                    body[1] + r.cos() * pull + (cap[1] - body[1]) * uncap,
                ];
                let deg = laid.deg + (laid.cap_deg - laid.deg) * uncap;
                sprite(body, laid.deg, small, hand.body, out);
                sprite(off, deg, small, hand.cap, out);
                return;
            }
            if held {
                let (gw, gh) = slot_ui::hand::glow_size();
                let (sw, sh) = slot_ui::hand::marker_size();
                let (kx, ky) = (gw as f32 / sw as f32, gh as f32 / sh as f32);
                for (at, deg, tex) in [
                    (cap, laid.cap_deg, hand.cap_glow),
                    (rest, laid.deg, hand.body_glow),
                ] {
                    let (w, h) = (mw * small * kx, mh * small * ky);
                    let c = [at[0], at[1] + lift];
                    out.push(Draw::Quad {
                        corners: turned([c[0] - w / 2.0, c[1] - h / 2.0, w, h], c, deg),
                        tex,
                        uv: [0.0, 0.0, 1.0, 1.0],
                        alpha: MARKER_GLOW,
                    });
                }
            }
            sprite([cap[0], cap[1] + lift], laid.cap_deg, small, hand.cap, out);
            sprite([rest[0], rest[1] + lift], laid.deg, small, hand.body, out);
            return;
        };
        let frames = hand.pens.len();
        if frames == 0 {
            return;
        }
        let p = self.write_progress(t0);
        let ink_p = ((p - WRITE_LEAD) / WRITE_SPAN).clamp(0.0, 1.0);
        let at = ink_p * (frames - 1) as f32;
        let lo = at.floor() as usize;
        let hi = (lo + 1).min(frames - 1);
        let fr = at - at.floor();
        let pen = [
            hand.pens[lo][0] + (hand.pens[hi][0] - hand.pens[lo][0]) * fr,
            hand.pens[lo][1] + (hand.pens[hi][1] - hand.pens[lo][1]) * fr,
        ];
        let (label, centre, tilt) = self.label_quad(tex, self.studio_cart_rect());
        let (cw, ch) = hand.cell;
        let flat = [
            label[0] + pen[0] * label[2] / cw as f32,
            label[1] + pen[1] * label[3] / ch as f32,
        ];
        let tip = turned([flat[0], flat[1], 0.0, 0.0], centre, tilt)[0];
        let away = if p < WRITE_LEAD {
            1.0 - p / WRITE_LEAD
        } else if p > WRITE_LEAD + WRITE_SPAN {
            (p - WRITE_LEAD - WRITE_SPAN) / (1.0 - WRITE_LEAD - WRITE_SPAN)
        } else {
            0.0
        };
        let e = away * away * (3.0 - 2.0 * away);
        let r = laid.deg.to_radians();
        let half = laid.len / 2.0;
        let end = [rest[0] - r.sin() * half, rest[1] + r.cos() * half];
        let nib = [
            tip[0] + (end[0] - tip[0]) * e,
            tip[1] + (end[1] - tip[1]) * e,
        ];
        let deg = 24.0 + (laid.deg - 24.0) * e;
        let k = 1.0 + (small - 1.0) * e;
        let r = deg.to_radians();
        let half = mh * k / 2.0;
        let centre = [nib[0] + r.sin() * half, nib[1] - r.cos() * half];
        sprite(cap, laid.cap_deg, small, hand.cap, out);
        sprite(centre, deg, k, hand.body, out);
    }

    pub fn studio_apart(&self) -> f32 {
        let Some(studio) = &self.studio else {
            return 0.0;
        };
        let t = crate::studio_view::tray(self.canvas().w, &studio.cart);
        if t.bottom >= t.slip_h {
            return 0.0;
        }
        crate::studio::slip_shuffle(self.now() as f64 - self.studio_shuffled) * SLIP_SHUFFLE_PX
    }

    fn draw_studio_sheet(&self, out: &mut Vec<Draw>) {
        use crate::studio::{apply_stage, ApplyStage, Screen};
        use crate::studio_view::{tray, TRAY_TOP};
        let Some(studio) = &self.studio else {
            return;
        };
        let t = tray(self.canvas().w, &studio.cart);
        let now = self.now() as f64;
        let picked = match studio.screen {
            Screen::Sheet { at } => studio.sheet.get(at).copied(),
            _ => None,
        };
        let used = self.studio_scene.as_ref().map(|scene| scene.chosen);
        let held = |s: &crate::studio::Slip| {
            Some(s.kind) == picked && !s.moving(now) && self.studio_scene.is_none()
        };
        let slips = || self.studio_slips.iter().filter(|s| Some(s.kind) != used);
        let piled = t.bottom < t.slip_h;
        let since = self.studio_picked.map_or(now, |(_, at)| at);
        let elapsed = now - since;
        let apart = self.studio_apart();
        let dim = self.studio_scene.is_some() || slips().any(held);
        let rest = |out: &mut Vec<Draw>| {
            for slip in slips().filter(|s| !held(s)) {
                let y = TRAY_TOP + slip.y(now);
                self.draw_slip(Some(slip.kind), y, apart, 1.0, out);
                if dim && !slip.moving(now) {
                    out.push(Draw::Rect {
                        x: t.x + apart,
                        y,
                        w: t.slip_w,
                        h: t.slip_h,
                        colour: [0.0, 0.0, 0.0, 0.5],
                    });
                }
            }
        };
        let swapped = !piled || now - self.studio_shuffled >= crate::studio::SLIP_SHUFFLE_MS / 2.0;
        if swapped {
            rest(out);
        }
        for slip in slips().filter(|s| held(s)) {
            let zoom = if piled {
                1.0
            } else {
                crate::studio::slip_zoom(elapsed)
            };
            let (w, h) = (t.slip_w * zoom, t.slip_h * zoom);
            let x = t.x - apart - (w - t.slip_w) / 2.0;
            let y = TRAY_TOP + slip.y(now) - (h - t.slip_h) / 2.0;
            for (grow, colour) in [(6.0, [0.0, 0.0, 0.0, 0.85]), (4.0, [1.0, 1.0, 1.0, 1.0])] {
                out.push(Draw::Rect {
                    x: x - grow,
                    y: y - grow,
                    w: w + 2.0 * grow,
                    h: h + 2.0 * grow,
                    colour,
                });
            }
            self.draw_slip(Some(slip.kind), TRAY_TOP + slip.y(now), -apart, zoom, out);
        }
        if !swapped {
            rest(out);
        }
        if let Some(scene) = &self.studio_scene {
            let (stage, p) = apply_stage(now - scene.started);
            let lifted = !matches!(stage, ApplyStage::Peel | ApplyStage::Toss);
            let kind = (!lifted).then_some(scene.chosen);
            let shift = match stage {
                ApplyStage::Roll => crate::studio::backing_shift(p, self.canvas().w - t.x),
                _ => 0.0,
            };
            self.draw_slip(kind, TRAY_TOP + scene.used_y, shift, 1.0, out);
        }
        let printing = self.studio_slips.iter().find(|s| s.printing(now));
        let travel =
            self.studio_prints as f32 * t.slip_h + printing.map_or(0.0, |s| s.y(now) - s.y1);
        if let Some(liner) = self.studio_liner {
            let period = slot_ui::liner::PIXEL_PERIOD as f32;
            let from = period - travel.rem_euclid(period).round();
            out.push(liner_part([t.x, 0.0, t.slip_w.round(), 24.0], from, liner));
        }
        let (px, pw) = (t.printer_x, t.printer_w);
        out.push(Draw::Rect {
            x: px,
            y: 20.0,
            w: pw,
            h: 34.0,
            colour: [0.0, 0.0, 0.0, 0.45],
        });
        if let Some(body) = self.studio_printer {
            out.push(Draw::Part {
                x: px,
                y: 16.0,
                w: pw,
                h: 32.0,
                tex: body,
                alpha: 1.0,
                uv: {
                        let (sw, sh) = (slot_ui::SLOT_W as f32, slot_ui::SLOT_H as f32);
                        [72.0 / sw, 6.0 / sh, pw / sw, 32.0 / sh]
                    },
            });
        }
        let waiting = !studio.art_ready() && !studio.art_failed;
        let lit = self.studio_slips.iter().any(|s| s.lit(now));
        let colour = match crate::studio::printer_light(lit, waiting, now) {
            crate::studio::Light::Printing => [0.37, 0.88, 0.48, 1.0],
            crate::studio::Light::Waiting => [0.25, 0.55, 1.0, 1.0],
            crate::studio::Light::Off => [0.25, 0.25, 0.25, 1.0],
        };
        out.push(Draw::Rect {
            x: px + pw - 18.0,
            y: 28.0,
            w: 7.0,
            h: 7.0,
            colour,
        });
        self.draw_marker(out);
    }

    fn set_cart_label(&mut self, platform: Platform, stem: &str, label: Option<PathBuf>) {
        for (_, shelf) in self.shelves.iter_mut() {
            for i in 0..shelf.carts.len() {
                let cart = &shelf.carts[i];
                if cart.platform != platform || cart.stem != stem {
                    continue;
                }
                shelf.outdate_face(i);
                shelf.carts[i].label = label.clone();
            }
        }
        self.core_stale = true;
    }

    fn studio_apply(&mut self, kind: crate::studio::LabelKind) -> bool {
        use crate::studio::LabelKind;
        self.finish_studio_write(true);
        let (Some(root), Some(studio)) = (self.root.clone(), self.studio.as_mut()) else {
            return false;
        };
        let cart = studio.cart.clone();
        let art = self.studio_art.as_ref();
        let src = match kind {
            LabelKind::Real => art.and_then(|a| a.real.clone()),
            LabelKind::Logo => art.and_then(|a| a.logo.clone()),
            LabelKind::Existing => match crate::art::make::kept_label(&root, &cart) {
                Ok(kept) => kept,
                Err(_) => return false,
            },
            LabelKind::Hand | LabelKind::Case => None,
        };
        if matches!(kind, LabelKind::Real | LabelKind::Logo) && src.is_none() {
            return false;
        }
        let undo = studio.clone();
        studio.applied(kind);
        self.studio_applied = true;
        let write = std::thread::spawn(move || {
            (cart.label.is_none() || crate::art::make::keep_existing(&root, &cart).is_ok())
                && crate::art::make::apply_label(&root, &cart, src.as_deref()).is_ok()
        });
        self.studio_write = Some((write, Box::new(undo)));
        true
    }

    fn finish_studio_write(&mut self, wait: bool) {
        if !wait
            && self
                .studio_write
                .as_ref()
                .is_some_and(|w| !w.0.is_finished())
        {
            return;
        }
        let Some((write, undo)) = self.studio_write.take() else {
            return;
        };
        if !write.join().unwrap_or(false) {
            self.studio = Some(*undo);
            self.studio_scene = None;
        }
    }

    pub fn close_studio(&mut self) {
        self.finish_studio_write(true);
        let Some(studio) = self.studio.take() else {
            return;
        };
        self.studio_closing = None;
        if self.studio_fetched && self.studio_art.is_none() {
            self.studio_stale += 1;
        }
        let (platform, stem) = (studio.cart.platform, studio.cart.stem.clone());
        if let Some(root) = self.root.clone() {
            let form = slot_store::form_of(studio.shell);
            if form != slot_store::form_of(studio.cart.shell) {
                if let Err(e) = slot_store::cart_form::write(&root, platform, &stem, form) {
                    eprintln!("slot: {}: {e}", slot_store::CART_FORM_FILE);
                }
            } else if studio.shell != studio.cart.shell {
                let _ = slot_store::cart_shell::write_choice(&root, &stem, studio.shell.as_ref());
            }
            if let Some(front) = studio.fronts.chosen() {
                if let Err(e) = crate::art::front_choices::wear(&root, &studio.cart, front) {
                    eprintln!("slot: the front of a box: {e}");
                }
                self.reface(&stem);
            }
            if self.studio_applied {
                self.set_cart_label(platform, &stem, worn_label(&root, &studio.cart));
            }
            if studio.recolored() && studio.wearing_text() {
                let mut edited = studio.cart.clone();
                edited.shell = studio.shell;
                let png = studio
                    .ground
                    .map(|c| crate::art::make::text_label(&edited, c));
                let _ = match &png {
                    Some(png) => crate::art::make::relabel(&root, &studio.cart, png),
                    None => crate::art::make::apply_label(&root, &studio.cart, None),
                };
                self.set_cart_label(platform, &stem, worn_label(&root, &studio.cart));
                let _ = std::fs::remove_dir_all(root.join(crate::art::make::STUDIO_CACHE));
            } else if studio.recolored() {
                self.art_pending += 1;
                self.studio_saving = Some(stem.clone());
                self.art_jobs.ask(ArtJob::StudioClose {
                    cart: studio.cart.clone(),
                    ground: studio.ground,
                    look: self.studio_art.as_ref().and_then(|a| a.look.clone()),
                });
            } else {
                let _ = std::fs::remove_dir_all(root.join(crate::art::make::STUDIO_CACHE));
            }
        }
        if studio.shell != studio.cart.shell {
            self.set_cart_shell(platform, &stem, studio.shell);
        }
    }

    fn studio_input(&mut self, action: Action) {
        let Action::GbaDown(btn) = action else {
            return;
        };
        if self.studio_scene.is_some() || self.studio_closing.is_some() {
            return;
        }
        let now = self.now();
        let (last, at, run) = self.studio_repeat;
        let run = if last == Some(btn) && now.saturating_sub(at) < 300 {
            run + 1
        } else {
            0
        };
        self.studio_repeat = (Some(btn), now, run);
        let Some(studio) = &mut self.studio else {
            return;
        };
        if matches!(studio.screen, crate::studio::Screen::Custom { .. })
            && matches!(btn, Btn::Left | Btn::Right)
        {
            let step = if run > 8 { 5 } else { 1 };
            return studio.nudge(if btn == Btn::Left { -step } else { step });
        }
        let was = studio.wearing;
        let used_y = match studio.screen {
            crate::studio::Screen::Sheet { at } => {
                let picked = studio.sheet.get(at).copied();
                let slip = self.studio_slips.iter().find(|s| Some(s.kind) == picked);
                let resting = slip.filter(|s| !s.moving(now as f64));
                let marker = picked == Some(crate::studio::LabelKind::Hand);
                if btn == Btn::A && resting.is_none() && !marker {
                    return;
                }
                resting.map_or(0.0, |s| s.y1)
            }
            _ => 0.0,
        };
        let from = studio.screen;
        let effect = studio.press(btn);
        // It goes back to the shelf at the size it has there now.
        if !studio.forms().is_empty() {
            self.studio_from = crate::studio_view::shelf_rect(Canvas::of(self.panel), &studio.shaped());
        }
        if let (crate::studio::Screen::Sheet { at: a }, crate::studio::Screen::Sheet { at: b }) =
            (from, studio.screen)
        {
            if a != b && effect.is_none() {
                self.studio_shuffled = now as f64;
            }
        }
        match effect {
            Some(crate::studio::Effect::Close) => self.studio_closing = Some(now),
            Some(crate::studio::Effect::Fetch) if !self.studio_fetched => self.fetch_studio_art(),
            Some(crate::studio::Effect::Write) => self.studio_writing = Some(now as f64),
            Some(crate::studio::Effect::Apply(kind)) if self.studio_apply(kind) => {
                self.studio_scene = Some(crate::studio::ApplyScene {
                    chosen: kind,
                    was,
                    used_y,
                    started: now as f64,
                });
            }
            _ => {}
        }
    }

    pub fn set_art_jobs(&mut self, jobs: Box<dyn ArtJobs>) {
        self.art_jobs = jobs;
    }

    pub fn set_romm_jobs(&mut self, jobs: Box<dyn RommJobs>) {
        self.romm_jobs = jobs;
        if self.romm.paired() {
            self.romm_jobs.ask(RommJob::Start(self.romm.clone()));
        }
    }

    pub fn fetch_art(&self) -> Option<&FetchArt> {
        self.fetch_art.as_ref()
    }

    pub fn fetch_landed(&self) -> &[ArtLanded] {
        &self.fetch_landed
    }

    pub fn open_fetch_art(&mut self) {
        self.open_fetch_art_for(false);
    }

    /// The fetch screen, for the games with no picture or, `replace`, for every game: its
    /// count says how many pictures A will write over.
    pub fn open_fetch_art_for(&mut self, replace: bool) {
        let missing = self.root.as_deref().map_or(0, |r| {
            crate::art::rom::art_targets(r, replace).len()
                + crate::art::covers::targets(r, replace).len()
        });
        self.fetch_art = Some(FetchArt::Choice {
            pick: ArtKind::Real,
            missing,
            replace,
        });
    }

    #[cfg(feature = "nds")]
    fn open_fetch_box_art(&mut self) {
        if self.link_active() {
            return;
        }
        self.art_pending += 1;
        self.hold_wifi();
        self.art_jobs.ask(ArtJob::FetchBoxArt);
        self.fetch_art = Some(FetchArt::Running(ArtRun::boxes()));
    }

    fn cancel_fetch_art(&mut self) {
        if let Some(FetchArt::Running(run)) = &mut self.fetch_art {
            if !run.stopping {
                self.art_jobs.ask(ArtJob::Cancel);
                let rest = run.stop();
                self.fetch_landed.extend(rest);
            }
        }
    }

    fn fetch_art_input(&mut self, action: Action) {
        let Action::GbaDown(btn) = action else {
            return;
        };
        match (&mut self.fetch_art, btn) {
            (Some(FetchArt::Choice { pick, .. }), Btn::Left | Btn::Right) => {
                *pick = match pick {
                    ArtKind::Real => ArtKind::Logo,
                    ArtKind::Logo => ArtKind::Real,
                };
            }
            (Some(FetchArt::Choice { pick, replace, .. }), Btn::A) => {
                let (kind, replace) = (*pick, *replace);
                self.art_pending += 1;
                self.hold_wifi();
                self.art_jobs.ask(match replace {
                    true => ArtJob::ReplaceAll(kind),
                    false => ArtJob::FetchMissing(kind),
                });
                self.fetch_art = Some(FetchArt::Running(ArtRun::new(kind)));
            }
            (Some(FetchArt::Choice { .. }), Btn::B) => self.fetch_art = None,
            (Some(FetchArt::Running(_)), Btn::B) => self.cancel_fetch_art(),
            (Some(FetchArt::Running(run)), Btn::X)
                if run.scene.is_some() && !run.stopping && !run.skipping =>
            {
                let rest = run.skip();
                self.fetch_landed.extend(rest);
            }
            (Some(FetchArt::Summary { .. }), Btn::A | Btn::B) => self.fetch_art = None,
            _ => {}
        }
    }

    pub fn art_busy(&self) -> bool {
        self.art_pending > 0
    }

    pub fn require_fetch_faces(&mut self) {
        self.fetch_faces_required = true;
    }

    pub fn fetch_wanted(&self) -> Vec<ArtLanded> {
        if let Some(FetchArt::Summary { featured, .. }) = &self.fetch_art {
            return featured.iter().cloned().collect();
        }
        let Some(FetchArt::Running(run)) = &self.fetch_art else {
            return Vec::new();
        };
        if let Some((cart, _)) = &run.closing {
            return vec![cart.clone()];
        }
        if run.skipping {
            return Vec::new();
        }
        run.scene
            .iter()
            .map(|s| s.cart.clone())
            .chain(run.queue.iter().cloned())
            .take(2)
            .collect()
    }

    pub fn fetch_cart(&self, platform: Platform, stem: &str) -> Option<Cart> {
        self.carts()
            .find(|c| c.platform == platform && c.stem == stem)
            .cloned()
    }

    pub fn set_fetch_tex(&mut self, platform: Platform, stem: &str, tex: FetchTex) {
        let wanted = self.fetch_wanted();
        self.fetch_tex
            .retain(|(p, s, _)| wanted.iter().any(|l| l.platform == *p && l.stem == *s));
        self.fetch_tex
            .retain(|(p, s, _)| !(*p == platform && s == stem));
        self.fetch_tex.push((platform, stem.to_string(), tex));
    }

    pub fn set_fetch_example_tex(&mut self, tex: [(TexId, u32, u32); 2]) {
        self.fetch_example_tex = Some(tex);
    }

    pub fn fetch_can_skip(&self) -> bool {
        matches!(
            &self.fetch_art,
            Some(FetchArt::Running(r)) if r.scene.is_some() && !r.skipping && !r.stopping
        )
    }

    pub fn fetch_featured_ready(&self) -> bool {
        match &self.fetch_art {
            Some(FetchArt::Summary {
                featured: Some(cart),
                ..
            }) => self
                .fetch_tex
                .iter()
                .any(|(p, s, _)| *p == cart.platform && *s == cart.stem),
            _ => false,
        }
    }

    pub fn fetch_examples_ready(&self) -> bool {
        self.fetch_example_tex.is_some()
    }

    pub fn set_fetch_legends(&mut self, legends: [[(TexId, u32); 6]; 2]) {
        self.fetch_legends = Some(legends);
    }

    pub fn set_fetch_text(&mut self, text: Vec<(TexId, u32, u32)>) {
        self.fetch_text = text;
    }

    pub fn set_fetch_paper(&mut self, tex: TexId) {
        self.fetch_paper = Some(tex);
    }

    pub fn fetch_art_lines(&self) -> Vec<String> {
        let carts = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 cart {one}"),
            n => format!("{n} carts {many}"),
        };
        match &self.fetch_art {
            None => Vec::new(),
            Some(FetchArt::Choice {
                missing, replace, ..
            }) => vec![
                match replace {
                    true => "Replace All Art".into(),
                    false => "Fetch Missing Art".into(),
                },
                match replace {
                    true => carts(*missing, "will be redone", "will be redone"),
                    false => carts(*missing, "has no art", "have no art"),
                },
                "Real Label".into(),
                "Logo Only".into(),
            ],
            Some(FetchArt::Running(run)) if run.boxes => match (run.stopping, run.counted) {
                (true, _) => vec!["Stopping".into()],
                (false, true) => vec![
                    "Fetching Box Art".into(),
                    format!("{} of {}", run.landed + run.missed.len(), run.total),
                ],
                (false, false) if !self.wifi_up() => vec!["Connecting to Wi-Fi".into()],
                (false, false) => vec!["Fetching Box Art".into()],
            },
            Some(FetchArt::Running(run)) => match &run.scene {
                None if (run.skipping || run.closing.is_some()) && !run.stopping => vec![
                    "Applying Labels".into(),
                    format!("{} of {}", run.landed + run.missed.len(), run.total),
                ],
                Some(scene) => vec![
                    "Applying Labels".into(),
                    self.fetch_cart(scene.cart.platform, &scene.cart.stem)
                        .map_or_else(|| slot_ui::clean_label(&scene.cart.stem), |cart| slot_ui::label_text(&cart)),
                    format!("{} of {}", scene.number, run.total.max(scene.number)),
                ],
                None if run.stopping => vec!["Stopping".into()],
                None if !run.counted && !self.wifi_up() => vec!["Connecting to Wi-Fi".into()],
                None => vec!["Fetching Art".into()],
            },
            Some(FetchArt::Summary {
                stopped,
                landed,
                missed,
                failed,
                cheats,
                ..
            }) => {
                let heading = match failed {
                    Some(UpdateFail::Offline | UpdateFail::NoWifi) => "Wi-Fi Lost",
                    Some(UpdateFail::Clock) => "Clock Not Set",
                    Some(_) => "Stopped",
                    None if *stopped => "Stopped",
                    None => "All Done",
                };
                let mut lines = vec![heading.into(), "Added".into(), landed.to_string()];
                if !missed.is_empty() {
                    lines.push("No Art Found".into());
                    lines.push(missed.len().to_string());
                }
                if *cheats > 0 {
                    lines.push("Cheats Added".into());
                    lines.push(cheats.to_string());
                }
                lines
            }
        }
    }

    fn draw_fetch_text(&self, line: usize, cx: f32, y: f32, out: &mut Vec<Draw>) {
        let Some(&(tex, w, h)) = self.fetch_text.get(line) else {
            return;
        };
        out.push(Draw::Tex {
            x: (cx - w as f32 / 2.0).floor(),
            y: y.round(),
            w: w as f32,
            h: h as f32,
            tex,
            alpha: 1.0,
        });
    }

    fn draw_fetch_progress(&self, done: usize, total: usize, out: &mut Vec<Draw>) {
        const BAR_W: f32 = 420.0;
        const BAR_H: f32 = 14.0;
        const LINE_H: f32 = 40.0;
        const GAP: f32 = 18.0;
        let mid = self.canvas().w / 2.0;
        let room = self.canvas().h - MOUTH_H;
        let top = ((room - (2.0 * LINE_H + BAR_H + 2.0 * GAP)) / 2.0).floor();
        let (x, y) = ((mid - BAR_W / 2.0).floor(), top + LINE_H + GAP);
        self.draw_fetch_text(0, mid, top, out);
        out.push(Draw::Rect {
            x,
            y,
            w: BAR_W,
            h: BAR_H,
            colour: [1.0, 1.0, 1.0, 0.2],
        });
        let filled = done.min(total) as f32 / total.max(1) as f32;
        if filled > 0.0 {
            out.push(Draw::Rect {
                x,
                y,
                w: BAR_W * filled,
                h: BAR_H,
                colour: [1.0, 1.0, 1.0, 1.0],
            });
        }
        self.draw_fetch_text(1, mid, y + BAR_H + GAP, out);
    }

    fn draw_fetch_art(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        slot_ui::draw_menu_ground(canvas, self.menu_ground(), out);
        let mid = canvas.w / 2.0;
        let legend = match &self.fetch_art {
            Some(FetchArt::Choice { pick, .. }) => {
                self.draw_fetch_text(0, mid, 26.0, out);
                self.draw_fetch_choice(*pick, out);
                0
            }
            Some(FetchArt::Running(run)) => {
                match run.scene.as_ref() {
                    None if run.boxes && run.counted && !run.stopping => {
                        let done = run.landed + run.missed.len();
                        self.draw_fetch_progress(done, run.total, out);
                    }
                    None if (run.skipping || run.closing.is_some()) && !run.stopping => {
                        let done = run.landed + run.missed.len();
                        self.draw_fetch_progress(done, run.total, out);
                    }
                    Some(scene) => {
                        self.draw_fetch_scene(scene, out);
                        self.draw_fetch_text(0, mid, 26.0, out);
                        self.draw_fetch_text(
                            1,
                            mid,
                            slot_ui::slot_name_y(self.canvas()) - 30.0,
                            out,
                        );
                        self.draw_fetch_text(2, mid, slot_ui::slot_name_y(self.canvas()), out);
                    }
                    None => {
                        let lines = self.fetch_text.len().min(2) as f32;
                        let top = ((self.canvas().h - MOUTH_H - 40.0 * lines) / 2.0).floor();
                        self.draw_fetch_text(0, mid, top, out);
                        self.draw_fetch_text(1, mid, top + 40.0, out);
                    }
                }
                2
            }
            Some(FetchArt::Summary { featured, .. }) => {
                self.draw_fetch_summary(featured.as_ref(), out);
                3
            }
            None => return,
        };
        draw_empty_slot(canvas, self.slot_faces, out);
        if let Some(legends) = self.fetch_legends {
            let legends = legends[usize::from(self.light())];
            self.draw_side_legend(legends[legend], false, self.legend_y(), out);
            if legend == 0 {
                self.draw_side_legend(legends[5], true, self.legend_y(), out);
            }
            if self.fetch_can_skip() {
                self.draw_side_legend(legends[4], true, self.legend_y(), out);
            }
        }
    }

    fn draw_fetch_summary(&self, featured: Option<&ArtLanded>, out: &mut Vec<Draw>) {
        const MARGIN: f32 = 44.0;
        const COLUMN: f32 = 288.0;
        const ROW: f32 = 40.0;
        let ground = self.canvas().h - MOUTH_H;
        let canvas_w = self.canvas().w;
        let (left, right) = match featured {
            Some(_) => (MARGIN + COLUMN + 40.0, canvas_w - MARGIN),
            None => (canvas_w / 2.0 - 152.0, canvas_w / 2.0 + 152.0),
        };
        let tex = featured.and_then(|cart| {
            self.fetch_tex
                .iter()
                .find(|(p, s, _)| *p == cart.platform && *s == cart.stem)
        });
        if let Some((_, _, tex)) = tex {
            let scale = (COLUMN / tex.w as f32).min(300.0 / tex.h as f32);
            let (w, h) = (tex.w as f32 * scale, tex.h as f32 * scale);
            let (x, y) = (MARGIN + (COLUMN - w) / 2.0, ((ground - h) / 2.0).floor());
            for under in tex.under.into_iter().flatten() {
                out.push(Draw::Tex {
                    x,
                    y,
                    w,
                    h,
                    tex: under,
                    alpha: 1.0,
                });
            }
            out.push(Draw::Tex {
                x,
                y,
                w,
                h,
                tex: tex.done,
                alpha: 1.0,
            });
        }
        let rows = (self.fetch_text.len().saturating_sub(1) / 2) as f32;
        let block = 64.0 + rows * ROW;
        let top = ((ground - block) / 2.0).floor();
        self.draw_fetch_text(0, (left + right) / 2.0, top, out);
        for row in 0..rows as usize {
            let y = top + 64.0 + row as f32 * ROW;
            if let Some(&(tex, w, h)) = self.fetch_text.get(1 + row * 2) {
                out.push(Draw::Tex {
                    x: left,
                    y,
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 1.0,
                });
            }
            if let Some(&(tex, w, h)) = self.fetch_text.get(2 + row * 2) {
                out.push(Draw::Tex {
                    x: right - w as f32,
                    y,
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 1.0,
                });
            }
        }
    }

    fn draw_fetch_choice(&self, pick: ArtKind, out: &mut Vec<Draw>) {
        const SCALE: f32 = 0.8;
        const TOP: f32 = 150.0;
        const CART: (u32, u32) = (360, 212);
        // The names and the pad do not wait for the carts, made in the background.
        let faces = self.fetch_example_tex;
        let (w, h) = faces.map_or(CART, |[(_, w, h), _]| (w, h));
        let (w, h) = (w as f32 * SCALE, h as f32 * SCALE);
        self.draw_fetch_text(1, self.canvas().w / 2.0, 72.0, out);
        let [left, right] = crate::fetch_art::choice_xs(self.canvas().w);
        for (i, (x, kind)) in [(left, ArtKind::Real), (right, ArtKind::Logo)]
            .into_iter()
            .enumerate()
        {
            let on = kind == pick;
            let y = if on { TOP - 10.0 } else { TOP };
            if let Some(faces) = faces {
                out.push(Draw::Tex {
                    x,
                    y,
                    w,
                    h,
                    tex: faces[i].0,
                    alpha: if on { 1.0 } else { 0.6 },
                });
            }
            self.draw_fetch_text(2 + i, x + w / 2.0, TOP + h + 16.0, out);
        }
        // The pad that picks, level with the two names and between them.
        let (Some(legends), Some(&(_, _, name_h))) = (self.fetch_legends, self.fetch_text.get(2))
        else {
            return;
        };
        let (tex, w) = legends[usize::from(self.light())][1];
        let name_y = TOP + h + 16.0;
        out.push(Draw::Tex {
            x: self.canvas().centred(w as f32).round(),
            y: (name_y + name_h as f32 / 2.0 - slot_ui::LEGEND_INK_MID).round(),
            w: w as f32,
            h: MOUTH_H,
            tex,
            alpha: 1.0,
        });
    }

    fn draw_fetch_scene(&self, scene: &ArtScene, out: &mut Vec<Draw>) {
        let Some((_, _, tex)) = self
            .fetch_tex
            .iter()
            .find(|(p, s, _)| *p == scene.cart.platform && *s == scene.cart.stem)
        else {
            return;
        };
        let (scale, well) = match scene.cart.platform {
            Platform::Gba | Platform::Gbav => (
                1.0,
                [
                    slot_ui::LABEL_X,
                    slot_ui::LABEL_Y,
                    slot_ui::LABEL_W,
                    slot_ui::LABEL_H,
                ],
            ),
            #[cfg(feature = "nds")]
            Platform::Nds => (
                1.0,
                [
                    slot_ui::DS_LABEL_X,
                    slot_ui::DS_LABEL_Y,
                    slot_ui::DS_LABEL_W,
                    slot_ui::DS_LABEL_H,
                ],
            ),
            Platform::Gb => (
                0.72,
                [
                    slot_ui::GB_LABEL_X,
                    slot_ui::GB_LABEL_Y,
                    slot_ui::GB_LABEL_W,
                    slot_ui::GB_LABEL_H,
                ],
            ),
            Platform::Gbc => (
                0.72,
                [
                    slot_ui::GBC_LABEL_X,
                    slot_ui::GBC_LABEL_Y,
                    slot_ui::GBC_LABEL_W,
                    slot_ui::GBC_LABEL_H,
                ],
            ),
            Platform::Ps1 | Platform::Dc => (1.0, [0, 0, slot_ui::DISC_W, slot_ui::DISC_H]),
            Platform::Port | Platform::Tic80 => (1.0, slot_ui::CASE_WELL.into()),
            Platform::Psp => (
                1.0,
                [
                    slot_ui::UMD_LABEL_X,
                    slot_ui::UMD_LABEL_Y,
                    slot_ui::UMD_LABEL_W,
                    slot_ui::UMD_LABEL_H,
                ],
            ),
            Platform::Nes | Platform::Snes | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo => {
                let cart = self.fetch_cart(scene.cart.platform, &scene.cart.stem);
                let cart = cart.map(|c| Cart { label: Some(scene.cart.path.clone()), ..c });
                let named = || slot_ui::home_pick(scene.cart.platform, &scene.cart.stem).map(|(m, ..)| m);
                let mould = cart.and_then(|c| slot_ui::home_mould_of(&c)).or_else(named);
                let mould = mould.unwrap_or(slot_ui::HomeMould::Nes);
                let ((w, h), (x, y, lw, lh)) = (mould.size(), mould.label());
                (if h > w { 0.72 } else { 1.0 }, [x, y, lw, lh])
            }
        };
        let (fw, fh) = (tex.w as f32, tex.h as f32);
        let (w, h) = (fw * scale, fh * scale);
        let x = ((self.canvas().w - w) / 2.0).floor();
        let y = ((self.canvas().h - MOUTH_H - h) / 2.0).floor();
        let rect = [
            x + well[0] as f32 * scale,
            y + well[1] as f32 * scale,
            well[2] as f32 * scale,
            well[3] as f32 * scale,
        ];
        let under = tex.under;
        let face = |t: TexId, dx: f32, alpha: f32, out: &mut Vec<Draw>| {
            for u in under.into_iter().flatten() {
                out.push(Draw::Tex {
                    x: x + dx,
                    y,
                    w,
                    h,
                    tex: u,
                    alpha,
                });
            }
            out.push(Draw::Tex {
                x: x + dx,
                y,
                w,
                h,
                tex: t,
                alpha,
            })
        };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let (stage, p) = stage_at(self.now() as f64 - scene.started_ms);
        let sticker = |t: TexId,
                       flat: f32,
                       curl: f32,
                       pose: slot_ui::sticker_curl::Pose,
                       out: &mut Vec<Draw>| {
            let focus = [self.canvas().w / 2.0, 240.0];
            for strip in slot_ui::sticker_curl::strips(rect, flat, curl, &pose, focus) {
                let (tex, uv) = match (strip.back, self.fetch_paper) {
                    (true, Some(paper)) => (paper, [0.0, 0.0, 1.0, 1.0]),
                    _ => (
                        t,
                        [
                            (well[0] as f32 + strip.uv[0] * well[2] as f32) / fw,
                            well[1] as f32 / fh,
                            strip.uv[2] * well[2] as f32 / fw,
                            well[3] as f32 / fh,
                        ],
                    ),
                };
                out.push(Draw::Quad {
                    corners: strip.corners,
                    tex,
                    uv,
                    alpha: 1.0,
                });
            }
        };
        let rest = slot_ui::sticker_curl::Pose::REST;
        let base = if tex.inked { tex.title } else { tex.bare };
        match stage {
            Stage::Arrive => face(tex.title, -40.0 * (1.0 - p), p, out),
            Stage::Hold => face(tex.title, 0.0, 1.0, out),
            Stage::Peel | Stage::Toss if tex.inked => face(tex.title, 0.0, 1.0, out),
            Stage::Peel => {
                face(tex.bare, 0.0, 1.0, out);
                let q = p * p;
                sticker(tex.title, 1.0 - q, lerp(150.0, 420.0, q), rest, out);
            }
            Stage::Toss => {
                face(tex.bare, 0.0, 1.0, out);
                let (q, arc) = (p * p, (p * std::f32::consts::PI).sin());
                let pose = slot_ui::sticker_curl::Pose {
                    x: -600.0 * q,
                    y: -70.0 * q - 60.0 * arc,
                    z: 140.0 * arc,
                    turn_deg: -28.0 * q,
                    scale: 1.0,
                };
                sticker(tex.title, 0.0, 420.0, pose, out);
            }
            Stage::Fly => {
                face(base, 0.0, 1.0, out);
                let e = 1.0 - (1.0 - p).powi(3);
                let pose = slot_ui::sticker_curl::Pose {
                    x: lerp(680.0, 0.0, e),
                    y: lerp(-120.0, 0.0, e),
                    z: lerp(160.0, 0.0, e),
                    turn_deg: lerp(12.0, 0.0, e),
                    scale: 1.0,
                };
                sticker(tex.done, 0.0, 150.0, pose, out);
            }
            Stage::Roll => {
                face(base, 0.0, 1.0, out);
                sticker(tex.done, p, 150.0, rest, out);
            }
            Stage::Rest => face(tex.done, 0.0, 1.0, out),
            Stage::Leave => face(tex.done, 0.0, 1.0 - p, out),
        }
    }

    pub fn cart_shells(
        &self,
        platform: Platform,
        stem: &str,
    ) -> Vec<Option<slot_store::ShellChoice>> {
        self.shelves
            .iter()
            .flat_map(|(_, shelf)| shelf.carts.iter())
            .filter(|c| c.platform == platform && c.stem == stem)
            .map(|c| c.shell)
            .collect()
    }

    pub fn set_cart_shell(
        &mut self,
        platform: Platform,
        stem: &str,
        shell: Option<slot_store::ShellChoice>,
    ) {
        for (_, shelf) in self.shelves.iter_mut() {
            for i in 0..shelf.carts.len() {
                let cart = &shelf.carts[i];
                if cart.platform != platform || cart.stem != stem {
                    continue;
                }
                shelf.outdate_face(i);
                shelf.carts[i].shell = shell;
            }
        }
        self.core_stale = true;
    }

    pub fn cart_labels(&self, platform: Platform, stem: &str) -> Vec<Option<PathBuf>> {
        self.shelves
            .iter()
            .flat_map(|(_, shelf)| shelf.carts.iter())
            .filter(|c| c.platform == platform && c.stem == stem)
            .map(|c| c.label.clone())
            .collect()
    }

    fn relabel_landed(&mut self) {
        while self.fetch_relabeled < self.fetch_landed.len() {
            let landed = self.fetch_landed[self.fetch_relabeled].clone();
            self.fetch_relabeled += 1;
            for (_, shelf) in self.shelves.iter_mut() {
                for i in 0..shelf.carts.len() {
                    let cart = &shelf.carts[i];
                    if cart.platform != landed.platform || cart.stem != landed.stem {
                        continue;
                    }
                    shelf.outdate_face(i);
                    shelf.carts[i].label = Some(landed.path.clone());
                }
            }
            self.core_stale = true;
        }
    }

    fn take_art_events(&mut self) {
        self.steer_wifi();
        let now = self.now() as f64;
        if self
            .studio_scene
            .as_ref()
            .is_some_and(|s| now - s.started >= crate::studio::APPLY_MS)
        {
            self.studio_scene = None;
        }
        if self
            .studio_closing
            .is_some_and(|at| now - at as f64 >= STUDIO_SLIDE_MS as f64)
        {
            self.close_studio();
        }
        self.finish_studio_write(false);
        self.tick_tray(now);
        if self.fetch_art.is_none() {
            self.relabel_landed();
        }
        while let Some(event) = self.art_jobs.take() {
            if matches!(
                event,
                ArtEvent::Done { .. }
                    | ArtEvent::Failed(_)
                    | ArtEvent::StudioArt(_)
                    | ArtEvent::StudioSaved(_)
            ) {
                self.art_pending = self.art_pending.saturating_sub(1);
            }
            if let ArtEvent::BoxLanded { stem, platform } = &event {
                if slot_ui::disc_case(*platform) {
                    self.reface(stem);
                }
            }
            match (&mut self.fetch_art, event) {
                (_, ArtEvent::StudioSaved(stem)) => {
                    self.studio_saving = None;
                    self.reface(&stem);
                }
                (_, ArtEvent::StudioArt(_)) if self.studio_stale > 0 => self.studio_stale -= 1,
                (_, ArtEvent::StudioArt(art)) => {
                    if let Some(studio) = &mut self.studio {
                        if studio.cart.stem == art.stem {
                            studio.art_arrived(art.real.is_some(), art.logo.is_some());
                            studio.art_failed = art.failed.is_some();
                            studio.duplicates = art.duplicates;
                            if !art.fronts.is_empty() {
                                studio.fronts.arrived(art.fronts.clone());
                            }
                            if let Some(ground) = art.logo_worn {
                                studio.adopt_logo(ground);
                            }
                            if art.wheel.is_some() {
                                studio.wheel_arrived();
                            }
                            self.studio_art = Some(art);
                        }
                    }
                }
                (Some(FetchArt::Running(run)), event) => run.event(event),
                _ => {}
            }
        }
        let now = self.now() as f64;
        let playable: Vec<(Platform, String)> = match &self.fetch_art {
            Some(FetchArt::Running(run)) if !run.queue.is_empty() => {
                self.carts().map(|c| (c.platform, c.stem.clone())).collect()
            }
            _ => Vec::new(),
        };
        let Some(FetchArt::Running(run)) = &mut self.fetch_art else {
            return;
        };
        let unplayable = run.drop_unplayable(&|l: &ArtLanded| {
            playable
                .iter()
                .any(|(p, s)| *p == l.platform && *s == l.stem)
        });
        self.fetch_landed.extend(unplayable);
        let Some(FetchArt::Running(run)) = &mut self.fetch_art else {
            return;
        };
        let required = self.fetch_faces_required;
        let ready: Vec<(Platform, String)> = self
            .fetch_tex
            .iter()
            .map(|(p, s, _)| (*p, s.clone()))
            .collect();
        let done = run.tick(now, &|l: &ArtLanded| {
            !required || ready.iter().any(|(p, s)| *p == l.platform && *s == l.stem)
        });
        let built = |l: &ArtLanded| ready.iter().any(|(p, s)| *p == l.platform && *s == l.stem);
        if run.over() && run.closing.is_none() {
            let shown: Vec<&ArtLanded> = run.carts.iter().filter(|l| built(l)).collect();
            let picked = match shown.is_empty() {
                true => run.carts.get(now as usize % run.carts.len().max(1)),
                false => shown.get(now as usize % shown.len()).copied(),
            };
            run.closing = picked.cloned().map(|cart| (cart, now));
        }
        let waiting = run
            .closing
            .as_ref()
            .is_some_and(|(cart, since)| required && !built(cart) && now - since < SUMMARY_WAIT_MS);
        let over = (run.over() && !waiting).then(|| FetchArt::Summary {
            featured: run.closing.as_ref().map(|(cart, _)| cart.clone()),
            stopped: run.stopping,
            landed: run.landed,
            missed: run.missed.clone(),
            failed: run.failed.clone(),
            cheats: run.cheats,
        });
        self.fetch_landed.extend(done);
        if let Some(summary) = over {
            self.fetch_art = Some(summary);
        }
    }

    pub fn restart_chord(&self) -> bool {
        matches!(self.phase, Phase::About) && self.update.is_none()
    }

    pub fn update_offered(&self) -> bool {
        !self.update_busy && !self.art_busy() && !self.link_active()
    }

    fn has_saved(&self) -> bool {
        match &self.wifi {
            Some((w, _, _)) => !w.snapshot().saved.is_empty(),
            None => self.wifi_configured(),
        }
    }

    fn server_allowed(&self) -> bool {
        self.root.is_some() && self.seated_cart().is_none() && !self.link_active()
    }

    fn open_server(&mut self) {
        let Some(root) = self.root.clone().filter(|_| self.server_allowed()) else {
            return;
        };
        // A game still being written would land over what the page puts there.
        self.finish_writes();
        self.settle_habits();
        if self.held_saves.is_empty() {
            // An eject the card refused left the game seated there; all of it landed since.
            self.state.cart = None;
            self.state.cart_platform = None;
        }
        self.persist();
        crate::server::saves_held(&root, self.still_to_write());
        crate::server::forget_followed(&root);
        crate::server::collections_named(&root);
        self.server = Some(ServerSession::open(root, self.server_net.clone()));
    }

    fn server_input(&mut self, action: Action) {
        let now = self.now();
        match (action, &mut self.server) {
            (Action::GbaDown(Btn::B), Some(server)) => server.stop(now),
            (Action::GbaDown(Btn::A), Some(server)) => server.skip(now),
            _ => {}
        }
    }

    fn step_server(&mut self) {
        let now = self.now();
        let still_to_write = self.still_to_write();
        let Some(server) = &mut self.server else {
            return;
        };
        if let Some(root) = &self.root {
            crate::server::saves_held(root, still_to_write);
        }
        server.poll(now);
        self.print_cues.extend(server.cues(now));
        if !server.finished(now) {
            return;
        }
        let failed = server.failed();
        let hurried = server.hurried();
        let rescan = server.take_rescan();
        self.server = None;
        self.reload_server_edits();
        let settings_came = self.root.as_ref().is_some_and(|root| {
            let memory = crate::bag_reload::Memory {
                state: &mut self.state,
                statuses: &mut self.statuses,
                collections: &mut self.collections,
                visibility: &mut self.visibility,
                controls: &mut self.controls,
                shortcuts: &mut self.shortcuts,
                carousel: &mut self.carousel,
                screens: &mut self.game_screens,
                profiles: &mut self.profiles,
            };
            crate::bag_reload::read_again(root, memory)
        });
        if let Some(root) = &self.root {
            self.gifts = crate::romm::Gifts::load(root);
            // The page may have renamed or removed games in it.
            self.habits.read(root, &self.state.recents);
        }
        match rescan {
            Some(rescan) => {
                self.adopt_rescan(rescan.carts);
                if !hurried {
                    self.stale_labels = rescan.stale;
                }
            }
            None => {
                self.restock_recents();
                self.restock_favorites();
                self.restock_all_games();
                self.install_collections();
            }
        }
        // A bag may bring another order.
        self.arrange_shelves();
        if self.powering_off {
            self.remember_shelf();
        }
        self.persist();
        self.bag_start.ask(settings_came);
        self.start_for_bag(!hurried);
        if failed {
            self.set_update(Some(UpdateState::Notice(NetNotice::ServerFailed)));
        }
    }

    fn idle_tv_eligible(&self) -> bool {
        self.state.shelf_tv
            && self.idle_on_shelf()
            && self.invite.is_none()
            && self.input_context() == slot_input::Context::Shelf
            && !self.shutting_down()
    }

    /// Nothing open over the shelf that a new start would lose.
    fn idle_on_shelf(&self) -> bool {
        self.on_shelf()
            && self.save_question.is_none()
            && self.first_step.is_none()
            && !self.mystery_shown()
            && self.server.is_none()
            && self.update.is_none()
            && self.game_menu.is_none()
            && self.core_picker.is_none()
            && self.keyboard.is_none()
            && self.fetch_art.is_none()
            && self.studio.is_none()
            && self.edit.is_none()
    }

    fn start_for_bag(&mut self, calm: bool) {
        let calm = calm && !self.shutting_down() && !self.relaunching && !self.still_to_write();
        if self.bag_start.take(calm) {
            self.relaunch_for_faces();
            self.bag_start.ask(!self.relaunching);
        }
    }

    fn abandon_server(&mut self) {
        let now = self.now();
        if let Some(server) = &mut self.server {
            server.abandon(now);
        }
    }

    pub fn end_server(&mut self) {
        self.abandon_server();
        while self.server.is_some() {
            self.step_server();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn reload_server_edits(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        crate::server::follow_lists(root, &mut self.state);
        // Not persist: it would put back the game in the slot as it was before the page.
        let [recents, favorites, finished] = self.state.write_refused_lists(root);
        let disk = read_slot_state(root);
        if recents {
            self.state.recents = disk.recents;
            self.state.unread.recents = disk.unread.recents;
            self.state.known.recents = disk.known.recents;
        }
        if favorites {
            self.state.favorites = disk.favorites;
            self.state.unread.favorites = disk.unread.favorites;
            self.state.known.favorites = disk.known.favorites;
        }
        if finished {
            self.state.finished = disk.finished;
            self.state.unread.finished = disk.unread.finished;
            self.state.known.finished = disk.known.finished;
        }
        self.gamebit_theme_revision = self.gamebit_theme_revision.wrapping_add(1);
        self.state.menu_colors = disk.menu_colors;
        self.game_controls = crate::game_controls::GameControls::load(root);
        self.state.cart = disk.cart;
        self.state.cart_platform = disk.cart_platform;
        self.state.shelf_cart = disk.shelf_cart;
        // One that does not read leaves what memory holds.
        if let Some(visibility) = slot_store::Visibility::reload(root) {
            self.visibility = visibility;
        }
        if let Some(screens) = GameScreens::reload(root) {
            self.game_screens = screens;
        }
        if let Some(profiles) = Profiles::reload(root) {
            self.profiles = profiles;
        }
        self.follow_page_collections();
        self.mark_hearts();
    }

    fn adopt_rescan(&mut self, carts: Vec<Cart>) {
        retain_headers(&carts);
        if let Some(root) = self.root.clone() {
            self.gifts.retain_games(&root, &carts);
            self.collection_pngs = crate::wallpaper::collection_list(&root);
        }
        self.rebuild_shelves(carts);
    }

    fn rebuild_shelves(&mut self, mut carts: Vec<Cart>) {
        self.card_has_games = !carts.is_empty();
        if let Some(root) = self.root.clone() {
            self.music.rescan(&root);
        }
        if let Some(root) = self.root() {
            carts = crate::patch::shelf::with_patches(root, carts);
            let statuses = GameStatuses::read(root);
            let collections = slot_store::read_collections(root);
            self.arrivals = Arrivals::note(root, &carts, slot_store::play_date(self.utc_secs()));
            self.statuses = statuses;
            self.collections = collections;
        }
        if !self.editing_visibility {
            carts.retain(|cart| !crate::patch::shelf::hidden(&self.visibility, cart));
        }
        // Shelves come and go only outside an edit, which holds shelves by place: put off,
        // they are put up when the edit ends (end_edit).
        if self.edit.is_none() {
            self.collection_shelves.rescan(&carts);
            self.install_collections();
        } else {
            self.collections_stale = true;
        }
        let seats: Vec<(usize, Option<(Platform, String)>)> = self
            .shelves
            .iter()
            .map(|(_, shelf)| {
                let cart = shelf.carts.get(shelf.index);
                (shelf.index, cart.map(|c| (c.platform, c.stem.clone())))
            })
            .collect();
        let log = self.habits.log();
        for (rack, fresh) in shelves_of(carts) {
            let Some(at) = self.rack_at(rack) else {
                continue;
            };
            let (order, played) = slot_store::order(&fresh.carts, self.state.shelf_sort, &log, &self.arrivals);
            let shelf = &mut self.shelves[at].1;
            let old = shelf.restock(order.into_iter().map(|i| fresh.carts[i].clone()).collect());
            shelf.group_played(played);
            self.orphaned.extend(old);
        }
        self.restock_recents();
        self.restock_favorites();
        self.restock_all_games();
        self.restock_collections();
        for ((_, shelf), (index, seat)) in self.shelves.iter_mut().zip(seats) {
            let found = shelf.carts.iter().position(|c| {
                seat.as_ref()
                    .is_some_and(|(p, s)| c.platform == *p && c.stem == *s)
            });
            if !shelf.carts.is_empty() {
                shelf.select(found.unwrap_or(index.min(shelf.carts.len() - 1)));
            }
        }
        if self.shelf().carts.is_empty() && !self.on_music() && !self.wall_shown() {
            self.shelf_at = self.fallback_shelf();
        }
        self.shelf_platform = slot_ui::Printed::default();
        self.slot_letter = None;
        self.shelf_named = None;
        self.name_pending = true;
        self.core_stale = true;
        self.rescanned = true;
    }

    fn server_frame(&self) -> Option<(PrintFrame, PrintTextures)> {
        match self.shutting_down() {
            true => None,
            false => self.server.as_ref()?.frame(self.now()),
        }
    }

    fn draw_server(&self, frame: &PrintFrame, tex: &PrintTextures, out: &mut Vec<Draw>) {
        if frame.slide > 0.0 {
            self.draw_app(self.menu_on_bottom(), out);
            return print_draws(frame, tex, self.canvas(), out);
        }
        print_draws(frame, tex, self.canvas(), out);
        self.hud.draw(self.canvas(), self.now(), out);
    }

    pub fn server_open(&self) -> bool {
        self.server.is_some()
    }

    pub fn server_scene_running(&self) -> bool {
        self.server
            .as_ref()
            .is_some_and(ServerSession::scene_running)
    }

    pub fn server_paper(&self) -> Option<&ServerPaper> {
        self.server.as_ref()?.paper()
    }

    pub fn set_server_net(&mut self, net: ServerNet) {
        self.server_net = net;
    }

    pub fn take_server_art(&mut self) -> PrintArtState {
        match &mut self.server {
            Some(server) => server.take_art(),
            None => PrintArtState::Pending,
        }
    }

    pub fn set_server_tex(&mut self, tex: PrintTextures) {
        if let Some(server) = &mut self.server {
            server.set_tex(tex);
        }
    }

    pub fn server_paper_ready(&self) -> bool {
        self.server.as_ref().is_some_and(ServerSession::paper_up)
    }

    pub fn server_paper_up(&mut self) {
        if let Some(server) = &mut self.server {
            server.set_paper_up();
        }
    }

    pub fn server_art_failed(&mut self) {
        let now = self.now();
        if let Some(server) = &mut self.server {
            server.fail(now);
        }
    }

    pub fn take_print_cues(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.print_cues)
    }

    pub fn take_rescanned(&mut self) -> bool {
        std::mem::take(&mut self.rescanned)
    }

    pub fn take_stale_labels(&mut self) -> Vec<Cart> {
        std::mem::take(&mut self.stale_labels)
    }

    pub fn is_favorite(&self, platform: Platform, stem: &str) -> bool {
        self.state.is_favorite(platform, stem)
    }

    fn open_check_for_updates(&mut self) {
        if self.update_offered() {
            self.check_for_update();
        }
    }

    fn open_fetch_missing_art(&mut self) {
        if !self.link_active() {
            self.open_fetch_art();
        }
    }

    fn open_replace_all_art(&mut self) {
        if !self.link_active() {
            self.open_fetch_art_for(true);
        }
    }

    fn net_rows(&self) -> Vec<crate::networks::NetRow> {
        crate::networks::list_rows(self.wifi(), self.state.wifi_off)
    }

    fn open_networks(&mut self) {
        let joined = self.wifi().status.ssid.clone().filter(|_| self.wifi_up());
        self.phase = Phase::Networks {
            pick: joined.map_or(
                crate::networks::NetPick::Top,
                crate::networks::NetPick::Name,
            ),
        };
        if !self.state.wifi_off {
            self.hold_wifi();
        }
    }

    fn networks_input(&mut self, action: Action) {
        let rows = self.net_rows();
        let Phase::Networks { pick } = &self.phase else {
            return;
        };
        let at = crate::networks::selected(&rows, pick);
        let n = rows.len();
        let to = match action {
            Action::GbaDown(Btn::Up) if n > 0 => (at + n - 1) % n,
            Action::GbaDown(Btn::Down) if n > 0 => (at + 1) % n,
            Action::GbaDown(Btn::A) => {
                if let Some(row) = rows.get(at).cloned() {
                    self.pick_network(row);
                }
                return;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                if self.back_to_first_step() {
                    return;
                }
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Networks,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::Networks {
            pick: crate::networks::NetPick::of(&rows[to]),
        };
    }

    fn network_scan_input(&mut self, action: Action) {
        use crate::networks::NetPick;
        let rows = crate::networks::scan_rows(self.wifi());
        let Phase::NetworkScan { pick } = &self.phase else {
            return;
        };
        let at = crate::networks::selected(&rows, pick);
        let n = rows.len();
        let to = match action {
            Action::GbaDown(Btn::Up) if n > 0 => (at + n - 1) % n,
            Action::GbaDown(Btn::Down) if n > 0 => (at + 1) % n,
            Action::GbaDown(Btn::A) => {
                if let Some(row) = rows.get(at).cloned() {
                    self.pick_network(row);
                }
                return;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                if self.back_to_first_step() {
                    return;
                }
                self.phase = Phase::Networks {
                    pick: NetPick::Scan,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::NetworkScan {
            pick: NetPick::of(&rows[to]),
        };
    }

    fn pick_network(&mut self, row: crate::networks::NetRow) {
        use crate::networks::{NetPick, NetRow, NAME_TITLE, PASSWORD_TITLE};
        match row {
            NetRow::Scan => {
                self.wifi_send(crate::wifi::Cmd::ClearScan);
                self.phase = Phase::NetworkScan { pick: NetPick::Top };
            }
            NetRow::Saved(s) => {
                self.phase = Phase::NetworkPage {
                    ssid: s.ssid,
                    row: 0,
                }
            }
            NetRow::Nearby(n) if n.secured => self.open_keyboard(
                PASSWORD_TITLE,
                Some(&n.ssid),
                KeyboardFor::Password {
                    ssid: n.ssid.clone(),
                    hidden: false,
                },
                slot_ui::Layout::General,
                "",
            ),
            NetRow::Nearby(n) => self.join_network(n.ssid, String::new(), false),
            NetRow::Other => self.open_keyboard(
                NAME_TITLE,
                None,
                KeyboardFor::NetworkName,
                slot_ui::Layout::General,
                "",
            ),
        }
    }

    fn open_keyboard(
        &mut self,
        title: &str,
        subtitle: Option<&str>,
        task: KeyboardFor,
        layout: slot_ui::Layout,
        text: &str,
    ) {
        let kb = slot_ui::Keyboard::new(layout, title, subtitle, text);
        self.keyboard = Some((kb, task));
    }

    fn save_romm(&mut self) {
        let Some(root) = &self.root else { return };
        match self.romm.save(root) {
            Ok(()) => self.romm_unsaved = false,
            Err(e) => self.romm_not_saved(&e),
        }
    }

    fn romm_not_saved(&mut self, why: &std::io::Error) {
        eprintln!("slot: romm: settings not saved: {why}");
        if matches!(self.phase, Phase::RommPair) {
            self.pair_screen = PairScreen::Failed(PairFail::NotSaved);
            return;
        }
        self.romm_unsaved = self.update != Some(UpdateState::Notice(NetNotice::RommNotSaved));
        self.tell_romm_unsaved();
    }

    /// Says the settings were not saved, once the shelf or the menu can show it and close it.
    fn tell_romm_unsaved(&mut self) {
        let shown = matches!(self.phase, Phase::Shelf | Phase::QuickMenu { .. })
            && self.update.is_none()
            && self.keyboard.is_none()
            && self.fetch_art.is_none()
            && self.studio.is_none()
            && self.server.is_none()
            && !self.kid_locked();
        if !self.romm_unsaved || !shown {
            return;
        }
        self.romm_unsaved = false;
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.draw_held = None;
        self.set_update(Some(UpdateState::Notice(NetNotice::RommNotSaved)));
    }

    fn pair_romm(&mut self) {
        if self.romm.server.trim().is_empty() {
            self.set_update(Some(UpdateState::Notice(NetNotice::RommNoServer)));
            return;
        }
        self.start_pairing();
    }

    fn start_pairing(&mut self) {
        self.phase = Phase::RommPair;
        if let Some(root) = &self.root {
            if let Err(e) = self.romm.save(root) {
                return self.romm_not_saved(&e);
            }
            self.romm = crate::romm::RommConf::load(root);
            self.romm_unsaved = false;
        }
        self.romm_pairing = true;
        self.pair_screen = PairScreen::Starting;
        self.romm_jobs.ask(RommJob::Pair(self.romm.clone()));
    }

    fn cancel_pairing(&mut self) {
        self.romm_pairing = false;
        self.romm_jobs.ask(RommJob::CancelPair);
    }

    fn leave_pairing(&mut self) {
        self.cancel_pairing();
        self.phase = Phase::QuickMenu {
            row: QuickRow::RommPair,
        };
    }

    fn pair_retryable(&self) -> bool {
        matches!(
            self.pair_screen,
            PairScreen::Failed(
                PairFail::Offline | PairFail::Denied | PairFail::Expired | PairFail::NotSaved
            )
        )
    }

    fn pair_input(&mut self, action: Action) {
        match action {
            Action::GbaDown(Btn::B) | Action::QuickMenu => self.leave_pairing(),
            Action::GbaDown(Btn::A) if self.pair_retryable() => self.start_pairing(),
            _ => {}
        }
    }

    fn romm_busy(&self) -> bool {
        self.romm.paired()
    }

    fn stop_romm(&mut self) {
        self.romm_open = false;
        if self.romm_busy() {
            self.romm_jobs.ask(RommJob::Stop);
        }
    }

    fn romm_quiet(&self) -> bool {
        self.seated_cart().is_none() && !matches!(self.phase, Phase::Doze { .. })
    }

    fn romm_tick(&mut self, now: Millis) {
        if !self.romm_quiet() {
            if self.romm_open {
                self.stop_romm();
            }
            return;
        }
        for (platform, stem) in std::mem::take(&mut self.romm_gifts) {
            self.gift_arrived(platform, &stem);
        }
        if !matches!(self.phase, Phase::Unwrap { .. }) && self.edit.is_none() {
            if let Some(carts) = self.romm_carts.take() {
                self.adopt_rescan(carts);
            }
        }
        if !self.romm.paired() || !self.wifi_up() {
            if self.romm_open {
                self.stop_romm();
            }
            return;
        }
        if !self.romm_open {
            self.romm_open = true;
            self.romm_poll_at = now;
            self.romm_saves_at = now;
        }
        if now >= self.romm_poll_at {
            self.romm_poll_at = now + ROMM_POLL_MS;
            self.romm_jobs.ask(RommJob::Claim);
        }
        // A save still to be written is newer than the one the card would give.
        let written = self.eject_write.is_none()
            && self.core_save_left.is_empty()
            && self.pending_save.is_none()
            && self.held_saves.is_empty();
        if now >= self.romm_saves_at && written {
            self.romm_saves_at = now + ROMM_SAVES_MS;
            self.romm_jobs.ask(RommJob::Saves);
        }
    }

    fn gift_arrived(&mut self, platform: Platform, stem: &str) {
        if let Some(root) = self.root.clone() {
            self.gifts.add(&root, platform, stem);
        }
    }

    fn seated_gift(&self) -> Option<(Platform, String)> {
        let shelf = self.shelf();
        let cart = shelf.carts.get(shelf.index)?;
        self.gifts
            .holds(cart.platform, &cart.stem)
            .then(|| (cart.platform, cart.stem.clone()))
    }

    fn unwrap_seated(&mut self) -> bool {
        if !self.on_shelf() {
            return false;
        }
        let Some((_, stem)) = self.seated_gift() else {
            return false;
        };
        self.play_held = None;
        self.draw_held = None;
        self.unwrap_scene = self.unwrap_tex.map(|_| UnwrapScene::new(self.now()));
        self.phase = Phase::Unwrap { stem };
        true
    }

    fn draw_unwrap(&self, out: &mut Vec<Draw>) -> bool {
        let (Phase::Unwrap { stem }, Some(scene), Some(tex)) =
            (&self.phase, &self.unwrap_scene, &self.unwrap_tex)
        else {
            return false;
        };
        let shelf = self.shelf();
        let Some(cart) = shelf.carts.get(shelf.index) else {
            return false;
        };
        let canvas = self.canvas();
        shelf.draw_row(canvas, Some(stem), 0.0, 0.0, 1.0, out);
        unwrap_draws(
            &scene.frame(self.now()),
            tex,
            (cart.platform, shelf.scale_of(shelf.index)),
            |rect, out| shelf.draw_cart_at(shelf.index, rect, out),
            canvas,
            out,
        );
        draw_empty_slot(canvas, self.slot_faces, out);
        true
    }

    pub fn set_unwrap_tex(&mut self, tex: UnwrapTextures) {
        self.unwrap_tex = Some(tex);
    }

    pub fn has_gifts(&self) -> bool {
        !self.gifts.is_empty()
    }

    pub fn gift_held(&self, platform: Platform, stem: &str) -> bool {
        self.gifts.holds(platform, stem)
    }

    pub fn gift_wants(&self) -> Vec<(usize, (Platform, String))> {
        let shelf = self.shelf();
        self.games_near(GIFT_REACH)
            .into_iter()
            .filter(|i| shelf.wrapped(*i).is_none())
            .filter_map(|i| {
                let cart = shelf.carts.get(i)?;
                self.gifts
                    .holds(cart.platform, &cart.stem)
                    .then(|| (i, (cart.platform, cart.stem.clone())))
            })
            .collect()
    }

    pub fn set_gift_box(&mut self, i: usize, tex: TexId) {
        self.shelf_mut().set_wrapped(i, Some(tex));
    }

    fn finish_unwrap(&mut self, stem: &str) {
        let platform = self
            .shelf()
            .carts
            .get(self.shelf().index)
            .filter(|c| c.stem == stem)
            .map(|c| c.platform);
        if let (Some(root), Some(platform)) = (self.root.clone(), platform) {
            self.gifts.remove(&root, platform, stem);
        }
        for (_, shelf) in &mut self.shelves {
            for i in 0..shelf.carts.len() {
                if shelf.carts[i].stem == stem
                    && platform.is_none_or(|p| shelf.carts[i].platform == p)
                {
                    shelf.set_wrapped(i, None);
                }
            }
        }
        self.unwrap_scene = None;
        self.phase = Phase::Shelf;
    }

    fn romm_unpaired(&mut self) {
        self.romm.unpair();
        self.romm_note = None;
        self.romm_saves = None;
        self.romm_online = false;
        self.save_romm();
        if let Phase::QuickMenu { row } = self.phase {
            if row.page() == QuickRow::ROMM {
                let hidden = self.hidden_rows();
                self.phase = Phase::QuickMenu {
                    row: QuickRow::ROMM[0].shown(&hidden)[0],
                };
            }
        }
    }

    fn take_romm_events(&mut self) {
        while let Some(event) = self.romm_jobs.take() {
            match event {
                RommEvent::Paired {
                    origin,
                    token,
                    device_id,
                } => {
                    let wanted = std::mem::take(&mut self.romm_pairing);
                    if !wanted || origin != self.romm.origin() {
                        continue;
                    }
                    let mut paired = self.romm.clone();
                    paired.token = Some(token);
                    paired.device_id = Some(device_id);
                    let saved = self.root.as_ref().map_or(Ok(()), |root| paired.save(root));
                    if let Err(e) = saved {
                        self.romm_not_saved(&e);
                        continue;
                    }
                    self.romm = paired;
                    self.romm_unsaved = false;
                    self.romm_online = false;
                    self.romm_saves = None;
                    self.romm_jobs.ask(RommJob::Start(self.romm.clone()));
                    if matches!(self.phase, Phase::RommPair) {
                        let hidden = self.hidden_rows();
                        self.phase = Phase::QuickMenu {
                            row: QuickRow::ROMM[0].shown(&hidden)[0],
                        };
                    }
                }
                RommEvent::Unpaired => self.romm_unpaired(),
                RommEvent::Installed {
                    carts,
                    platform,
                    stem,
                } => {
                    self.romm_carts = Some(carts);
                    self.romm_gifts.push((platform, stem));
                }
                RommEvent::Note(note) => self.romm_note = Some(note),
                RommEvent::NoteCleared => self.romm_note = None,
                RommEvent::Online(up) => self.romm_online = up,
                RommEvent::Saves(sent) => self.romm_saves = Some(sent),
                RommEvent::SavesCame => self.hud.toast(Toast::SyncDone, self.now()),
                RommEvent::PairShow { url, code } if matches!(self.phase, Phase::RommPair) => {
                    self.pair_screen = PairScreen::Show { url, code };
                }
                RommEvent::PairFailed(fail) if matches!(self.phase, Phase::RommPair) => {
                    self.pair_screen = PairScreen::Failed(fail);
                }
                RommEvent::PairShow { .. } | RommEvent::PairFailed(_) => {}
            }
        }
    }

    pub fn pair_view(&self) -> Option<PairView> {
        use slot_ui::PairSlot::*;
        if !matches!(self.phase, Phase::RommPair) {
            return self.phone_view();
        }
        let words = |slots: [(slot_ui::PairSlot, &str); 2]| {
            slots.into_iter().map(|(s, t)| (s, t.to_string())).collect()
        };
        Some(match &self.pair_screen {
            PairScreen::Starting => PairView {
                url: None,
                lines: vec![(Scan, "Connecting".into())],
            },
            PairScreen::Show { url, code } => PairView {
                url: Some(url.clone()),
                lines: vec![
                    (Scan, "Scan with".into()),
                    (Phone, "Your phone".into()),
                    (Enter, "Or enter".into()),
                    (Code, code.clone()),
                    (Status, "Waiting".into()),
                ],
            },
            PairScreen::Failed(fail) => PairView {
                url: None,
                lines: match fail {
                    PairFail::Offline => words([(Scan, "Can't reach"), (Phone, "the server")]),
                    PairFail::TooOld => words([(Scan, "RomM 5.4.0"), (Phone, "or later needed")]),
                    PairFail::Denied => words([(Scan, "Pairing"), (Phone, "was denied")]),
                    PairFail::Expired => words([(Scan, "Pairing"), (Phone, "expired")]),
                    PairFail::NotSaved => words([(Scan, "Pairing"), (Phone, "was not saved")]),
                },
            },
        })
    }

    pub fn set_pair_faces(&mut self, faces: Option<PairFaces>) {
        self.pair_faces = faces;
    }

    fn draw_pair_screen(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let empty = [];
        let (qr, lines) = match &self.pair_faces {
            Some(f) => (f.qr, f.lines.as_slice()),
            None => (None, empty.as_slice()),
        };
        slot_ui::PairScreen {
            qr,
            lines,
            ground,
            canvas: self.canvas(),
        }
        .draw(out);
    }

    fn draw_pair(&self, out: &mut Vec<Draw>) {
        self.draw_pair_screen(self.menu_ground(), out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
        let Some(net) = self.net_legends.as_ref() else {
            return;
        };
        let light = self.light() as usize;
        self.draw_side_legend(net.cancel[light], false, self.legend_y(), out);
        if self.pair_retryable() {
            self.draw_side_legend(net.retry[light], true, self.legend_y(), out);
        }
    }

    fn join_network(&mut self, ssid: String, password: String, hidden: bool) {
        self.joined_hidden = Some((ssid.clone(), hidden));
        self.wifi_send(crate::wifi::Cmd::Join {
            ssid: ssid.clone(),
            password,
            hidden,
        });
        self.phase = Phase::NetworkPage { ssid, row: 0 };
    }

    fn keyboard_input(&mut self, action: Action) {
        let btn = match action {
            Action::GbaDown(b) => b,
            Action::QuickMenu => Btn::Menu,
            _ => return,
        };
        let Some((kb, _)) = self.keyboard.as_mut() else {
            return;
        };
        if kb.help() {
            self.held_dir = None;
        }
        match kb.press(btn) {
            slot_ui::Typed::Cancelled => self.keyboard = None,
            slot_ui::Typed::Done(text) => self.keyboard_done(text),
            _ => {}
        }
    }

    fn keyboard_done(&mut self, text: String) {
        use crate::networks::{OPEN_HINT, PASSWORD_TITLE};
        use crate::wifi::wpa::password_ok;
        let Some(task) = self.keyboard.as_ref().map(|k| k.1.clone()) else {
            return;
        };
        let refuse = |a: &mut App| a.set_update(Some(UpdateState::Notice(NetNotice::Password)));
        match task {
            KeyboardFor::NetworkName if text.is_empty() => {}
            KeyboardFor::NetworkName => self.open_keyboard(
                PASSWORD_TITLE,
                Some(OPEN_HINT),
                KeyboardFor::Password {
                    ssid: text,
                    hidden: true,
                },
                slot_ui::Layout::General,
                "",
            ),
            KeyboardFor::Search => self.search_typed(text),
            KeyboardFor::RommServer => {
                self.romm.server = text.trim().to_string();
                self.keyboard = None;
                self.save_romm();
            }
            KeyboardFor::Nickname => {
                self.state.nickname = crate::invite::cut_name(text.trim()).to_string();
                self.keyboard = None;
                self.persist();
                self.ask_sync(crate::sync::SyncCmd::Name(self.nickname()));
            }
            KeyboardFor::SyncCode => {
                let code = text.trim().to_string();
                if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return refuse(self);
                }
                self.keyboard = None;
                self.start_sync();
                self.ask_sync(crate::sync::SyncCmd::Join(code));
            }
            KeyboardFor::RommPort => {
                let port = match text.trim() {
                    "" => None,
                    t => match t.parse::<u16>() {
                        Ok(p) if p > 0 => Some(p),
                        _ => {
                            return self.set_update(Some(UpdateState::Notice(NetNotice::RommPort)))
                        }
                    },
                };
                self.romm.port = port;
                self.keyboard = None;
                self.save_romm();
            }
            KeyboardFor::Password { ssid, hidden } => {
                if !password_ok(&text, !hidden) {
                    return refuse(self);
                }
                self.keyboard = None;
                self.join_network(ssid, text, hidden);
            }
            KeyboardFor::RaUsername => self.ra_username_typed(text),
            KeyboardFor::RaPassword { username } => self.ra_password_typed(username, text),
            KeyboardFor::Note => self.note_typed(&text),
            KeyboardFor::Collection => self.collection_typed(&text),
            KeyboardFor::RetroArch => self.retroarch_typed(&text),
        }
    }

    fn start_ra_sign_in(&mut self) {
        if self.ra.signing_out() {
            return self.set_update(Some(UpdateState::Notice(NetNotice::SigningOut)));
        }
        if self.ra.busy() {
            return self.set_update(Some(UpdateState::Notice(NetNotice::SigningIn)));
        }
        self.open_keyboard(
            crate::ra_signin::USERNAME_TITLE,
            None,
            KeyboardFor::RaUsername,
            slot_ui::Layout::Host,
            "",
        );
    }

    fn ra_username_typed(&mut self, text: String) {
        use crate::ra_signin::{refusal, MAX_USERNAME, PASSWORD_TITLE};
        if let Some(why) = refusal(&text, MAX_USERNAME) {
            if let Some((kb, _)) = self.keyboard.as_mut() {
                kb.refuse(why);
            }
            return;
        }
        let username = text.trim().to_string();
        let layout = slot_ui::Layout::General;
        let kb = slot_ui::Keyboard::new(layout, PASSWORD_TITLE, Some(&username), "")
            .named()
            .masked();
        self.keyboard = Some((kb, KeyboardFor::RaPassword { username }));
    }

    fn ra_password_typed(&mut self, username: String, mut password: String) {
        use crate::ra_signin::{refusal, MAX_PASSWORD};
        use slot_achievements::wipe::wipe;
        if let Some(why) = refusal(&password, MAX_PASSWORD) {
            wipe(&mut password);
            if let Some((kb, _)) = self.keyboard.as_mut() {
                kb.refuse(why);
            }
            return;
        }
        self.keyboard = None;
        let Some(root) = self.root.clone() else {
            wipe(&mut password);
            return;
        };
        let notice = match self.ra.submit(&root, &username, password) {
            true => NetNotice::SigningIn,
            false => NetNotice::SignInFailed,
        };
        self.set_update(Some(UpdateState::Notice(notice)));
    }

    /// The sign-in's answer: it replaces the "Signing in" notice if that is still up; once
    /// dismissed, a sign-in that went through still shows in the menu and one that failed
    /// says so in a toast. A sign-out's end comes here too, the same way.
    fn take_ra_sign_in(&mut self) {
        use crate::ra_signin::Outcome;
        if let Some(gone) = self.ach.take_signed_out() {
            if let Some(root) = self.root.clone() {
                self.ra.signed_out(&root);
            }
            let waiting = self.update == Some(UpdateState::Notice(NetNotice::SigningOut));
            match (gone, waiting) {
                (true, true) => self.set_update(None),
                (false, true) => {
                    self.set_update(Some(UpdateState::Notice(NetNotice::SignOutFailed)))
                }
                (false, false) => self.hud.toast(Toast::RaSignOutFailed, self.now()),
                (true, false) => {}
            }
            self.settle_ra_page();
        }
        let Some(outcome) = self.ra.poll() else {
            return;
        };
        self.settle_ra_page();
        if self.update != Some(UpdateState::Notice(NetNotice::SigningIn)) {
            if outcome != Outcome::SignedIn {
                self.hud.toast(Toast::RaSignInFailed, self.now());
            }
            return;
        }
        let notice = match outcome {
            Outcome::SignedIn => NetNotice::SignedIn,
            Outcome::Refused => NetNotice::SignInRefused,
            Outcome::Offline => NetNotice::SignInOffline,
            Outcome::Failed => NetNotice::SignInFailed,
        };
        self.set_update(Some(UpdateState::Notice(notice)));
    }

    /// The account stays shown, with a notice, until its files are gone: once the service has
    /// stopped, or not at all if it does not stop in time.
    fn ra_sign_out(&mut self) {
        if self.root.is_none() || self.ra.busy() {
            return;
        }
        self.ra.sign_out();
        self.ach.sign_out(self.now());
        self.set_update(Some(UpdateState::Notice(NetNotice::SigningOut)));
    }

    /// The account page's rows change with the account: the bar moves to the first one shown.
    fn settle_ra_page(&mut self) {
        if let Phase::QuickMenu { row } = self.phase {
            let hidden = self.hidden_rows();
            if row.page() == QuickRow::RA && hidden.contains(&row) {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::RA[0].shown(&hidden)[0],
                };
            }
        }
    }

    fn network_page_input(&mut self, action: Action) {
        use crate::networks::{page_rows, PageRow};
        use crate::wifi::Cmd;
        let Phase::NetworkPage { ssid, row } = &self.phase else {
            return;
        };
        let (ssid, row) = (ssid.clone(), *row);
        let snap = self.wifi();
        let saved = snap.saved.iter().find(|s| s.ssid == ssid).cloned();
        let rows = page_rows(snap, &ssid, self.state.wifi_off);
        let n = rows.len();
        let at = row.min(n - 1);
        let to = match action {
            Action::GbaDown(Btn::Up) => (at + n - 1) % n,
            Action::GbaDown(Btn::Down) => (at + 1) % n,
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::Networks {
                    pick: crate::networks::NetPick::Name(ssid),
                };
                return;
            }
            Action::GbaDown(Btn::A | Btn::Left | Btn::Right) => {
                let a = action == Action::GbaDown(Btn::A);
                if a && rows[at] == PageRow::Password {
                    let hidden = self
                        .joined_hidden
                        .as_ref()
                        .is_some_and(|(s, hidden)| *s == ssid && *hidden);
                    let task = KeyboardFor::Password {
                        ssid: ssid.clone(),
                        hidden,
                    };
                    return self.open_keyboard(
                        crate::networks::PASSWORD_TITLE,
                        Some(&ssid),
                        task,
                        slot_ui::Layout::General,
                        "",
                    );
                }
                let Some(saved) = saved else {
                    return;
                };
                match rows[at] {
                    PageRow::AutoJoin => self.wifi_send(Cmd::AutoJoin {
                        id: saved.id,
                        on: !saved.auto_join,
                    }),
                    PageRow::Connect if a => self.wifi_send(Cmd::Connect(saved.id)),
                    PageRow::Disconnect if a => self.wifi_send(Cmd::Disconnect),
                    PageRow::Forget if a => self.forget_prompt = true,
                    _ => {}
                }
                return;
            }
            _ => return,
        };
        self.phase = Phase::NetworkPage { ssid, row: to };
    }

    fn forget_input(&mut self, action: Action) {
        match action {
            Action::GbaDown(Btn::A) => {
                self.forget_prompt = false;
                let Phase::NetworkPage { ssid, .. } = &self.phase else {
                    return;
                };
                let ssid = ssid.clone();
                let mut ids: Vec<u32> = self
                    .wifi()
                    .saved
                    .iter()
                    .filter(|s| s.ssid == ssid)
                    .map(|s| s.id)
                    .collect();
                ids.sort_unstable_by(|a, b| b.cmp(a));
                for id in ids {
                    self.wifi_send(crate::wifi::Cmd::Forget(id));
                }
                let now = self.now();
                self.hud
                    .toast_saying(Toast::Forgotten, &format!("{ssid} was forgotten"), now);
                self.forgotten = Some(ssid.clone());
                self.phase = Phase::Networks {
                    pick: crate::networks::NetPick::Name(ssid),
                };
            }
            Action::GbaDown(Btn::B) => self.forget_prompt = false,
            _ => {}
        }
    }

    pub fn forgotten_network(&self) -> Option<&str> {
        self.forgotten.as_deref()
    }

    pub fn toast_tex(&self, toast: Toast) -> Option<TexId> {
        self.hud.toast_tex(toast)
    }

    pub fn forget_prompt(&self) -> Option<String> {
        match (&self.phase, self.forget_prompt) {
            (Phase::NetworkPage { ssid, .. }, true) => Some(format!("Forget {ssid}?")),
            _ => None,
        }
    }

    pub fn network_screen(&self) -> Option<crate::networks::NetScreen> {
        use crate::networks::{
            list_line, list_message, list_rows, page_line, page_rows, scan_message, scan_rows,
            selected, NetScreen,
        };
        let (snap, off) = (self.wifi(), self.state.wifi_off);
        match &self.phase {
            Phase::Networks { pick } => {
                let rows = list_rows(snap, off);
                Some(NetScreen {
                    selected: selected(&rows, pick),
                    lines: rows.iter().map(|r| list_line(r, snap)).collect(),
                    message: list_message(off),
                })
            }
            Phase::NetworkScan { pick } => {
                let rows = scan_rows(snap);
                Some(NetScreen {
                    selected: selected(&rows, pick),
                    lines: rows.iter().map(|r| list_line(r, snap)).collect(),
                    message: scan_message(snap),
                })
            }
            Phase::NetworkPage { ssid, row } => {
                let rows = page_rows(snap, ssid, off);
                Some(NetScreen {
                    selected: (*row).min(rows.len() - 1),
                    lines: rows
                        .iter()
                        .map(|r| page_line(*r, snap, ssid, off))
                        .collect(),
                    message: None,
                })
            }
            _ => self.headset_screen(),
        }
    }

    pub fn network_action(&self) -> Option<&'static str> {
        use crate::networks::{list_rows, page_rows, scan_rows, selected, NetRow, PageRow};
        let (snap, off) = (self.wifi(), self.state.wifi_off);
        let pick_action = |row: &NetRow| match row {
            NetRow::Saved(_) => "Open",
            NetRow::Nearby(_) | NetRow::Other => "Join",
            NetRow::Scan => "Scan",
        };
        match &self.phase {
            Phase::Networks { pick } => {
                let rows = list_rows(snap, off);
                rows.get(selected(&rows, pick)).map(pick_action)
            }
            Phase::NetworkScan { pick } => {
                let rows = scan_rows(snap);
                rows.get(selected(&rows, pick)).map(pick_action)
            }
            Phase::NetworkPage { ssid, row } => {
                let rows = page_rows(snap, ssid, off);
                match rows[(*row).min(rows.len() - 1)] {
                    PageRow::Status | PageRow::Ip => None,
                    PageRow::Password => Some("Open"),
                    PageRow::Connect => Some("Connect"),
                    PageRow::Disconnect => Some("Disconnect"),
                    PageRow::AutoJoin => Some("Change"),
                    PageRow::Forget => Some("Forget"),
                }
            }
            _ => self.headset_action(),
        }
    }

    pub fn network_back(&self) -> &'static str {
        let scanning =
            matches!(self.phase, Phase::NetworkScan { .. }) && self.wifi().scan.is_none();
        if scanning {
            "Cancel"
        } else {
            "Back"
        }
    }

    pub fn keyboard(&self) -> Option<&slot_ui::Keyboard> {
        self.keyboard.as_ref().map(|k| &k.0)
    }

    pub fn keyboard_for(&self) -> Option<&KeyboardFor> {
        self.keyboard.as_ref().map(|k| &k.1)
    }

    pub fn take_keyboard_tex(&mut self) -> Option<slot_ui::KeyboardTex> {
        self.keyboard_tex.take()
    }

    pub fn set_keyboard_tex(&mut self, tex: Option<slot_ui::KeyboardTex>) {
        self.keyboard_tex = tex;
    }

    pub fn set_network_faces(
        &mut self,
        lines: Vec<slot_ui::NetLine>,
        message: Option<slot_ui::NetFace>,
    ) {
        self.net_lines = lines;
        self.net_message = message;
    }

    pub fn set_network_icons(&mut self, icons: slot_ui::NetIcons) {
        self.net_icons = Some(icons);
    }

    pub fn set_network_legends(&mut self, legends: NetLegends) {
        self.net_legends = Some(legends);
    }

    pub fn set_forget_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.forget_faces = faces;
    }

    fn draw_networks(&self, out: &mut Vec<Draw>) {
        if let (Some((kb, _)), Some(tex)) = (&self.keyboard, &self.keyboard_tex) {
            slot_ui::draw_keyboard(self.canvas(), self.menu_ground(), tex, kb, out);
            if kb.help() {
                return self.draw_help_bar(out);
            }
            draw_empty_slot(self.canvas(), self.slot_faces, out);
            slot_ui::draw_keyboard_legends(self.canvas(), tex, out);
            return;
        }
        slot_ui::NetworkList {
            lines: &self.net_lines,
            icons: self.net_icons,
            selected: self.network_screen().map_or(0, |s| s.selected),
            message: self.net_message,
            pointer: self.quick_menu_faces.as_ref().map(|q| q.name_pointer),
            ground: self.menu_ground(),
            canvas: self.canvas(),
        }
        .draw(out);
        draw_empty_slot(self.canvas(), self.slot_faces, out);
        let Some(faces) = &self.quick_menu_faces else {
            return;
        };
        let light = self.light();
        let [back, change, open, ..] = match light {
            true => faces.legend_light,
            false => faces.legend,
        };
        let net = self.net_legends.as_ref();
        let left = match self.network_back() {
            "Cancel" => net.map_or(back, |n| n.cancel[light as usize]),
            _ => back,
        };
        self.draw_side_legend(left, false, self.legend_y(), out);
        let right = match self.network_action() {
            Some("Open") => Some(open),
            Some("Change") => Some(change),
            Some("Join") => net.map(|n| n.join[light as usize]),
            Some("Scan") => net.map(|n| n.scan[light as usize]),
            Some("Connect") => net.map(|n| n.connect[light as usize]),
            Some("Disconnect") => net.map(|n| n.disconnect[light as usize]),
            Some("Forget") => net.map(|n| n.forget[light as usize]),
            _ => None,
        };
        if let Some(right) = right {
            self.draw_side_legend(right, true, self.legend_y(), out);
        }
    }

    pub fn networks_value(&self) -> String {
        if self.state.wifi_off {
            return "Off".into();
        }
        match &self.wifi().status.ssid {
            Some(ssid) if self.wifi_up() => ssid.clone(),
            _ => "Not Connected".into(),
        }
    }

    pub fn update_shown(&self) -> bool {
        self.update.is_some()
    }

    pub fn update_progress(&self) -> Option<f32> {
        match self.update.as_ref()? {
            UpdateState::Downloading(r, got) | UpdateState::Cancelling(r, got) => {
                Some((*got as f32 / r.size.max(1) as f32).clamp(0.0, 1.0))
            }
            UpdateState::Closing(_) => Some(1.0),
            _ => None,
        }
    }

    fn set_update(&mut self, state: Option<UpdateState>) {
        self.update = state;
        self.update_at = self.now();
        self.update_back = false;
    }

    pub fn update_text(&self) -> Option<(String, String)> {
        let running = crate::build_info::Build::current().version;
        let retry = "Nothing was changed. Try again later.";
        let (title, detail) = match self.update.as_ref()? {
            UpdateState::Checking => ("Checking for updates".into(), String::new()),
            UpdateState::Available(offers, i) => (
                match &offers[..] {
                    [r] if r.test => "A test version is available",
                    [r] if r.returns() => "Back to the stable version",
                    [_] => "An update is available",
                    _ => "Updates are available",
                }
                .into(),
                offers.get(*i).map(Release::summary).unwrap_or_default(),
            ),
            UpdateState::Return(r) => (
                format!("Go back to version {}?", r.version),
                "Game saves stay. Newer settings are lost, and recent states may not load.".into(),
            ),
            UpdateState::Battery(_) => (
                "Battery is low".into(),
                "Plug in before updating BaseOS. A installs anyway.".into(),
            ),
            UpdateState::UpToDate => (
                "Floppy is up to date".into(),
                format!("{running} is the latest version."),
            ),
            UpdateState::CheckFailed => (
                "Could not fetch update info".into(),
                "Try again later.".into(),
            ),
            UpdateState::Notice(NetNotice::NasCopy) => {
                ("NAS copy".into(), self.nas_copy.status.console())
            }
            UpdateState::Notice(NetNotice::Password) => ("Invalid Password".into(), String::new()),
            UpdateState::Notice(NetNotice::RommPort) => ("Invalid Port".into(), String::new()),
            UpdateState::Notice(NetNotice::RommNotSaved) => {
                ("RomM settings not saved".into(), "Try again later.".into())
            }
            UpdateState::Notice(NetNotice::NoNetwork) => {
                ("Not connected".into(), "Join a Wi-Fi network first.".into())
            }
            UpdateState::Notice(NetNotice::RommNoServer) => (
                "Enter a server first".into(),
                "Set Server before pairing.".into(),
            ),
            UpdateState::Notice(NetNotice::ServerFailed) => {
                ("Gamebit failed".into(), "Gamebit has stopped.".into())
            }
            UpdateState::Notice(NetNotice::SigningIn) => {
                ("Signing in".into(), "RetroAchievements is checking.".into())
            }
            UpdateState::Notice(NetNotice::SignedIn) => (
                "Signed in".into(),
                format!(
                    "Achievements are on for {}.",
                    self.ra.account().unwrap_or("")
                ),
            ),
            UpdateState::Notice(NetNotice::SignInRefused) => (
                "Wrong username or password".into(),
                "RetroAchievements refused them. Try again.".into(),
            ),
            UpdateState::Notice(NetNotice::SignInOffline) => (
                "Could not reach RetroAchievements".into(),
                "Check the network has internet access.".into(),
            ),
            UpdateState::Notice(NetNotice::SignInFailed) => (
                "Sign-in failed".into(),
                "Nothing was changed. Try again later.".into(),
            ),
            UpdateState::Notice(NetNotice::SigningOut) => (
                "Signing out".into(),
                "Unlocks are saved first.".into(),
            ),
            UpdateState::Notice(NetNotice::SignOutFailed) => (
                "Could not sign out".into(),
                "The card could not be written.".into(),
            ),
            UpdateState::Downloading(..)
            | UpdateState::Cancelling(..)
            | UpdateState::Closing(_) => return None,
            UpdateState::Failed(f) => {
                let (title, detail) = match f {
                    UpdateFail::NoWifi => {
                        ("Could not join Wi-Fi", "Check Wi-Fi in the System menu.")
                    }
                    UpdateFail::Offline => (
                        "Could not connect",
                        "Check the network has internet access.",
                    ),
                    UpdateFail::Clock => (
                        "Could not check for updates",
                        "Set the date and time, then try again.",
                    ),
                    UpdateFail::Download => ("Download failed", retry),
                    UpdateFail::Checksum => ("The download was damaged", retry),
                    UpdateFail::Bad => ("The update could not be read", retry),
                    UpdateFail::Space => (
                        "Not enough space on the card",
                        "Free some space, then try again.",
                    ),
                    UpdateFail::Rejected(why) => ("BaseOS refused the update", why.as_str()),
                };
                (title.into(), detail.into())
            }
        };
        Some((title, detail))
    }

    fn update_look(&self) -> UpdateJob {
        match self.state.test_versions {
            true => UpdateJob::CheckTests,
            false => UpdateJob::Check,
        }
    }

    fn check_for_update(&mut self) {
        self.hold_wifi();
        self.update_jobs.ask(self.update_look());
        self.update_busy = true;
        self.set_update(Some(UpdateState::Checking));
    }

    fn update_input(&mut self, action: Action) {
        if let (Some(UpdateState::Downloading(r, got)), Action::GbaDown(Btn::B)) =
            (&self.update, action)
        {
            let (r, got) = (r.clone(), *got);
            if self.update_jobs.cancel() {
                self.cancel_update(r, got);
            }
            return;
        }
        match (&mut self.update, action) {
            (Some(UpdateState::Available(offers, i)), Action::GbaDown(Btn::Left)) => {
                *i = i.saturating_sub(1).min(offers.len() - 1)
            }
            (Some(UpdateState::Available(offers, i)), Action::GbaDown(Btn::Right)) => {
                *i = (*i + 1).min(offers.len() - 1)
            }
            (Some(UpdateState::Available(offers, i)), Action::GbaDown(Btn::A)) => {
                let r = offers[*i].clone();
                match r.kind {
                    Kind::BaseOs if !self.charged_to_repair() => {
                        self.set_update(Some(UpdateState::Battery(r)))
                    }
                    Kind::Slot if r.returns() => self.set_update(Some(UpdateState::Return(r))),
                    _ => self.install_update(r),
                }
            }
            (
                Some(UpdateState::Battery(r) | UpdateState::Return(r)),
                Action::GbaDown(Btn::A),
            ) => {
                let r = r.clone();
                self.install_update(r);
            }
            (
                Some(
                    UpdateState::Downloading(..)
                    | UpdateState::Cancelling(..)
                    | UpdateState::Closing(_),
                ),
                _,
            ) => {}
            (_, Action::GbaDown(Btn::B)) => self.set_update(None),
            _ => {}
        }
    }

    fn install_update(&mut self, r: Release) {
        // Before the download: slot starts again at the end of it.
        if !self.may_stop(Stop::Update) {
            return;
        }
        self.hold_wifi();
        self.update_jobs.ask(UpdateJob::Install(r.clone()));
        self.update_busy = true;
        let mut picker = CorePicker::open(Core::pair(Platform::Gba), Core::Mgba, self.now());
        picker.start(self.now());
        self.update_picker = Some(picker);
        self.update_seat_at = None;
        self.set_update(Some(UpdateState::Downloading(r, 0)));
    }

    fn cancel_update(&mut self, r: Release, got: u64) {
        let now = self.now();
        if let Some(picker) = &mut self.update_picker {
            picker.press(Press::Back, now);
        }
        self.update_busy = false;
        self.set_update(Some(UpdateState::Cancelling(r, got)));
        let led = self.led_state();
        self.set_led(led);
    }

    /// Looks for a newer release without being asked, when nothing else is going on: on the
    /// shelf, no screen or prompt over it, Wi-Fi already up (it is not woken for this).
    fn auto_update_tick(&mut self) {
        let now = self.now();
        let due = *self.auto_update_at.get_or_insert(now + AUTO_UPDATE_FIRST_MS);
        let quiet = self.on_shelf()
            && self.update.is_none()
            && self.update_offered()
            && self.keyboard.is_none()
            && self.fetch_art.is_none()
            && self.studio.is_none()
            && self.server.is_none()
            && self.first_step.is_none()
            && !self.kid_locked();
        if self.auto_checking || now < due || !quiet || !self.wifi_up() {
            return;
        }
        self.auto_checking = true;
        self.update_busy = true;
        self.update_jobs.ask(self.update_look());
    }

    /// What the look found: a version not offered yet this boot opens the update screen on the
    /// shelf, as Check for Updates does; anything else waits for the next look.
    fn auto_update_event(&mut self, event: UpdateEvent) {
        let now = self.now();
        self.auto_checking = false;
        self.update_busy = false;
        self.auto_update_at = Some(
            now + match event {
                UpdateEvent::Failed(_) => AUTO_UPDATE_RETRY_MS,
                _ => AUTO_UPDATE_EVERY_MS,
            },
        );
        let UpdateEvent::Available(mut offers) = event else {
            return;
        };
        // An older version is only for who asks.
        offers.retain(|r| !r.returns());
        let seen = |r: &Release| (r.kind, r.version.clone());
        let fresh = offers.iter().any(|r| !self.auto_offered.contains(&seen(r)));
        self.auto_offered.extend(offers.iter().map(seen));
        if fresh && self.on_shelf() && self.update.is_none() && !self.kid_locked() {
            self.update_offers = offers.clone();
            self.set_update(Some(UpdateState::Available(offers, 0)));
        }
    }

    fn take_update_events(&mut self) {
        while let Some(event) = self.update_jobs.take() {
            if event == UpdateEvent::Cancelled {
                continue;
            }
            if self.auto_checking && !matches!(event, UpdateEvent::Progress(_)) {
                self.auto_update_event(event);
                continue;
            }
            self.update_busy &= matches!(event, UpdateEvent::Progress(_));
            match (&mut self.update, event) {
                (Some(UpdateState::Downloading(_, got)), UpdateEvent::Progress(n)) => *got = n,
                (Some(UpdateState::Downloading(r, _)), UpdateEvent::Staged) => {
                    let r = r.clone();
                    self.update_sounded = false;
                    self.set_update(Some(UpdateState::Closing(r)));
                    let led = self.led_state();
                    self.set_led(led);
                }
                (Some(UpdateState::Downloading(..)), UpdateEvent::Failed(f)) => {
                    self.set_update(Some(UpdateState::Failed(f)));
                    let led = self.led_state();
                    self.set_led(led);
                }
                (Some(UpdateState::Checking), UpdateEvent::Available(offers)) => {
                    self.update_offers = offers.clone();
                    self.set_update(Some(UpdateState::Available(offers, 0)))
                }
                (Some(UpdateState::Checking), UpdateEvent::UpToDate) => {
                    self.set_update(Some(UpdateState::UpToDate))
                }
                (Some(UpdateState::Checking), UpdateEvent::Failed(f)) => {
                    self.set_update(Some(match f {
                        UpdateFail::Clock | UpdateFail::NoWifi => UpdateState::Failed(f),
                        _ => UpdateState::CheckFailed,
                    }))
                }
                _ => {}
            }
        }
        self.step_update();
    }

    fn step_update(&mut self) {
        let now = self.now();
        let t = now.saturating_sub(self.update_at);
        let closing = matches!(self.update, Some(UpdateState::Closing(_)));
        if let Some(picker) = &mut self.update_picker {
            if !picker.closing()
                && picker.seat() == Core::Mgba
                && t >= crate::core_picker::OPEN_MS + UPDATE_SWAP_PAUSE_MS
            {
                picker.press(Press::Right, now);
            }
            if closing && !picker.closing() && picker.chip(now).seated == Some(Core::Gpsp) {
                picker.press(Press::Back, now);
                self.update_seat_at = Some(now + crate::core_picker::CLOSE_MS);
            }
        }
        match self.update {
            Some(UpdateState::Downloading(..)) => {
                let led = match (t / UPDATE_BLINK_MS) % 2 {
                    0 => self.led_state(),
                    _ => LedState::Off,
                };
                self.set_led(led);
            }
            Some(UpdateState::Cancelling(ref r, _)) => {
                if self.update_picker.as_ref().is_none_or(|p| p.finished(now)) {
                    let offers = self.update_offers.clone();
                    let i = offers.iter().position(|o| o.kind == r.kind).unwrap_or(0);
                    self.update_picker = None;
                    self.set_update(Some(UpdateState::Available(offers, i)));
                    self.update_at = now.saturating_sub(UPDATE_DROP_MS);
                    self.update_back = true;
                }
            }
            Some(UpdateState::Closing(_)) => {
                let Some(inserting) = self.update_inserting() else {
                    return;
                };
                if !self.update_sounded && inserting >= SEATED_AT - Sfx::Insert.lead() {
                    self.update_sounded = true;
                    self.sfx = Some(Sfx::Insert);
                }
                if inserting >= INSERT_S + POWER_ON_S + UPDATE_HOLD_MS as f32 / 1000.0 {
                    let kind = self.update_chosen();
                    if !self.may_still_stop(Stop::Update) {
                        // It is ready, and goes in at the next start.
                        self.update_picker = None;
                        self.update_seat_at = None;
                        return self.set_update(None);
                    }
                    match kind {
                        Some(Kind::BaseOs) => self.begin_restart(),
                        _ => self.relaunching = true,
                    }
                }
            }
            _ => {}
        }
    }

    fn update_inserting(&self) -> Option<f32> {
        let at = self.update_seat_at?;
        let now = self.now();
        (now >= at).then(|| (now - at) as f32 / 1000.0)
    }

    fn update_openness(&self) -> f32 {
        self.update_picker
            .as_ref()
            .map_or(0.0, |p| p.openness(self.now()))
    }

    fn draw_update(&self, out: &mut Vec<Draw>) {
        if let (
            Some(scene),
            Some(
                UpdateState::Checking
                | UpdateState::Available(..)
                | UpdateState::Downloading(..)
                | UpdateState::Cancelling(..)
                | UpdateState::Closing(_),
            ),
        ) = (self.update_scene, &self.update)
        {
            return self.draw_update_scene(scene, out);
        }
        self.draw_update_prompt(out);
    }

    fn draw_update_scene(&self, scene: UpdateScene, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        let t = self.now().saturating_sub(self.update_at) as f32;
        slot_ui::draw_menu_ground(canvas, self.menu_ground(), out);
        if let (Some(UpdateState::Closing(_)), Some(inserting)) =
            (&self.update, self.update_inserting())
        {
            let screen = ((inserting - INSERT_S) / POWER_ON_S).clamp(0.0, 1.0);
            let kind = self.update_chosen().unwrap_or(Kind::Slot);
            // One Floppy logo at a time: the update's leaves before the boot one comes in.
            let leaving = (1.0 - 2.0 * screen).max(0.0);
            if leaving > 0.0 {
                self.draw_update_brand(scene, kind, slot_ui::shelf_cart(canvas), leaving, out);
            }
            if screen > 0.0 {
                self.draw_update_logo(scene, screen, (2.0 * screen - 1.0).max(0.0), out);
            }
            return;
        }
        slot_ui::draw_slot_back(canvas, self.slot_faces, 1.0, out);
        let rest = slot_ui::shelf_cart(canvas);
        match &self.update {
            Some(UpdateState::Available(offers, chosen)) => {
                let still = slot_ui::readable::still();
                let t = if still { UPDATE_DROP_MS as f32 + UPDATE_BACK_MS } else { t };
                let u = (t / UPDATE_DROP_MS as f32).min(1.0) - 1.0;
                let k = UPDATE_OVERSHOOT;
                let drop = 1.0 + (k + 1.0) * u * u * u + k * u * u;
                let boxes: Vec<Placed> = match offers.len() {
                    1 => vec![rest],
                    n => {
                        // The pixel style's marks keep their size: only the light tells them apart.
                        let (scale, side, gap) = (1.0, 1.0, UPDATE_MARK_GAP);
                        let scales: Vec<f32> = (0..n)
                            .map(|i| match i == *chosen {
                                true => scale,
                                false => scale * side,
                            })
                            .collect();
                        let total =
                            scales.iter().sum::<f32>() * CART_W as f32 + gap * (n - 1) as f32;
                        let mut x = canvas.centred(total);
                        scales
                            .iter()
                            .map(|&scale| {
                                let at = slot_ui::shelf_cart_at(self.canvas(), x, scale);
                                x += at.w + gap;
                                at
                            })
                            .collect()
                    }
                };
                // The Floppy logo fills only the middle of its box, so centre what is seen.
                let ink = |kind: Kind| match kind {
                    Kind::Slot => slot_ui::update_cart_ink(),
                    Kind::BaseOs => slot_ui::baseos_cart_ink(),
                };
                let seen = offers.iter().zip(&boxes).map(|(offer, at)| {
                    let [first, past] = ink(offer.kind);
                    (at.x + at.w * first, at.x + at.w * past)
                });
                let (left, right) =
                    seen.fold((f32::MAX, f32::MIN), |(l, r), (a, b)| (l.min(a), r.max(b)));
                let shift = match offers.len() {
                    1 => 0.0,
                    _ => canvas.w / 2.0 - (left + right) / 2.0,
                };
                let rests: Vec<Placed> = boxes
                    .into_iter()
                    .map(|at| Placed {
                        x: at.x + shift,
                        ..at
                    })
                    .collect();
                let back = match self.update_back {
                    true => ease(((t - UPDATE_DROP_MS as f32) / UPDATE_BACK_MS).clamp(0.0, 1.0)),
                    false => 1.0,
                };
                for (i, (offer, at)) in offers.iter().zip(rests).enumerate() {
                    let at = match i == *chosen {
                        true => Placed {
                            x: rest.x + (at.x - rest.x) * back,
                            y: rest.y + (at.y - rest.y) * back,
                            w: rest.w + (at.w - rest.w) * back,
                            h: rest.h + (at.h - rest.h) * back,
                        },
                        false => at,
                    };
                    let alpha = match i == *chosen {
                        true => 1.0,
                        false => back * 0.48,
                    };
                    {
                        self.draw_update_brand(scene, offer.kind, at, alpha * drop.clamp(0.0, 1.0), out);
                    }
                }
            }
            Some(
                UpdateState::Downloading(..)
                | UpdateState::Cancelling(..)
                | UpdateState::Closing(_),
            ) => {
                if let Some(kind) = self.update_chosen() {
                    self.draw_update_brand(scene, kind, rest, 1.0, out);
                    self.draw_update_progress(rest, out);
                } else {
                    self.draw_update_open(scene, self.update_openness(), out);
                }
            }
            _ => {}
        }
        slot_ui::draw_slot_front(canvas, self.slot_faces, 1.0, out);
        if let Some(&(tex, w, h)) = self.update_faces.first() {
            let y = match self.update {
                Some(UpdateState::Checking) => UPDATE_CHECK_Y + self.canvas().inset_y(),
                _ => UPDATE_TITLE_Y + self.canvas().inset_y(),
            };
            out.push(Draw::Tex {
                x: canvas.centred(w as f32).floor(),
                y,
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
            if let Some(&(tex, w, under)) = self.update_faces.get(1) {
                let y = y + h as f32;
                let (w, h) = (w as f32, under as f32);
                out.push(Draw::Tex { x: canvas.centred(w).floor(), y, w, h, tex, alpha: 1.0 });
            }
        }
        let Some([cancel, install, _]) = self.update_legends.map(|l| l[self.light() as usize]) else {
            return;
        };
        match self.update {
            Some(UpdateState::Checking | UpdateState::Downloading(..)) => {
                self.draw_side_legend(cancel, false, self.legend_y(), out)
            }
            Some(UpdateState::Available(..)) => {
                self.draw_side_legend(cancel, false, self.legend_y(), out);
                self.draw_side_legend(install, true, self.legend_y(), out);
            }
            _ => {}
        }
    }

    fn draw_update_logo(&self, scene: UpdateScene, ground: f32, alpha: f32, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        let [r, g, b, _] = scene.logo_ground;
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: self.canvas().h,
            colour: [r, g, b, ground],
        });
        let (tex, w, h) = scene.logo;
        out.push(Draw::Tex {
            x: canvas.centred(w as f32).floor(),
            y: ((self.canvas().h as u32 - h) / 2) as f32,
            w: w as f32,
            h: h as f32,
            tex,
            alpha,
        });
    }

    fn draw_update_brand(
        &self,
        scene: UpdateScene,
        kind: Kind,
        at: Placed,
        alpha: f32,
        out: &mut Vec<Draw>,
    ) {
        out.push(Draw::Tex {
            x: at.x.round(),
            y: at.y.round(),
            w: at.w.round(),
            h: at.h.round(),
            tex: scene.carts[kind.index()].face,
            alpha,
        });
    }

    fn draw_update_progress(&self, at: Placed, out: &mut Vec<Draw>) {
        let w = (at.w * UPDATE_TRACK_WIDTH).round();
        let x = self.canvas().centred(w).round();
        let y = (at.y + at.h * UPDATE_TRACK_TOP).round();
        let gold = |c: [u8; 3]| [c[0], c[1], c[2], 255].map(|v| v as f32 / 255.0);
        let filled = (w * self.update_progress().unwrap_or(0.0)).round();
        for (w, y, h, colour) in [
            (w, y, 4.0, [0.20, 0.23, 0.26, 1.0]),
            (filled, y, 4.0, gold(slot_ui::CHECK_INK)),
            (filled, y + 3.0, 1.0, gold(slot_ui::CHECK_SHADE)),
        ] {
            if w > 0.0 {
                out.push(Draw::Rect { x, y, w, h, colour });
            }
        }
    }

    fn draw_update_cart(
        &self,
        cart: UpdateCart,
        at: Placed,
        turn: f32,
        alpha: f32,
        out: &mut Vec<Draw>,
    ) {
        let at = grown(at, TURN_PAD as f32 * at.w / CART_W as f32);
        out.push(Draw::Turned {
            x: at.x,
            y: at.y,
            w: at.w,
            h: at.h,
            tex: cart.cart,
            alpha,
            turn,
        });
    }

    fn draw_update_open(&self, scene: UpdateScene, open: f32, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        let board = slot_ui::board_at(canvas, open);
        let cart = scene.carts[self.update_chosen().unwrap_or(Kind::Slot).index()];
        for tex in [cart.interior, scene.board] {
            out.push(Draw::Tex {
                x: board.x,
                y: board.y,
                w: board.w,
                h: board.h,
                tex,
                alpha: 1.0,
            });
        }
        if let Some(picker) = &self.update_picker {
            self.draw_board_chip(
                board,
                slot_ui::seats(None),
                picker.pair(),
                &self.update_sockets,
                picker.chip(self.now()),
                &self.update_chips,
                Some(scene.chip),
                None,
                lift_of(open),
                out,
            );
        }
        let lit = self.update_clean().unwrap_or(0.0) * slot_ui::FINGERS.len() as f32;
        let k = board.w / slot_ui::BOARD_W as f32;
        for (i, (x0, x1)) in slot_ui::FINGERS.iter().enumerate() {
            let clean = (lit - i as f32).clamp(0.0, 1.0);
            if clean >= 1.0 {
                continue;
            }
            let [r, g, b] = TARNISH;
            out.push(Draw::Rect {
                x: board.x + x0 * k,
                y: board.y + slot_ui::FINGER_Y * k,
                w: (x1 - x0 + 1.0) * k,
                h: slot_ui::FINGER_H * k,
                colour: [r, g, b, TARNISH_ALPHA * (1.0 - clean)],
            });
        }
        let (lid, turn) = lid_at(canvas, open);
        self.draw_lid_shadow(lid, open, out);
        self.draw_update_cart(cart, lid, turn, 1.0, out);
    }

    fn draw_update_prompt(&self, out: &mut Vec<Draw>) {
        self.draw_question(&self.update_faces, out);
        let Some([cancel, install, back]) = self.update_legends.map(|l| l[self.light() as usize]) else {
            return;
        };
        match self.update {
            Some(UpdateState::Available(..)) => {
                self.draw_side_legend(cancel, false, self.legend_y(), out);
                self.draw_side_legend(install, true, self.legend_y(), out);
            }
            Some(UpdateState::Battery(_) | UpdateState::Return(_)) => {
                self.draw_side_legend(cancel, false, self.legend_y(), out);
                self.draw_side_legend(install, true, self.legend_y(), out);
            }
            Some(
                UpdateState::UpToDate
                | UpdateState::Failed(_)
                | UpdateState::CheckFailed
                | UpdateState::Notice(_),
            ) => self.draw_side_legend(back, false, self.legend_y(), out),
            _ => {}
        }
    }

    pub fn set_update_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.update_faces = faces;
    }

    pub fn set_update_scene(&mut self, scene: UpdateScene) {
        self.update_scene = Some(scene);
    }

    pub fn update_chip(&self) -> Option<usize> {
        let picker = self.update_picker.as_ref()?;
        picker.chip(self.now()).seated.map(Core::index)
    }

    pub fn update_clean(&self) -> Option<f32> {
        match self.update_chip() {
            Some(1) => self.update_progress(),
            _ => self.update_progress().map(|_| 0.0),
        }
    }

    pub fn update_versions(&self) -> Option<(String, String)> {
        match self.update.as_ref()? {
            UpdateState::Available(offers, i) => offers.get(*i),
            UpdateState::Downloading(r, _)
            | UpdateState::Cancelling(r, _)
            | UpdateState::Closing(r) => Some(r),
            _ => None,
        }
        .map(|r| (format!("v{}", r.running), format!("v{}", r.version)))
    }

    pub fn update_chosen(&self) -> Option<Kind> {
        match self.update.as_ref()? {
            UpdateState::Available(offers, i) => offers.get(*i).map(|r| r.kind),
            UpdateState::Downloading(r, _)
            | UpdateState::Cancelling(r, _)
            | UpdateState::Closing(r) => Some(r.kind),
            _ => None,
        }
    }

    pub fn set_update_chips(&mut self, sockets: Vec<TexId>, chips: Vec<TexId>) {
        self.update_sockets = sockets;
        self.update_chips = chips;
    }

    pub fn update_headline(&self) -> bool {
        matches!(self.update, Some(UpdateState::Available(..)))
    }

    /// Cancel, Install and Back, for the dark bar then for the light one.
    pub fn set_update_legends(&mut self, legends: [[(TexId, u32); 3]; 2]) {
        self.update_legends = Some(legends);
    }

    fn game_menu_input(&mut self, action: Action) {
        let Some(menu) = self.game_menu else {
            return;
        };
        match menu {
            GameMenu::Pick(role) => match action {
                Action::GbaDown(way @ (Btn::Left | Btn::Right)) => {
                    self.last_role = self.next_role(role, way == Btn::Right);
                    self.game_menu = Some(GameMenu::Pick(self.last_role));
                }
                Action::GbaDown(Btn::Select) => self.switch_hardware(),
                Action::GbaDown(Btn::A) => self.pick_link(role),
                Action::GbaDown(Btn::B) | Action::GameMenu => self.close_game_menu(),
                _ => {}
            },
            GameMenu::Working { .. } => {
                if action == Action::GbaDown(Btn::B) {
                    if self.join_wait.is_some() || self.ra_join.is_some() {
                        return self.close_game_menu();
                    }
                    if let Some(starting) = &mut self.starting {
                        starting.starter.cancel();
                    }
                    if let Some(reload) = &mut self.reload {
                        reload.cancelled = true;
                    }
                }
            }
            GameMenu::Linked { opened: true, .. } => match action {
                Action::GbaDown(Btn::A) => self.end_link_from_menu(),
                Action::GbaDown(Btn::B) | Action::GameMenu => self.close_game_menu(),
                _ => {}
            },
            GameMenu::Linked { .. } => {}
            GameMenu::Failed { .. } => {
                if matches!(
                    action,
                    Action::GbaDown(Btn::A) | Action::GbaDown(Btn::B) | Action::GameMenu
                ) {
                    self.close_game_menu();
                }
            }
            GameMenu::Unplug { .. } => {}
        }
    }

    pub fn start_link(&mut self, starter: LinkStarter, client_id: u16) {
        self.start_link_from(starter, client_id, self.now());
    }

    fn start_link_from(&mut self, starter: LinkStarter, client_id: u16, since: Millis) {
        if self.art_busy() {
            return self.refuse();
        }
        self.radio_down();
        self.stop_romm();
        self.release_radio();
        if let Some(mut old) = self.starting.replace(LinkStarting { starter, client_id }) {
            old.starter.cancel();
        }
        self.game_menu = Some(GameMenu::Working {
            role: LinkRow::from_client_id(client_id),
            step: LinkStep::Radio,
            since,
        });
    }

    fn switch_hardware(&mut self) {
        let Some(stem) = self.seated().map(str::to_string) else {
            return;
        };
        if !self.link_switchable(&stem) {
            return self.refuse();
        }
        let other = self.link_hardware.other();
        self.link_hardware = other;
        self.link_choices.insert(stem, other);
    }

    fn link_switchable(&self, stem: &str) -> bool {
        self.core == Core::Gpsp
            && self
                .auto_link(stem)
                .is_some_and(|(cart, _)| link_dual(&cart.code, &cart.title))
    }

    fn pick_link(&mut self, role: LinkRow) {
        self.pick_link_for(role, None);
    }

    fn pick_link_for(&mut self, role: LinkRow, join: Option<HostAp>) {
        let Some(stem) = self.seated().map(str::to_string) else {
            return;
        };
        if role == LinkRow::Host {
            eprintln!(
                "slot: invite: host pressed at {:.0} ms",
                crate::boot_time::ms()
            );
        }
        let since = self.working_role(role.client_id()).1;
        let loaded = self.link_loaded.unwrap_or("auto");
        let switching = self.link_core.is_some_and(|c| c != self.core);
        if crate::two_players::buttons_only(self.link_core.unwrap_or(self.core)) {
            let player = role.client_id() as u8;
            if self.link_player == Some(player) && !switching {
                return self.begin_role(role, join, since);
            }
            // A guest's is never kept: it is loaded again for the core of the host it found.
            let guest = crate::two_players::guest(self.core, self.link_player);
            if !guest && self.snapshot.as_ref().is_some_and(|s| !s.resume_trusted()) {
                return self.refuse_join(join);
            }
            self.link_player = Some(player);
            self.link_reload = Some((stem.clone(), loaded));
            self.reload = Some(Reload {
                stem,
                role,
                cancelled: false,
                from: self.link_hardware,
                from_serial: loaded,
                fallback: false,
                join,
            });
            self.game_menu = Some(GameMenu::Working {
                role,
                step: LinkStep::Radio,
                since,
            });
            return;
        }
        let (_, serial) = self.link_mode(&stem);
        if serial == loaded && !switching {
            return self.begin_role(role, join, since);
        }
        if self.snapshot.as_ref().is_some_and(|s| !s.resume_trusted()) {
            return self.refuse_join(join);
        }
        if switching {
            self.link_player = None;
        }
        self.link_reload = Some((stem.clone(), serial));
        self.reload = Some(Reload {
            stem,
            role,
            cancelled: false,
            from: self.link_hardware.other(),
            from_serial: loaded,
            fallback: false,
            join,
        });
        self.game_menu = Some(GameMenu::Working {
            role,
            step: LinkStep::Radio,
            since,
        });
    }

    fn begin_role(&mut self, role: LinkRow, join: Option<HostAp>, since: Millis) {
        if !role.is_retroarch() {
            self.ra_join = None;
        }
        match join {
            Some(ap) => self.start_join(ap, since),
            None => self.start_role(role, since),
        }
    }

    fn refuse_join(&mut self, join: Option<HostAp>) {
        if join.is_some() {
            self.close_game_menu();
        }
        self.refuse();
    }

    fn refuse_seated(&mut self) {
        self.close_game_menu();
        self.pending = None;
        self.kept_before_load_at = None;
        let caught = self.seat();
        let cart = match &mut self.phase {
            Phase::Playing { cart } => Some(std::mem::take(cart)),
            Phase::Doze { cart } => {
                *cart = None;
                None
            }
            _ => None,
        };
        if let Some(cart) = cart {
            self.refuse_out(cart, caught);
        }
    }

    fn close_game_menu(&mut self) {
        self.game_menu = None;
        self.ble_off();
        if self.prejoin.as_ref().is_some_and(|p| p.go_since.is_some()) {
            self.drop_prejoin();
        }
        if let Some(mut starting) = self.starting.take() {
            starting.starter.cancel();
        }
        if !self.link_active() {
            self.ra_join = None;
            self.radio.ask(RadioJob::Cool);
        }
        let uncollected =
            self.link_reload.is_some() && self.reload.as_ref().is_some_and(|r| !r.fallback);
        if uncollected {
            self.link_reload = None;
            self.reload = None;
        } else if let Some(reload) = &mut self.reload {
            reload.cancelled = true;
        }
    }

    fn working_role(&self, client_id: u16) -> (LinkRow, Millis) {
        match self.game_menu {
            Some(GameMenu::Working { role, since, .. }) => (role, since),
            _ => (LinkRow::from_client_id(client_id), self.now()),
        }
    }

    fn poll_link(&mut self) {
        let Some(mut starting) = self.starting.take() else {
            return;
        };
        match starting.starter.poll() {
            None => self.starting = Some(starting),
            Some(LinkProgress::At(step)) => {
                if let Some(GameMenu::Working { role, since, .. }) = self.game_menu {
                    self.game_menu = Some(GameMenu::Working { role, step, since });
                }
                self.starting = Some(starting);
            }
            Some(LinkProgress::Hosting(ap)) => {
                eprintln!(
                    "slot: invite: host hotspot up at {:.0} ms",
                    crate::boot_time::ms()
                );
                self.learn_game();
                self.session = Some(crate::invite::new_session());
                self.hosted = Some(ap);
                self.advertise();
                if self.hosted.is_some() {
                    eprintln!(
                        "slot: invite: host advert waits for the ROM CRC at {:.0} ms",
                        crate::boot_time::ms()
                    );
                }
                self.starting = Some(starting);
            }
            Some(LinkProgress::Ready(link)) => {
                self.ble_off();
                let (role, worked) = self.working_role(starting.client_id);
                self.game_menu = Some(GameMenu::Linked {
                    role,
                    worked,
                    since: self.now(),
                    opened: false,
                });
                self.begin_link(starting.client_id);
                self.link_transport = Some((starting.client_id, link));
            }
            Some(LinkProgress::Failed(LinkFail::Cancelled)) => {
                self.ble_off();
                self.game_menu = None;
            }
            Some(LinkProgress::Failed(LinkFail::RetroArch(why))) => self.retroarch_failed(why),
            Some(LinkProgress::Failed(fail)) => {
                self.ble_off();
                let (role, worked) = self.working_role(starting.client_id);
                self.game_menu = Some(GameMenu::Failed {
                    role,
                    fail,
                    worked,
                    since: self.now(),
                });
            }
        }
    }

    fn write_core(&self, core: Core) {
        let (Some(root), Some(cart)) = (
            self.root.clone(),
            self.shelf().carts.get(self.shelf().index),
        ) else {
            return;
        };
        if let Err(e) = slot_store::write_selected_core(&root, cart.platform, &cart.stem, core) {
            eprintln!("slot: core: could not write selected_core.txt: {e}");
        }
    }

    fn begin_power_off(&mut self) {
        self.abandon_server();
        self.close_studio();
        self.release_radio();
        if self.powering_off {
            return;
        }
        if self.link_active() {
            self.end_link();
        }
        self.radio_down();
        self.leave_save_question();
        self.leave_copies();
        self.close_game_menu();
        self.save_guide_spot();
        self.shut_booklet();
        self.rest_below();
        if self.rest_note() && self.notes.take().is_some() {
            self.keyboard = None;
        }
        self.remember_shelf();
        self.lid_power_off();
        self.powering_off = true;
        self.act_at = self.now() + SHUTDOWN_SHOW_MS;
        self.set_led(LedState::Off);
    }

    pub fn on_battery(&mut self, b: Battery) {
        if b.percent > BATTERY_CRITICAL || self.powering_off {
            return;
        }
        if matches!(b.charge, Charge::Charging | Charge::Full) {
            return;
        }
        self.flush_resume();
        self.begin_power_off();
    }

    fn doze_expired(&self) -> bool {
        if self.link_active() {
            return false;
        }
        let (Phase::Doze { .. }, Some(power)) = (&self.phase, &self.power) else {
            return false;
        };
        let timeout = match self.state.lid_off_min {
            Some(min) => min as Millis * 60_000,
            None => power.timeout().as_millis() as Millis,
        };
        self.now().saturating_sub(self.dozed_at) >= timeout
    }

    /// Waits for the writes under way.
    pub fn finish_writes(&mut self) {
        self.take_eject_write(true);
        self.session_start.settle(true);
        self.state_writer.flush();
        self.shot_writer.flush();
        self.take_pending_save(true);
        for (file, job) in std::mem::take(&mut self.core_save_left) {
            self.held_saves.write_closed(file, job, &self.card_writes);
        }
    }

    /// The core of the game `stem` is closed, and saved this in `file` as it did.
    pub fn core_save_left(&mut self, file: CoreFile, stem: String, sav: Vec<u8>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let job = Job {
            root,
            platform: file.platform(),
            core: file.core(),
            stem,
            sav: Some(sav),
            resume: Resume::Keep,
            verb: "core closed",
        };
        self.core_save_left.push((file, job));
    }

    fn write_core_save_left(&mut self) {
        let busy = self.eject_write.is_some() || self.pending_save.is_some();
        if busy || self.core_save_left.is_empty() {
            return;
        }
        let left = std::mem::take(&mut self.core_save_left);
        let (held, card) = (self.held_saves.clone(), self.card_writes.clone());
        self.save_on_a_thread(move || {
            for (file, job) in left {
                held.write_closed(file, job, &card);
            }
            SaveTurn::Other
        });
    }

    /// The game just saved: written at the next update rather than within the minute. False when
    /// no game can be saved now, to be asked again.
    pub fn save_soon(&mut self) -> bool {
        if self.seated().is_none() {
            return false;
        }
        self.autosave_at = self.now();
        true
    }

    /// [`Self::finish_writes`], then a last try at what the card refused: slot is about to stop.
    pub fn settle_saves(&mut self) {
        self.finish_state_work();
        self.finish_writes();
        self.settle_habits();
        if !self.held_saves.is_empty() {
            self.held_saves.retry(&self.card_writes);
        }
        if !self.held_states.is_empty() {
            self.held_states.retry(&self.held_saves, &self.card_writes);
        }
    }

    /// A save or a state is nowhere but in memory: it goes with the power, or with slot.
    fn only_in_memory(&self) -> bool {
        self.held_saves.exposed() || !self.held_states.is_empty()
    }

    fn still_to_write(&self) -> bool {
        !self.held_saves.is_empty() || !self.held_states.is_empty()
    }

    fn take_landed_states(&mut self) {
        let landed = self.held_states.take_landed();
        if landed.is_empty() {
            return;
        }
        // Why slot did not stop comes first while it holds: asked again, it goes with the save.
        if !self.only_copy() || self.hud.said(self.now()) != Some(Toast::OnlyCopy) {
            self.hud.toast(Toast::StateSaved, self.now());
        }
        // The undo of one of them is now to put back what it pushed out.
        if let Some((PendingUndo::Save { stamp, evicted }, _)) = &mut self.pending {
            let its = landed.into_iter().find(|l| l.entry.stamp == *stamp);
            if let Some(its) = its {
                *evicted = its.evicted;
            }
        }
    }

    /// The save thread's word once it is done, or now with `wait`. A save that changed on the
    /// card brings the resume state along: some cores keep the save in their states, and an
    /// older one would undo it after a power cut. A game that saves without end waits for the
    /// five minutes, or for the first minute it stops.
    fn take_pending_save(&mut self, wait: bool) {
        let done = self
            .pending_save
            .as_ref()
            .is_some_and(|h| wait || h.is_finished());
        if !done {
            return;
        }
        match self.pending_save.take().map(|h| h.join()) {
            Some(Ok(SaveTurn::Minute { changed })) => {
                if changed != (self.save_churns >= SAVE_CHURNS) {
                    self.resume_at = self.now();
                }
                self.save_churns = match changed {
                    true => self.save_churns.saturating_add(1),
                    false => 0,
                };
            }
            Some(Ok(SaveTurn::Retry)) if self.wants_resume() => self.resume_at = self.now(),
            _ => {}
        }
    }

    fn wants_resume(&self) -> bool {
        self.seated()
            .is_some_and(|stem| self.held_saves.wants_resume(self.platform, self.core, stem))
    }

    fn retry_saves(&mut self) {
        if self.pending_save.is_some() || self.eject_write.is_some() {
            return;
        }
        if self.now() < self.retry_saves_at || !(self.card_writes.failing() || self.still_to_write()) {
            return;
        }
        self.retry_saves_at = self.now() + RETRY_SAVES_MS;
        self.retry_settings();
        if !self.still_to_write() {
            return;
        }
        let (held, card) = (self.held_saves.clone(), self.card_writes.clone());
        let states = self.held_states.clone();
        self.save_on_a_thread(move || {
            if !held.is_empty() {
                held.retry(&card);
            }
            states.retry(&held, &card);
            SaveTurn::Retry
        });
    }

    /// Has what games were opened without read again. On a thread nothing waits for: a bad card
    /// may take seconds over each file.
    fn read_unread_again(&mut self) {
        if self.reading.as_ref().is_some_and(|h| !h.is_finished()) {
            return;
        }
        self.finish_reading();
        if self.now() < self.read_again_at || !self.held_saves.unread() {
            return;
        }
        let playing = self.seated_cart().map(|c| (c.platform, c.stem.clone()));
        let (held, card) = (self.held_saves.clone(), self.card_writes.clone());
        let read = move || {
            let playing = playing.as_ref().map(|(p, stem)| (*p, stem.as_str()));
            held.read_again(playing, &card);
        };
        match std::thread::Builder::new()
            .name("slot-reread".into())
            .spawn(read)
        {
            Ok(h) => self.reading = Some(h),
            Err(e) => eprintln!("slot: no thread to read the card again: {e}"),
        }
    }

    /// Waits for that thread, if it runs. For tests: a frame never does.
    pub fn finish_reading(&mut self) {
        if let Some(reading) = self.reading.take() {
            if reading.join().is_err() {
                eprintln!("slot: reading the card again went wrong");
            }
            self.read_again_at = self.now() + READ_AGAIN_MS;
        }
    }

    fn save_on_a_thread(&mut self, write: impl FnOnce() -> SaveTurn + Send + 'static) {
        match std::thread::Builder::new()
            .name("slot-autosave".into())
            .spawn(write)
        {
            Ok(h) => self.pending_save = Some(h),
            Err(e) => eprintln!("slot: autosave: no writer thread: {e}"),
        }
    }

    /// The seated game's save and resume state as they are now, `None` with no game.
    fn save_job(&self, stem: &str, resume: bool, verb: &'static str) -> Option<Job> {
        let (Some(root), Some(snapshot)) = (&self.root, &self.snapshot) else {
            return None;
        };
        // The save first: a state taken after it is never older than it.
        let began = std::time::Instant::now();
        let mut sav = trusted_sav(snapshot.as_ref(), verb);
        // Left where they are without a save to write: nothing goes over the card's then.
        if sav.is_some() {
            let saves = snapshot.displaced();
            self.held_saves.displaced(self.platform, stem, saves);
        }
        if !snapshot.resume_trusted() {
            self.held_saves
                .refused_resume(root, self.platform, self.core, stem);
        }
        let hung = sav.is_none() && began.elapsed() >= crate::emu::ANSWER_WAIT;
        let resume = match resume {
            // Keep the old resume playable only while the normal save has not advanced.
            _ if !self.permits(crate::hardcore::Aid::LoadState) => Resume::Missing,
            false => Resume::Keep,
            true if hung => Resume::Missing,
            // The one on the card is the one this core refused: it stays.
            true if !snapshot.resume_trusted() => {
                eprintln!("slot: {verb}: the core refused the resume it was given, not overwriting the saved one");
                Resume::Keep
            }
            true => match snapshot.state_and_save() {
                None => {
                    eprintln!("slot: {verb}: the core gave up no state");
                    Resume::Missing
                }
                // Asked again: the host's game may have come in while the state was taken.
                Some(_) if !snapshot.resume_trusted() => {
                    eprintln!("slot: {verb}: the core changed games, not overwriting the saved resume");
                    Resume::Keep
                }
                Some((state, with_it)) => {
                    // A Dreamcast state does not hold the memory card: with one of another
                    // instant, a game resumed as it saved would leave its file broken.
                    if with_it.is_some() && snapshot.save_ram_trusted() {
                        sav = with_it;
                    }
                    Resume::Write(state)
                }
            },
        };
        Some(Job {
            root: root.clone(),
            platform: self.platform,
            core: self.core,
            stem: stem.to_owned(),
            sav,
            resume,
            verb,
        })
    }

    pub fn held_saves(&self) -> &crate::held_saves::HeldSaves {
        &self.held_saves
    }

    pub fn held_states(&self) -> &crate::held_states::HeldStates {
        &self.held_states
    }

    pub fn card_writes(&self) -> &crate::card_log::CardWrites {
        &self.card_writes
    }

    /// Takes back the saves an earlier run could not write to this card.
    pub fn open_shelter(&self, place: &crate::save_shelter::Place) {
        if let Some(root) = &self.root {
            self.held_saves.open_shelter(place, root, &self.card_writes);
        }
    }

    /// The save the card gave for the game being opened.
    pub fn saw_save(&self, file: Option<CoreFile>, sav: Option<&[u8]>) {
        if let Some(cart) = self.seated_cart() {
            match file {
                Some(file) => self.held_saves.saw_core_file(file, &cart.stem, sav),
                None => self.held_saves.saw(cart.platform, &cart.stem, sav),
            }
        }
    }

    /// The save the card would not take for this game, if any: newer than the one on it.
    pub fn held_sav(&self, platform: Platform, stem: &str) -> Option<Vec<u8>> {
        self.held_saves.sav(platform, stem, &self.card_writes)
    }

    /// [`Self::held_sav`] for a file a core keeps by itself.
    pub fn held_core_file(&self, file: CoreFile, stem: &str) -> Option<Vec<u8>> {
        self.held_saves.core_file(file, stem, &self.card_writes)
    }

    pub fn held_resume(&self, platform: Platform, core: Core, stem: &str) -> Option<Vec<u8>> {
        self.held_saves
            .resume(platform, core, stem, &self.card_writes)
    }

    /// The resume state on the card would bring back a save older than the held one.
    pub fn resume_outdated(&self, platform: Platform, core: Core, stem: &str) -> bool {
        self.held_saves.ahead(platform, core, stem)
    }

    /// A save of an earlier run that does not come back. It waits while another can still be
    /// lost: that one is said first.
    fn missing_save(&self) -> Option<crate::save_shelter::Missing> {
        self.held_saves.missing().filter(|_| !self.only_in_memory())
    }

    /// The game whose save the card did not take, which waits in the same way.
    fn unsaved_outside(&self) -> Option<&(String, &'static str)> {
        self.outside_saves.unsaved().filter(|_| !self.only_in_memory())
    }

    /// What the card alarm names: the file that is not on the card, each in its turn, and why.
    /// No file, only why, for a card that is out with nothing to write.
    pub fn failing_save(&self) -> Option<(String, &'static str)> {
        if let Some(missing) = self.missing_save() {
            let file = missing.file?;
            let (stem, end) = match file.strip_suffix(".fs") {
                Some(stem) => (stem, "fs"),
                None => (file.strip_suffix(".sav").unwrap_or(&file), "sav"),
            };
            return Some((format!("{}.{end}", slot_store::clean_label(stem)), missing.cause));
        }
        if let Some(unsaved) = self.unsaved_outside() {
            return Some(unsaved.clone());
        }
        let named = self.failing_names.pick(&self.held_states.all_failing(&self.held_saves));
        named.or_else(|| self.card_out.then(|| (String::new(), crate::card_here::Away::Out.cause())))
    }

    fn autosave(&mut self) {
        self.autosave_at = self.now() + self.autosave_ms();
        self.state_writer.flush();
        self.take_pending_save(true);
        let resume = self.now() >= self.resume_at;
        if resume {
            self.resume_at = self.now() + RESUME_MS;
        }
        let verb = if resume { "autosave" } else { "in-game save" };
        let Some(job) = self.seated().and_then(|s| self.save_job(s, resume, verb)) else {
            return;
        };
        let (held, card) = (self.held_saves.clone(), self.card_writes.clone());
        self.save_on_a_thread(move || {
            let written = held.write(job, &card);
            match resume {
                true => SaveTurn::Other,
                false => SaveTurn::Minute {
                    changed: written.changed,
                },
            }
        });
    }

    pub fn flush_resume(&mut self) {
        self.finish_state_work();
        self.finish_writes();
        self.autosave_at = self.now() + self.autosave_ms();
        self.resume_at = self.now() + RESUME_MS;
        if let Some(job) = self.seated().and_then(|s| self.save_job(s, true, "flush")) {
            self.held_saves.write(job, &self.card_writes);
        }
    }

    fn ring(&self) -> Option<StateRing> {
        let (Some(root), Some(cart)) = (&self.root, self.seated()) else {
            return None;
        };
        Some(StateRing::new(root, self.platform, self.core, cart))
    }

    fn seated(&self) -> Option<&str> {
        match &self.phase {
            Phase::Playing { cart } | Phase::Polaroids { cart } => Some(cart),
            _ => None,
        }
    }

    fn entries(&self) -> Vec<StateEntry> {
        self.ring().map(|r| self.held_states.with(&r)).unwrap_or_default()
    }

    /// What the album shows: the saves, and the moments slot kept by itself among them by date.
    fn album_entries(&self) -> Vec<StateEntry> {
        let mut entries = self.entries();
        for kept in self.ring().map(|r| r.moments()).unwrap_or_default() {
            let at = entries.partition_point(|e| e.stamp > kept.stamp);
            entries.insert(at, kept);
        }
        entries
    }

    fn open_polaroids(&mut self) {
        if self.link_active() {
            return self.refuse();
        }
        self.session_start.settle(true);
        let entries = self.album_entries();
        if entries.is_empty() {
            return self.refuse();
        }
        let Phase::Playing { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        let mut p = Polaroids::new(entries);
        p.set_undo(self.undo_label());
        self.polaroids = Some(p);
        self.phase = Phase::Polaroids { cart };
        self.push_hint_faces();
    }

    fn close_polaroids(&mut self) {
        let Phase::Polaroids { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        let row = self.album_row();
        self.shut_guide();
        self.polaroids = None;
        self.shot_viewer = None;
        self.delete_prompt = false;
        self.phase = Phase::Playing { cart };
        if std::mem::take(&mut self.states_from_menu) {
            self.in_game_menu = Some(match self.in_game_skipped().contains(&row) {
                true => self.first_lit(row),
                false => row,
            });
        }
    }

    fn shot_input(&mut self, action: Action) {
        let canvas = self.canvas();
        let Some(mode) = self.shot_viewer.as_ref().map(ShotViewer::mode) else {
            return;
        };
        let pressed = match action {
            Action::Polaroids => return self.close_polaroids(),
            Action::ShelfLeft if mode != ShotMode::Zoomed => Btn::Left,
            Action::ShelfRight if mode != ShotMode::Zoomed => Btn::Right,
            Action::GbaDown(b) => b,
            Action::GbaUp(b) => {
                if let (Some((dx, dy)), Some(v)) = (pan_step(b), &mut self.shot_viewer) {
                    v.pan_hold(dx, dy, false);
                }
                return;
            }
            _ => return,
        };
        let Some(v) = &mut self.shot_viewer else {
            return;
        };
        if mode == ShotMode::Grid && v.selecting() {
            match (pressed, pan_step(pressed)) {
                (_, Some((dx, dy))) => v.grid_move(dx, dy, canvas),
                (Btn::A, _) => v.tick_selected(),
                (Btn::B | Btn::Select, _) => v.toggle_selecting(),
                (Btn::Y, _) if v.ticked_count() > 0 => self.delete_prompt = true,
                (Btn::Y, _) => self.refuse(),
                _ => {}
            }
            return;
        }
        match (mode, pressed, pan_step(pressed)) {
            (ShotMode::Grid, Btn::Select, _) => v.toggle_selecting(),
            (ShotMode::Grid, _, Some((dx, dy))) => v.grid_move(dx, dy, canvas),
            (ShotMode::Grid, Btn::A, _) => v.open(),
            (ShotMode::Grid, Btn::B, _) => self.close_polaroids(),
            (ShotMode::Grid | ShotMode::Full, Btn::Y, _) => {
                self.delete_prompt = v.selected().is_some()
            }
            (ShotMode::Full, Btn::Left, _) => v.step(-1),
            (ShotMode::Full, Btn::Right, _) => v.step(1),
            (ShotMode::Full | ShotMode::Zoomed, Btn::A, _) => v.zoom_in(canvas),
            (ShotMode::Full, Btn::B, _) => v.to_grid(canvas),
            (ShotMode::Zoomed, Btn::B, _) => v.zoom_out(canvas),
            (ShotMode::Zoomed, _, Some((dx, dy))) => {
                v.pan_tap(dx, dy, canvas);
                v.pan_hold(dx, dy, true);
            }
            _ => {}
        }
        if self.shot_viewer.as_ref().map(ShotViewer::mode) != Some(mode) {
            self.held_dir = None;
        }
    }

    /// The playing game's cheat file, when its core can run cheats.
    fn cheats_file(&self) -> Option<PathBuf> {
        let (Some(root), Some(cart)) = (&self.root, self.seated_cart()) else {
            return None;
        };
        if !cheats_run_on(cart.platform) {
            return None;
        }
        slot_store::find_cheats(root, cart.platform, &cart.stem)
    }

    /// The codes of the cheats left on, for a game starting: none when it has no cheats on.
    fn saved_cheat_codes(&self) -> Option<Vec<String>> {
        if !self.permits(crate::hardcore::Aid::Cheats) {
            return None;
        }
        let cheats = slot_store::read_cheats(&self.cheats_file()?).ok()?;
        let codes = slot_store::enabled_codes(&cheats);
        (!codes.is_empty()).then_some(codes)
    }

    fn open_cheats(&mut self) {
        if !self.allow_aid(crate::hardcore::Aid::Cheats) {
            return;
        }
        if self.link_active() {
            return self.refuse();
        }
        let Some(path) = self.cheats_file() else {
            self.has_cheats = false;
            return self.refuse();
        };
        let cheats = match slot_store::read_cheats(&path) {
            Ok(cheats) if !cheats.is_empty() => cheats,
            Ok(_) => return self.refuse(),
            Err(e) => {
                eprintln!("slot: cheats: {}: {e}", path.display());
                return self.refuse();
            }
        };
        self.cheats = Some(CheatList {
            path,
            cheats,
            selected: 0,
            focused_since: self.now(),
        });
    }

    fn cheats_input(&mut self, action: Action) {
        let now = self.now();
        let Some(list) = &mut self.cheats else {
            return;
        };
        let count = list.cheats.len().max(1);
        let selected = match action {
            Action::GbaDown(Btn::Up) => (list.selected + count - 1) % count,
            Action::GbaDown(Btn::Down) => (list.selected + 1) % count,
            Action::GbaDown(Btn::L1) => list.selected.saturating_sub(CHEAT_PAGE),
            Action::GbaDown(Btn::R1) => (list.selected + CHEAT_PAGE).min(count - 1),
            Action::GbaDown(Btn::A | Btn::Left | Btn::Right) => return self.toggle_cheat(),
            Action::GbaDown(Btn::B) => {
                self.cheats = None;
                return;
            }
            Action::QuickMenu => return self.tap_in_game_menu(None),
            _ => return,
        };
        if selected != list.selected {
            list.selected = selected;
            list.focused_since = now;
        }
    }

    fn toggle_cheat(&mut self) {
        if !self.allow_aid(crate::hardcore::Aid::Cheats) {
            return;
        }
        let Some(list) = &mut self.cheats else {
            return;
        };
        let Some(cheat) = list.cheats.get_mut(list.selected) else {
            return;
        };
        cheat.enabled = !cheat.enabled;
        let on = cheat.enabled;
        // One value per option: turning one on turns the option's other values off.
        if let Some(key) = slot_store::option_key(&cheat.code).filter(|_| on).map(str::to_string) {
            let picked = list.selected;
            for (at, other) in list.cheats.iter_mut().enumerate() {
                if at != picked && slot_store::option_key(&other.code) == Some(key.as_str()) {
                    other.enabled = false;
                }
            }
        }
        if let Err(e) = slot_store::write_cheats(&list.path, &list.cheats) {
            eprintln!("slot: cheats: {}: {e}", list.path.display());
        }
        self.cheats_wanted = Some(slot_store::enabled_codes(&list.cheats));
        let said = match on {
            true => Toast::CheatOn,
            false => Toast::CheatOff,
        };
        self.hud.toast(said, self.now());
    }

    /// Reads the game's notes and lists them. No note yet is a list with one row, to add one.
    fn open_notes(&mut self, cart: Option<Cart>) {
        if self.link_active() {
            return self.refuse();
        }
        let (Some(root), Some(cart)) = (&self.root, cart) else {
            return self.refuse();
        };
        let path = slot_store::note_file(root, cart.platform, &cart.stem);
        match crate::notes::Notes::open(path.clone(), self.now()) {
            Ok(notes) => self.notes = Some(notes),
            Err(e) => {
                eprintln!("slot: notes: {}: {e}", path.display());
                self.refuse();
            }
        }
    }

    fn notes_input(&mut self, action: Action) {
        use crate::notes::Asked;
        if action == Action::QuickMenu {
            return match self.phase {
                Phase::QuickMenu { .. } => self.notes = None,
                _ => self.tap_in_game_menu(None),
            };
        }
        let now = self.now();
        let Some(notes) = &mut self.notes else {
            return;
        };
        match notes.input(action, now) {
            Asked::Nothing => {}
            Asked::Type(kb) => self.keyboard = Some((kb, KeyboardFor::Note)),
            Asked::Refuse => self.refuse(),
            Asked::Close => self.notes = None,
        }
    }

    /// START on a note. One the card refuses stays at the keyboard, to try again.
    fn note_typed(&mut self, text: &str) {
        let now = self.now();
        let Some(notes) = &mut self.notes else {
            self.keyboard = None;
            return;
        };
        let kept = notes.keep(text, now);
        self.note_kept(kept);
    }

    fn note_kept(&mut self, kept: std::io::Result<()>) -> bool {
        let Err(e) = kept else {
            self.keyboard = None;
            return true;
        };
        if let Some(notes) = &self.notes {
            notes.failed(&e);
        }
        if let Some((kb, _)) = &mut self.keyboard {
            kb.refuse_for_now(crate::notes::NOT_SAVED);
        }
        false
    }

    /// Keeps the note being typed as the console stops, like the guide's place. False when the
    /// card refused it: it then stays at the keyboard, for the console woken again.
    fn rest_note(&mut self) -> bool {
        let now = self.now();
        let (Some(notes), Some((kb, KeyboardFor::Note))) = (&mut self.notes, &self.keyboard) else {
            return true;
        };
        let kept = notes.rest(&kb.text(), now);
        self.note_kept(kept)
    }

    /// The notes go with the game or its menu, whatever took them away.
    fn notes_tick(&mut self) {
        let over = match self.phase {
            Phase::Playing { .. } => self.in_game_menu.is_some(),
            Phase::QuickMenu { row } => row == QuickRow::GameNotes,
            Phase::Doze { .. } => true,
            _ => false,
        };
        if self.notes.is_some() && !over {
            self.rest_note();
            if matches!(self.keyboard, Some((_, KeyboardFor::Note))) {
                self.keyboard = None;
            }
            self.notes = None;
        }
    }

    fn booklet_of(&self, cart: Option<&Cart>) -> Option<PathBuf> {
        let (root, cart) = (self.root.as_ref()?, cart?);
        slot_store::find_booklet(root, cart.platform, &cart.stem)
    }

    fn box_of(&self, cart: Option<&Cart>) -> Vec<PathBuf> {
        match (&self.root, cart) {
            (Some(root), Some(cart)) => slot_store::box_pictures(root, cart.platform, &cart.stem),
            _ => Vec::new(),
        }
    }

    fn open_box(&mut self) {
        let Some(cart) = self.selected_cart() else {
            return self.refuse();
        };
        let sides = self.box_of(Some(cart));
        let mut box_view = slot_ui::Booklet::of_box(sides.len());
        box_view.use_crystal_case(cart.platform == Platform::Ps1 && !sides.is_empty());
        if let Some(report) = self.root.as_ref().and_then(|root| slot_store::BoxSave::read(root, cart)) {
            box_view.add_save_report(report);
        }
        self.booklet = Some((box_view, sides, None));
    }

    /// Opens the booklet at the page it was left at.
    fn open_booklet(&mut self, cart: Option<Cart>) {
        if self.reads_below() {
            return self.open_below(guide_below::Sheet::Pictures);
        }
        let (Some(root), Some(dir)) = (&self.root, self.booklet_of(cart.as_ref())) else {
            return self.refuse();
        };
        let pages = slot_store::booklet_pages(&dir);
        let at = slot_store::read_booklet_spot(root, &dir);
        self.booklet = Some((slot_ui::Booklet::new(pages.len(), at), pages, Some(dir)));
    }

    /// The keys of the guide: MENU is the help, Y the way out.
    fn booklet_input(&mut self, action: Action) {
        let canvas = self.canvas();
        let Some((b, ..)) = &mut self.booklet else {
            return;
        };
        let pressed = match action {
            Action::QuickMenu => return b.toggle_help(),
            Action::GbaDown(btn) => btn,
            _ => return,
        };
        if b.help() {
            if pressed == Btn::B {
                b.toggle_help();
            }
            return;
        }
        match pressed {
            Btn::X => b.toggle_crystal_case(),
            Btn::L1 => b.turn(-1),
            Btn::R1 => b.turn(1),
            Btn::A => b.zoom_by(1, canvas),
            Btn::B => b.zoom_by(-1, canvas),
            Btn::Left => b.pan(-1, 0, canvas),
            Btn::Right => b.pan(1, 0, canvas),
            Btn::Up => b.pan(0, -1, canvas),
            Btn::Down => b.pan(0, 1, canvas),
            Btn::Y => self.shut_booklet(),
            _ => {}
        }
    }

    /// Closes the booklet, its page kept for the next time.
    fn shut_booklet(&mut self) {
        let (Some((b, _, Some(dir))), Some(root)) = (self.booklet.take(), &self.root) else {
            return;
        };
        if let Err(e) = slot_store::write_booklet_spot(root, &dir, b.page()) {
            eprintln!("slot: booklet: {}: {e}", dir.display());
        }
    }

    /// The booklet goes with the game or its menu, whatever took them away, and when a link starts.
    fn booklet_tick(&mut self) {
        let over = match self.phase {
            Phase::Playing { .. } => self.in_game_menu == Some(QuickRow::Booklet),
            Phase::QuickMenu { row } => matches!(row, QuickRow::GameBooklet | QuickRow::GameBox | QuickRow::GamePreview),
            _ => false,
        };
        if self.booklet.is_some() && (!over || self.link_active()) {
            self.shut_booklet();
        }
    }

    fn draw_booklet(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let Some((b, ..)) = &self.booklet else {
            return;
        };
        b.draw(self.canvas(), ground, out);
        if !self.two_panels && !b.help() {
            slot_ui::draw_corners(
                self.canvas(),
                self.gauge(),
                self.hud_bolt,
                self.shelf_clock,
                out,
            );
        }
    }

    /// The booklet open, and the files of its pages.
    pub fn booklet(&self) -> Option<(&slot_ui::Booklet, &[PathBuf])> {
        self.booklet.as_ref().map(|(b, pages, _)| (b, &pages[..])).or_else(|| self.pictures_below())
    }

    fn booklet_drawn(&mut self) -> Option<&mut slot_ui::Booklet> {
        match self.booklet.is_some() {
            true => self.booklet.as_mut().map(|(b, ..)| b),
            false => self.pictures_below_mut(),
        }
    }

    pub fn set_booklet_page(&mut self, face: slot_ui::PageFace) {
        if let Some(b) = self.booklet_drawn() {
            b.set_face(face);
        }
    }

    pub fn set_booklet_count(&mut self, face: slot_ui::NetFace) {
        if let Some(b) = self.booklet_drawn() {
            b.set_count_face(face);
        }
    }

    pub fn set_booklet_faces(&mut self, faces: slot_ui::BookletFaces) {
        if let Some(b) = self.booklet_drawn() {
            b.set_faces(faces);
        }
    }

    /// The open list of notes, the latest first, and the row selected: 0 is the one that adds one.
    pub fn note_view(&self) -> Option<(&[String], usize)> {
        self.notes.as_ref().map(|n| (n.notes(), n.selected()))
    }

    pub fn set_note_rows(&mut self, rows: crate::notes::Rows) {
        if let Some(notes) = &mut self.notes {
            notes.rows = rows;
        }
    }

    /// The open cheat list as the frontend draws it: each cheat's name and whether it is on,
    /// and the one selected.
    pub fn cheat_view(&self) -> Option<(Vec<(String, bool)>, usize)> {
        let list = self.cheats.as_ref()?;
        let rows = list
            .cheats
            .iter()
            .map(|c| (c.desc.clone(), c.enabled))
            .collect();
        Some((rows, list.selected))
    }

    pub fn set_cheat_faces(&mut self, lines: Vec<slot_ui::NetLine>) {
        self.cheat_faces = lines;
    }

    /// Once a frame: Wi-Fi up lets the service reach the server; the shelf's plate follows the
    /// cart browsed; the sheet closes with the in-game menu.
    fn achievements_tick(&mut self) {
        let browsed = self.shelf().carts.get(self.shelf().index);
        let game = browsed
            .filter(|_| self.on_shelf())
            .map(crate::patch::shelf::game_key);
        let (now, online) = (self.now(), self.wifi_up());
        self.ach.tick(now, online, game.as_deref());
        let playing = matches!(self.phase, Phase::Playing { .. });
        if self.ach.sheet().is_some() && (!playing || self.in_game_menu.is_none()) {
            self.ach.close_sheet();
        }
    }

    fn open_achievements(&mut self) {
        let now = self.now();
        let game = self.seated_cart().map(crate::patch::shelf::game_key);
        if self.link_active() || !game.is_some_and(|game| self.ach.open_sheet(&game, now)) {
            self.refuse();
        }
    }

    fn achievements_input(&mut self, action: Action) {
        let now = self.now();
        let page = CHEAT_PAGE as i32;
        match action {
            Action::GbaDown(Btn::Up) => self.ach.move_sheet(-1, now),
            Action::GbaDown(Btn::Down) => self.ach.move_sheet(1, now),
            Action::GbaDown(Btn::L1) => self.ach.move_sheet(-page, now),
            Action::GbaDown(Btn::R1) => self.ach.move_sheet(page, now),
            Action::GbaDown(Btn::B) => self.ach.close_sheet(),
            Action::QuickMenu => self.tap_in_game_menu(None),
            _ => {}
        }
    }

    pub fn achievements(&self) -> &crate::achievements::Achievements {
        &self.ach
    }

    pub fn achievements_mut(&mut self) -> &mut crate::achievements::Achievements {
        &mut self.ach
    }

    pub fn take_cheats_wanted(&mut self) -> Option<Vec<String>> {
        let wanted = self.cheats_wanted.take();
        wanted.filter(|_| self.permits(crate::hardcore::Aid::Cheats))
    }

    /// The cheats the core offers as its own options (FinalBurn Neo reads the set's own cheat
    /// file): written to the game's cheat file so the Cheats page lists them, those that were on
    /// staying on and turned on again.
    pub fn adopt_option_cheats(&mut self, offered: &[(String, String, Vec<String>)]) {
        if !self.permits(crate::hardcore::Aid::Cheats) {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some((platform, stem)) = self.seated_cart().map(|c| (c.platform, c.stem.clone())) else {
            return;
        };
        let path = slot_store::find_cheats(&root, platform, &stem)
            .unwrap_or_else(|| slot_store::cheat_path(&root, platform, &stem));
        let saved = slot_store::read_cheats(&path).unwrap_or_default();
        let mut list = slot_store::merge_cheats(slot_store::option_cheat_list(offered), &saved);
        // A cheat put in the file by hand, not an option, stays.
        list.extend(saved.iter().filter(|c| slot_store::option_key(&c.code).is_none()).cloned());
        if list != saved {
            if let Err(e) = slot_store::write_cheats(&path, &list) {
                eprintln!("slot: cheats: {}: {e}", path.display());
                return;
            }
        }
        self.has_cheats = !list.is_empty();
        let codes = slot_store::enabled_codes(&list);
        if !codes.is_empty() {
            self.cheats_wanted = Some(codes);
        }
    }

    /// The game's description, None without one or when it says nothing. One that is there and
    /// cannot be read is an error, with its file.
    fn description_of(&self, cart: Option<&Cart>) -> Option<Result<String, String>> {
        let cart = cart?;
        let path = slot_store::find_about(self.root.as_deref()?, cart.platform, &cart.stem)?;
        match slot_store::read_about(&path) {
            Ok(text) => (!text.is_empty()).then_some(Ok(text)),
            Err(e) => Some(Err(format!("{}: {e}", path.display()))),
        }
    }

    /// One that cannot be read keeps its row, which says so.
    fn has_description_of(&self, cart: Option<&Cart>) -> bool {
        self.description_of(cart).is_some()
    }

    fn open_description(&mut self, shelf: bool) {
        if self.kid_locked() || self.link_active() {
            return self.refuse();
        }
        let cart = if shelf { self.selected_cart() } else { self.seated_cart() };
        let found = self.description_of(cart);
        if let Some(Err(why)) = &found {
            eprintln!("slot: description: {why}");
            self.hud.toast(Toast::DescriptionClosed, self.now());
            return self.refuse();
        }
        let Some(Ok(text)) = found else {
            if shelf {
                self.shelf_has_description = false;
            } else {
                self.has_description = false;
            }
            return self.refuse();
        };
        let mut guide = Guide::new(text.lines().map(str::to_owned).collect(), None, self.canvas());
        if !guide.wrap() {
            guide.toggle_wrap(self.canvas());
        }
        self.show_guide(guide, None, shelf);
    }

    fn shut_guide(&mut self) {
        self.save_guide_spot();
        self.guide = None;
    }

    fn save_guide_spot(&self) {
        let (Some((guide, Some(path))), Some(root)) = (&self.guide, &self.root) else {
            return;
        };
        if let Err(e) = slot_store::write_guide_spot(root, path, guide.spot()) {
            eprintln!("slot: guide: {}: {e}", path.display());
        }
    }

    fn guide_input(&mut self, action: Action) {
        let canvas = self.canvas();
        if action == Action::Guide {
            return self.close_guide_view();
        }
        let Some((g, _)) = &mut self.guide else {
            return;
        };
        let pressed = match action {
            Action::QuickMenu => return g.toggle_help(),
            Action::GbaDown(b) => b,
            Action::ShelfLeft => Btn::Left,
            Action::ShelfRight => Btn::Right,
            _ => return,
        };
        if g.help() {
            if pressed == Btn::B {
                g.toggle_help();
            }
            return;
        }
        match pressed {
            Btn::Up => g.scroll(-1, canvas),
            Btn::Down => g.scroll(1, canvas),
            Btn::Left => g.pan(-1, canvas),
            Btn::Right => g.pan(1, canvas),
            Btn::L1 => g.page(-1, canvas),
            Btn::R1 => g.page(1, canvas),
            Btn::A => {
                g.zoom_by(1, canvas);
            }
            Btn::B => {
                g.zoom_by(-1, canvas);
            }
            Btn::X => g.toggle_wrap(canvas),
            Btn::L2 | Btn::R2 => {
                if !g.chapter(if pressed == Btn::R2 { 1 } else { -1 }, canvas) {
                    self.refuse();
                }
            }
            Btn::Select => g.toggle_mark(),
            Btn::Start => {
                if !g.go_to_mark(canvas) {
                    self.refuse();
                }
            }
            Btn::Y => self.close_guide_view(),
            _ => {}
        }
    }

    fn close_guide_view(&mut self) {
        if self.guide_on_shelf() {
            self.shut_guide();
        } else {
            self.close_polaroids();
        }
    }

    pub fn guide(&self) -> Option<&Guide> {
        self.guide.as_ref().map(|(g, _)| g).or_else(|| self.text_below())
    }

    pub fn set_guide_page_face(&mut self, tex: TexId, view: slot_ui::GuideView) {
        let guide = match self.guide.is_some() {
            true => self.guide.as_mut().map(|(g, _)| g),
            false => self.text_below_mut(),
        };
        if let Some(g) = guide {
            g.set_page_face(tex, view);
        }
    }

    pub fn set_guide_hint_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.guide_hint_faces = faces;
    }

    pub fn set_guide_help_face(&mut self, face: (TexId, u32, u32), title: TexId) {
        self.guide_help_face = Some((face, title));
    }

    fn album_row(&self) -> QuickRow {
        if let Some((_, path)) = &self.guide {
            return if path.is_some() { QuickRow::Guide } else { QuickRow::GameDescription };
        }
        match self.shot_viewer {
            Some(_) => QuickRow::Screenshots,
            None => QuickRow::States,
        }
    }

    fn open_shots(&mut self) {
        if self.link_active() {
            return self.refuse();
        }
        let removing = self.shot_writer.removing();
        if !self.shot_dir().is_some_and(|s| s.any(&removing)) {
            self.has_shots = false;
            let skipped = self.in_game_skipped();
            if let Some(row) = self.in_game_menu.filter(|r| skipped.contains(r)) {
                self.in_game_menu = Some(self.first_lit(row));
            }
            return self.refuse();
        }
        self.shot_opens += 1;
        let Phase::Playing { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        self.in_game_menu = None;
        self.shot_viewer = Some(ShotViewer::new(Vec::new()));
        self.states_from_menu = true;
        self.phase = Phase::Polaroids { cart };
        self.list_shots_later();
        self.push_hint_faces();
    }

    /// The plate under the message on screen, for the albums, whose title leaves it the place.
    fn message_plate(&self) -> Option<[f32; 4]> {
        let now = self.now();
        self.hud.toast_visible(now).then(|| self.hud.plate_under(now))
    }

    fn delete_shot(&mut self) {
        let canvas = self.canvas();
        let Some(v) = &mut self.shot_viewer else {
            return;
        };
        let gone = match v.selecting() {
            true => v.remove_ticked(canvas),
            false => {
                let one = v.selected().cloned();
                v.remove_selected(canvas);
                one.into_iter().collect()
            }
        };
        let empty = v.is_empty();
        for e in gone {
            self.shot_writer.remove(e.path);
        }
        self.has_shots = !empty;
        if empty {
            self.close_polaroids();
        }
    }

    pub fn shots_to_delete(&self) -> usize {
        match &self.shot_viewer {
            Some(v) if v.selecting() => v.ticked_count(),
            Some(_) => 1,
            None => 0,
        }
    }

    pub fn shot_opens(&self) -> u64 {
        self.shot_opens
    }

    fn load_selected(&mut self) {
        let state = self
            .polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| e.state.clone());
        let refused = state.map(|state| self.load_file(&state)) == Some(false);
        if !refused {
            self.states_from_menu = false;
            self.close_polaroids();
        }
    }

    fn delete_selected(&mut self) {
        let selected = self
            .polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| (e.stamp.clone(), e.moment()));
        self.take_pending_save(true);
        let (Some((stamp, moment)), Some(ring)) = (selected, self.ring()) else {
            return;
        };
        let removed = match moment {
            Some(moment) => self.held_saves.card_in().and_then(|()| ring.remove_moment(moment)),
            None => self.remove_state(&ring, &stamp),
        };
        if let Err(e) = removed {
            eprintln!("slot: delete: {e}");
            return;
        }
        if moment.is_none() && self.undo_targets(&stamp) {
            self.pending = None;
        }
        self.refresh_albums();
        let Some(p) = &mut self.polaroids else {
            return;
        };
        p.remove_selected();
        if p.is_empty() {
            self.close_polaroids();
        }
    }

    /// The photos of the album, the one of a state the card has yet to take among them.
    pub fn polaroid_photos(&self) -> Vec<slot_ui::PhotoFace> {
        let photo = |e: &StateEntry| match self.held_states.thumb(&e.thumb) {
            Some(png) => slot_ui::photo_face_of(&png),
            None => slot_ui::photo_face(e),
        };
        self.polaroid_entries().iter().map(photo).collect()
    }

    /// The date of a moment slot keeps by itself: after the one it replaces, and after every
    /// other polaroid of the game, those the card has yet to take among them.
    fn moment_stamp(&self, ring: &StateRing) -> String {
        let now = self.wall_secs();
        let saved: Vec<_> = self.held_states.with(ring).into_iter().map(|e| e.stamp).collect();
        let mut taken = saved.clone();
        taken.extend(ring.moments().into_iter().map(|e| e.stamp));
        let stamp = free_stamp(&taken, now);
        if slot_store::is_stamp(&stamp) {
            return stamp;
        }
        // One of them is dated at the end of time: nothing can be dated after it.
        free_stamp(&saved, now)
    }

    /// Off the card, or out of memory when the card has yet to take it.
    fn remove_state(&self, ring: &StateRing, stamp: &str) -> std::io::Result<()> {
        let held = self.held_states.forget(&ring.entry(stamp).state, &self.card_writes);
        let removed = self.held_saves.card_in().and_then(|()| ring.remove(stamp));
        match held {
            // The card may have had it all the same, had only the room for it been missing.
            true => Ok(()),
            false => removed,
        }
    }

    /// A protected state is first given back by the button that protected it.
    fn ask_to_delete(&mut self) {
        match self.polaroids.as_ref().and_then(|p| p.selected()) {
            Some(e) if e.protected => self.say_protected(),
            selected => self.delete_prompt = selected.is_some(),
        }
    }

    fn say_protected(&mut self) {
        self.hud.toast(Toast::StateProtected, self.now());
        self.refuse();
    }

    /// Protects the save on screen, or gives it back. The moments slot keeps by itself are
    /// replaced by the next one, and cannot be.
    fn toggle_protected(&mut self) {
        let selected = self.polaroids.as_ref().and_then(|p| p.selected());
        let save = selected.filter(|e| e.moment().is_none()).cloned();
        let (Some(save), Some(ring)) = (save, self.ring()) else {
            return self.refuse();
        };
        // Its mark would be alone on the card, or go with the next try to write the state.
        if self.held_states.state(&save.state).is_some() {
            self.hud.toast(Toast::StateWaits, self.now());
            return self.refuse();
        }
        let done = self.held_saves.card_in().and_then(|()| match save.protected {
            true => ring.unprotect(&save.stamp).map(|()| true),
            false => ring.protect(&save.stamp),
        });
        self.card_writes.wrote("protect state", &done);
        let said = match (done, save.protected) {
            (Ok(true), true) => Toast::StateUnprotected,
            (Ok(true), false) => Toast::StateProtected,
            (Ok(false), _) => {
                self.hud.toast(Toast::ProtectedFull, self.now());
                return self.refuse();
            }
            (Err(e), _) => {
                eprintln!("slot: protect: {e}");
                return self.refuse();
            }
        };
        if let Some(p) = &mut self.polaroids {
            p.set_protected(!save.protected);
        }
        self.hud.toast(said, self.now());
    }

    fn undo_targets(&self, stamp: &str) -> bool {
        match self.pending.as_ref() {
            Some((PendingUndo::Save { stamp: pending, .. }, _)) => pending == stamp,
            _ => false,
        }
    }

    fn load_newest(&mut self) {
        if !self.allow_aid(crate::hardcore::Aid::LoadState) {
            return;
        }
        let Some(newest) = self.entries().first().map(|e| e.state.clone()) else {
            return self.refuse();
        };
        self.load_file(&newest);
    }

    fn reset_game(&mut self) {
        if self.link_active() {
            return self.refuse();
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let prior = self.may_load_state().then(|| snapshot.state()).flatten();
        snapshot.reset();
        self.hud.toast(Toast::GameReset, self.now());
        if let Some(prior) = prior {
            self.pending = Some((PendingUndo::Reset { prior }, self.now()));
        }
    }

    fn load_file(&mut self, state: &Path) -> bool {
        if !self.allow_aid(crate::hardcore::Aid::LoadState) {
            return false;
        }
        if !self.may_load_state() {
            self.refuse();
            return false;
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let bytes = match self.held_states.state(state).map_or_else(|| std::fs::read(state), Ok) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("slot: load: {e}");
                self.refuse();
                return false;
            }
        };
        let prior = snapshot.state();
        let (mut kept, mut lost) = (false, false);
        if let (Some(prior), Some(ring)) = (&prior, self.ring()) {
            let before = ring.before_load();
            // A load made right after another one starts from a state just loaded: the moment
            // worth keeping is still the one from before the first. Each such load holds the
            // window open, so trying one state after another never costs that first moment.
            let now = self.now();
            let just_loaded = self
                .kept_before_load_at
                .is_some_and(|at| now.saturating_sub(at) <= UNDO_GRACE_MS);
            if just_loaded && before.is_some() {
                self.kept_before_load_at = Some(now);
            } else if self.keep_before_load(&ring, prior) {
                self.has_states = true;
                self.kept_before_load_at = Some(now);
                kept = true;
            } else {
                lost = true;
            }
        }
        snapshot.load(bytes);
        let said = if lost { Toast::StateLoadedNoWayBack } else { Toast::StateLoaded };
        self.hud.toast(said, self.now());
        if let Some(prior) = prior {
            self.pending = Some((PendingUndo::Load { prior, kept }, self.now()));
        }
        true
    }

    /// Writes the moment before a load beside the ring, dated after the one it replaces: were
    /// power lost before the old one goes, the latest of the two is still the right one. True
    /// once it is on the card, even when the old one would not go (the card alarm says so).
    fn keep_before_load(&self, ring: &StateRing, prior: &[u8]) -> bool {
        let thumb = self.snapshot.as_ref().and_then(|s| s.thumb()).unwrap_or_default();
        let stamp = self.moment_stamp(ring);
        if let Err(e) = self.held_saves.card_in() {
            eprintln!("slot: before load: {e}");
            return false;
        }
        let kept = ring.keep_before_load(prior, &thumb, &stamp);
        self.card_writes.wrote("before load", &kept);
        if let Err(e) = &kept {
            eprintln!("slot: before load: {e}");
        }
        kept.is_ok() || ring.before_load().is_some_and(|e| e.stamp == stamp)
    }

    pub fn shot_requested(&self) -> bool {
        self.shot_wanted
    }

    pub fn shot_taken(&mut self, w: u32, h: u32, rgba: Vec<u8>) {
        self.shot_wanted = false;
        let Some(shots) = self.shot_dir() else {
            return;
        };
        let mut ms = self.wall_secs() * 1000 + i64::from(system_subsec_ms());
        if let Some(last) = self.last_shot.filter(|&last| ms <= last) {
            ms = last + 1;
        }
        self.shot_writer.write(crate::shot_writer::Shot {
            path: shots.path(&slot_store::shot_stamp(ms)),
            w,
            h,
            rgba,
        });
        self.last_shot = Some(ms);
        self.has_shots = true;
        self.hud.toast(Toast::ShotCaptured, self.now());
    }

    pub fn flush_shots(&self) {
        self.shot_writer.flush();
    }

    fn save_state(&mut self) {
        self.session_start.settle(true);
        // A held one may be landing: its date and its place in the ring are to be known.
        self.take_pending_save(true);
        self.take_landed_states();
        let (Some(ring), Some(snapshot)) = (self.ring(), &self.snapshot) else {
            return;
        };
        if !snapshot.resume_trusted() {
            eprintln!("slot: save: the core refused the resume it was given, not pushing a state");
            return self.refuse();
        }
        let Some(state) = snapshot.state() else {
            eprintln!("slot: save: the core gave up no state");
            return self.refuse();
        };
        // Asked again: the host's game may have come in while the state was taken.
        if !snapshot.resume_trusted() {
            eprintln!("slot: save: the core changed games, not pushing a state");
            return self.refuse();
        }
        let thumb = snapshot.thumb().unwrap_or_default();
        let mut taken: Vec<_> = self.entries().into_iter().map(|e| e.stamp).collect();
        let mut stamp = free_stamp(&taken, self.wall_secs());
        // Never the date of a moment slot kept by itself: two polaroids would share a title.
        let moments = ring.moments();
        if moments.iter().any(|e| e.stamp == stamp) {
            taken.extend(moments.into_iter().map(|e| e.stamp));
            stamp = free_stamp(&taken, self.wall_secs());
        }
        let stem = self.seated().unwrap_or_default();
        let state = QuickState::new(ring, stem, state, thumb, &stamp);
        let written = self.held_states.write(state, &self.held_saves, &self.card_writes);
        let (said, evicted) = match written {
            Ok(evicted) => (Toast::StateSaved, evicted),
            Err(Kept::Yes) => (Toast::StateWaits, None),
            Err(Kept::OverOldest) => (Toast::OldestStateLost, None),
            Err(Kept::No) => return self.refuse(),
        };
        self.has_states = true;
        self.has_saves = true;
        self.hud.toast(said, self.now());
        self.pending = Some((PendingUndo::Save { stamp, evicted }, self.now()));
    }

    pub fn undo_available(&self, now: Millis) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_sub(*at) <= UNDO_GRACE_MS)
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        if !self.undo_available(self.now()) {
            return None;
        }
        match self.pending.as_ref()?.0 {
            PendingUndo::Save { .. } => Some("undo save"),
            PendingUndo::Load { .. } => Some("undo load"),
            PendingUndo::Reset { .. } => Some("undo reset"),
        }
    }

    pub fn set_legend_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.legend_faces = faces;
        self.push_hint_faces();
    }

    /// What the tag on a save says, not protected then protected.
    pub fn set_protect_faces(&mut self, faces: [(TexId, u32, u32); 2]) {
        self.protect_faces = Some(faces);
        self.push_hint_faces();
    }

    pub fn set_undo_face(&mut self, face: Option<(TexId, u32)>) {
        self.undo_face = face;
        self.push_hint_faces();
    }

    fn push_hint_faces(&mut self) {
        let mut faces = self.legend_faces.clone();
        faces.extend(self.undo_face);
        if let Some(v) = &mut self.shot_viewer {
            v.set_hint_faces(self.shot_hint_faces.clone());
            v.set_tick_face(self.shot_tick_face);
        }
        if let Some(p) = &mut self.polaroids {
            p.set_hint_faces(faces);
            p.set_protect_faces(self.protect_faces);
        }
    }

    pub fn shot_viewer(&self) -> Option<&ShotViewer> {
        self.shot_viewer.as_ref()
    }

    pub fn set_shot_face(&mut self, face: Option<(TexId, u32, u32)>) {
        if let Some(v) = &mut self.shot_viewer {
            v.set_face(face);
        }
    }

    pub fn set_shot_thumb(&mut self, path: &std::path::Path, face: Option<(TexId, u32, u32)>) {
        if let Some(v) = &mut self.shot_viewer {
            v.set_thumb(path, face);
        }
    }

    pub fn set_shot_count_face(&mut self, face: Option<(TexId, u32)>) {
        if let Some(v) = &mut self.shot_viewer {
            v.set_count_face(face);
        }
    }

    pub fn set_shot_tick_face(&mut self, face: (TexId, u32, u32)) {
        self.shot_tick_face = Some(face);
        self.push_hint_faces();
    }

    pub fn set_delete_shot_text(&mut self, title: (TexId, u32, u32), detail: (TexId, u32, u32)) {
        self.delete_shot_text = Some([title, detail]);
    }

    pub fn delete_shot_lines(&self) -> Option<(String, &'static str)> {
        if !self.delete_prompt || self.shot_viewer.is_none() {
            return None;
        }
        Some(match self.shots_to_delete() {
            1 => (
                "Delete this screenshot?".to_string(),
                "It cannot be brought back.",
            ),
            n => (
                format!("Delete {n} screenshots?"),
                "They cannot be brought back.",
            ),
        })
    }

    pub fn set_shot_hint_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.shot_hint_faces = faces;
        self.push_hint_faces();
    }

    pub fn shot_wants_full(&self) -> Option<&std::path::Path> {
        self.shot_viewer
            .as_ref()
            .filter(|v| v.mode() != ShotMode::Grid)
            .and_then(|v| v.selected())
            .map(|e| e.path.as_path())
    }

    pub fn set_delete_shot_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.delete_shot_faces = faces;
    }

    pub fn set_icon_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_icons(faces);
    }

    pub fn set_toast_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_toasts(faces);
    }

    pub fn toast(&self) -> Option<Toast> {
        self.hud.said(self.now())
    }

    pub fn card_alarm(&self) -> bool {
        self.hud.alarmed()
    }

    pub fn alarm_toast(&self) -> Option<Toast> {
        self.hud.alarm_toast()
    }

    pub fn undo(&mut self, now: Millis) {
        if matches!(&self.pending, Some((PendingUndo::Load { .. } | PendingUndo::Reset { .. }, _)))
            && !self.allow_aid(crate::hardcore::Aid::LoadState)
        {
            return;
        }
        if !self.undo_available(now) {
            self.pending = None;
            return;
        }
        if matches!(
            &self.pending,
            Some((PendingUndo::Load { .. } | PendingUndo::Reset { .. }, _))
        ) && !self.may_load_state()
        {
            return self.refuse();
        }
        // A held state may be landing, with what it pushes out.
        self.take_pending_save(true);
        self.take_landed_states();
        self.said_after_a_wait();
        if self.undoes_protected() {
            return self.say_protected();
        }
        let Some((what, _)) = self.pending.take() else {
            return;
        };
        let kept_undone = matches!(&what, PendingUndo::Load { kept: true, .. });
        let said = match &what {
            PendingUndo::Save { .. } => Toast::SaveUndone,
            PendingUndo::Load { .. } => Toast::LoadUndone,
            PendingUndo::Reset { .. } => Toast::ResetUndone,
        };
        let done = match what {
            PendingUndo::Save { stamp, evicted } => self.undo_save(&stamp, evicted),
            PendingUndo::Load { prior, .. } | PendingUndo::Reset { prior } => {
                if let Some(snapshot) = &self.snapshot {
                    snapshot.load(prior);
                }
                // Back in the very moment the card keeps: the next load keeps its own.
                if kept_undone {
                    self.kept_before_load_at = None;
                }
                self.states_from_menu = false;
                self.snapshot.is_some()
            }
        };
        if done {
            self.hud.toast(said, self.now());
        }
        self.refresh_albums();
        self.close_polaroids();
    }

    /// The save to take back has been protected since.
    fn undoes_protected(&self) -> bool {
        self.entries().iter().any(|e| e.protected && self.undo_targets(&e.stamp))
    }

    /// True once the save is off the card and the one it pushed out is back.
    fn undo_save(&mut self, stamp: &str, evicted: Option<Evicted>) -> bool {
        let Some(ring) = self.ring() else {
            return false;
        };
        if let Err(e) = self.remove_state(&ring, stamp) {
            eprintln!("slot: undo: {e}");
            return false;
        }
        let Some((stamp, state, thumb)) = evicted else {
            return true;
        };
        if let Err(e) = ring.put_back(&state, &thumb, &stamp) {
            eprintln!("slot: undo: {e}");
            return false;
        }
        true
    }

    pub fn polaroid_entries(&self) -> &[StateEntry] {
        match &self.polaroids {
            Some(p) => &p.entries,
            None => &[],
        }
    }

    pub fn set_polaroid_faces(&mut self, faces: Vec<TexId>) {
        if let Some(p) = &mut self.polaroids {
            p.set_faces(faces);
        }
    }

    pub fn polaroid_stamp(&self) -> Option<&str> {
        if let Some(v) = &self.shot_viewer {
            return v.selected().map(|e| e.stamp.as_str());
        }
        self.polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| e.stamp.as_str())
    }

    pub fn polaroid_title(&self, now: &str) -> String {
        if let Some(v) = &self.shot_viewer {
            return v.title(now, self.state.clock_24h);
        }
        self.polaroids
            .as_ref()
            .map_or_else(String::new, |p| p.title(now, self.state.clock_24h))
    }

    /// The date under the title of a moment slot kept by itself, `None` for a save.
    pub fn polaroid_date(&self) -> Option<String> {
        let states = self.polaroids.as_ref().filter(|_| self.shot_viewer.is_none())?;
        states.date(self.state.clock_24h)
    }

    pub fn set_polaroid_title_face(&mut self, face: TexId) {
        if let Some(v) = &mut self.shot_viewer {
            v.set_title_face(Some(face));
        }
        if let Some(p) = &mut self.polaroids {
            p.set_title_face(Some(face));
        }
    }
}

/// Where slot and `launch_frontend.sh` leave each other notes, until the console goes off.
pub(crate) fn run_dir() -> PathBuf {
    std::env::var_os("SLOT_RUN").map_or_else(|| PathBuf::from("/run"), PathBuf::from)
}

fn system_subsec_ms() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_millis())
}

fn pan_step(b: Btn) -> Option<(i32, i32)> {
    match b {
        Btn::Left => Some((-1, 0)),
        Btn::Right => Some((1, 0)),
        Btn::Up => Some((0, -1)),
        Btn::Down => Some((0, 1)),
        _ => None,
    }
}

/// What the save thread did.
enum SaveTurn {
    /// The game's save, written on its own.
    Minute { changed: bool },
    /// Another try at what the card refused.
    Retry,
    Other,
}

fn trusted_sav(snapshot: &dyn Snapshot, verb: &str) -> Option<Vec<u8>> {
    // Already refused: nothing to ask the core for, and nothing new to say.
    if !snapshot.save_ram_trusted() {
        return None;
    }
    let sav = snapshot.save_ram();
    if snapshot.save_ram_trusted() {
        return sav;
    }
    if sav.is_some() {
        eprintln!(
            "slot: {verb}: the core refused the save ram it was given, not overwriting the saved one"
        );
    }
    None
}

fn up(level: u8, step: u8, max: u8) -> u8 {
    level.saturating_add(step).min(max)
}

fn blending_value(blending: Blending) -> QuickValue {
    match blending {
        Blending::Off => QuickValue::Off,
        Blending::Mix => QuickValue::Mix,
        Blending::Ghosting => QuickValue::Ghosting,
    }
}

fn scale_value(scale: Scale) -> QuickValue {
    match scale {
        Scale::SpFrame => QuickValue::SpFrame,
        Scale::Integer => QuickValue::Integer,
        Scale::Fit => QuickValue::Fit,
        Scale::FullScreen => QuickValue::FullScreen,
    }
}

fn stretch_value(stretch: Stretch) -> QuickValue {
    match stretch {
        Stretch::Classic => QuickValue::Classic,
        Stretch::FullScreen => QuickValue::FullScreen,
    }
}

fn shader_toast(shader: Shader) -> Toast {
    match shader {
        Shader::Off => Toast::ShaderOff,
        Shader::Lcd3x => Toast::ShaderLcd3x,
        Shader::Grid => Toast::ShaderGrid,
        Shader::Dot => Toast::ShaderDot,
        Shader::Simpletex => Toast::ShaderSimpletex,
        Shader::Shimmerless => Toast::ShaderShimmerless,
        Shader::Crisp => Toast::FilterCrisp,
        Shader::Sharp => Toast::FilterSharp,
        Shader::Smooth => Toast::FilterSmooth,
        Shader::Scanlines => Toast::FilterScanlines,
        Shader::Crt => Toast::FilterCrt,
        Shader::Lcd => Toast::FilterLcd,
        Shader::LcdPsp => Toast::FilterLcdPsp,
        Shader::OldTvLow => Toast::FilterOldTvLow,
        Shader::OldTvMedium => Toast::FilterOldTvMedium,
        Shader::OldTvHigh => Toast::FilterOldTvHigh,
        Shader::ClearPixelsLow => Toast::FilterClearPixelsLow,
        Shader::ClearPixelsMedium => Toast::FilterClearPixelsMedium,
        Shader::ClearPixelsHigh => Toast::FilterClearPixelsHigh,
    }
}

fn profile_value(profile: Profile) -> QuickValue {
    match profile {
        Profile::Off => QuickValue::Off,
        Profile::Handheld => QuickValue::ProfileHandheld,
        Profile::LivingRoom => QuickValue::ProfileLivingRoom,
        Profile::Vivid => QuickValue::ProfileVivid,
        Profile::Evening => QuickValue::ProfileEvening,
    }
}

fn shader_value(shader: Shader) -> QuickValue {
    match shader {
        Shader::Off => QuickValue::Off,
        Shader::Lcd3x => QuickValue::Lcd3x,
        Shader::Grid => QuickValue::Grid,
        Shader::Dot => QuickValue::Dot,
        Shader::Simpletex => QuickValue::Simpletex,
        Shader::Shimmerless => QuickValue::Shimmerless,
        Shader::Crisp => QuickValue::Crisp,
        Shader::Sharp => QuickValue::Sharp,
        Shader::Smooth => QuickValue::Smooth,
        Shader::Scanlines => QuickValue::Scanlines,
        Shader::Crt => QuickValue::Crt,
        Shader::Lcd => QuickValue::Lcd1x,
        Shader::LcdPsp => QuickValue::Lcd1xPsp,
        Shader::OldTvLow => QuickValue::OldTvLow,
        Shader::OldTvMedium => QuickValue::OldTvMedium,
        Shader::OldTvHigh => QuickValue::OldTvHigh,
        Shader::ClearPixelsLow => QuickValue::ClearPixelsLow,
        Shader::ClearPixelsMedium => QuickValue::ClearPixelsMedium,
        Shader::ClearPixelsHigh => QuickValue::ClearPixelsHigh,
    }
}

fn sound_value(level: u8) -> QuickValue {
    match level {
        0 => QuickValue::Off,
        n => QuickValue::level(n),
    }
}

fn tint_alpha(tint: WallpaperTint) -> f32 {
    match tint {
        WallpaperTint::Off => 0.0,
        WallpaperTint::Low => 0.25,
        WallpaperTint::Medium => 0.45,
        WallpaperTint::High => 0.65,
    }
}

fn ff_next(from: u8, right: bool) -> u8 {
    let n = FF_SPEEDS.len();
    let at = FF_SPEEDS.iter().position(|&v| v == from).unwrap_or(0);
    FF_SPEEDS[if right {
        (at + 1) % n
    } else {
        (at + n - 1) % n
    }]
}

fn clock_screen(utc: i64, state: &SlotState, networked: bool, from_menu: bool) -> Phase {
    Phase::SetClock {
        picker: ClockPicker::new(utc, state.zone, state.clock_24h)
            .with_network_time(networked.then_some(state.network_time)),
        seed: utc - utc.rem_euclid(60),
        from_menu,
    }
}

extern "C" {
    fn tzset();
}

fn tell_libc_the_zone(zone: slot_store::Zone) {
    std::env::set_var("TZ", zone.posix());
    unsafe { tzset() };
}

fn system_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn free_stamp(taken: &[String], now: i64) -> String {
    let newest = taken.iter().filter_map(|s| parse_stamp(s)).max();
    let mut secs = newest.map_or(now, |n| now.max(n + 1));
    let mut stamp = format_stamp(secs);
    while taken.contains(&stamp) {
        secs += 1;
        stamp = format_stamp(secs);
    }
    stamp
}

const OVERLAY_RESCAN: std::time::Duration = std::time::Duration::from_secs(1);

struct OverlayScan {
    platform: Platform,
    frame: (u32, u32),
    at: std::time::Instant,
    entries: Vec<slot_store::OverlayEntry>,
}

pub fn overlay_slot(platform: Platform) -> usize {
    match platform {
        Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => 0,
        Platform::Gb => 1,
        Platform::Gbc => 2,
        #[cfg(feature = "nds")]
        Platform::Nds => 3,
    }
}

fn bezel_slot(platform: Platform) -> usize {
    match platform {
        Platform::Gba | Platform::Gbav | Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo | Platform::Port | Platform::Tic80 => 0,
        #[cfg(feature = "nds")]
        Platform::Nds => 0,
        Platform::Gb => 1,
        Platform::Gbc => 2,
    }
}

fn keyed(u: f32, keys: &[(f32, [f32; 3])]) -> [f32; 3] {
    if u <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let ((a, va), (b, vb)) = (pair[0], pair[1]);
        if u <= b {
            let k = slot_ui::ease(((u - a) / (b - a)).clamp(0.0, 1.0));
            return [0, 1, 2].map(|i| va[i] + (vb[i] - va[i]) * k);
        }
    }
    keys[keys.len() - 1].1
}

const DS_RISE_END: f32 = 0.26;
const DS_GLIDE_FROM: f32 = 0.33;
const DS_GLIDE_END: f32 = 0.52;
const DS_PUSH_FROM: f32 = 0.60;
const DS_PUSH_END: f32 = 1.0 - DS_CLICK_GAP_S / DS_INSERT_FLY_S;
const DS_RELEASE_FROM: f32 = 0.95;
const DS_LINE_UP: f32 = -180.0;
const DS_OFF_TOP: f32 = -720.0;
const DS_PRESS: f32 = 10.0;
const DS_PRESS_END: f32 = 0.25 / DS_EJECT_FLY_S;
const DS_LATCH_END: f32 = DS_PRESS_END + DS_CLICK_GAP_S / DS_EJECT_FLY_S;
const DS_SPRUNG: f32 = DS_LATCH_END + 0.3 / DS_EJECT_FLY_S;

fn ds_insert_bottom(seat: f32) -> Option<[f32; 3]> {
    (seat < DS_RISE_END).then(|| [(seat / DS_RISE_END).powf(2.2), 1.0, 1.0])
}

fn ds_insert_top(seat: f32) -> Option<[f32; 3]> {
    let span = |a: f32, b: f32| ((seat - a) / (b - a)).clamp(0.0, 1.0);
    if seat < DS_GLIDE_FROM {
        return None;
    }
    if seat < DS_GLIDE_END {
        let k = 1.0 - (1.0 - span(DS_GLIDE_FROM, DS_GLIDE_END)).powi(3);
        let s = 1.1 - 0.05 * k;
        return Some([DS_OFF_TOP + (DS_LINE_UP - DS_OFF_TOP) * k, s, s]);
    }
    if seat < DS_PUSH_FROM {
        return Some([DS_LINE_UP, 1.05, 1.05]);
    }
    if seat < DS_PUSH_END {
        let k = span(DS_PUSH_FROM, DS_PUSH_END).powi(2);
        let s = 1.05 - 0.05 * k;
        return Some([DS_LINE_UP + (DS_PRESS - DS_LINE_UP) * k, s, s]);
    }
    if seat < DS_RELEASE_FROM {
        return Some([DS_PRESS, 1.0, 1.0]);
    }
    let k = 1.0 - (1.0 - span(DS_RELEASE_FROM, 1.0)).powi(2);
    Some([DS_PRESS * (1.0 - k), 1.0, 1.0])
}

fn ds_eject_top(u: f32) -> Option<[f32; 3]> {
    if u >= DS_SPRUNG {
        return None;
    }
    if u < DS_PRESS_END {
        return Some([DS_PRESS * slot_ui::ease(u / DS_PRESS_END), 1.0, 1.0]);
    }
    if u < DS_LATCH_END {
        return Some([DS_PRESS, 1.0, 1.0]);
    }
    let k = (u - DS_LATCH_END) / (DS_SPRUNG - DS_LATCH_END);
    let e = 1.0 - (1.0 - k).powi(3);
    Some([DS_PRESS + (DS_OFF_TOP - DS_PRESS) * e, 1.0, 1.0])
}

fn ds_eject_bottom(u: f32) -> Option<[f32; 3]> {
    (u >= 0.68).then(|| {
        if u < 0.88 {
            let k = 1.0 - (1.0 - (u - 0.68) / 0.2).powi(3);
            return [1.0 - k, 1.0, 1.0];
        }
        keyed(
            u,
            &[
                (0.88, [0.0, 1.0, 1.0]),
                (0.92, [0.0, 1.02, 0.97]),
                (0.96, [0.016, 1.0, 1.0]),
                (1.0, [0.0, 1.0, 1.0]),
            ],
        )
    })
}

fn bios_of(bios: &[(Core, u32)], core: Core) -> u32 {
    bios.iter()
        .find(|(c, _)| *c == core)
        .map_or(0, |(_, crc)| *crc)
}

fn ui_lang(language: Language) -> slot_ui::i18n::Lang {
    match language {
        Language::French => slot_ui::i18n::Lang::Fr,
        Language::English => slot_ui::i18n::Lang::En,
    }
}

#[path = "guide_below.rs"]
mod guide_below;
#[path = "guide_open.rs"]
mod guide_open;
#[path = "kid_games.rs"]
mod kid_games;
#[path = "headset_menu.rs"]
mod headset_menu;
#[path = "phone_pad_menu.rs"]
mod phone_pad_menu;
pub use ra_join::friend_lines;
#[path = "ra_join.rs"]
mod ra_join;
#[path = "preview_open.rs"]
mod preview_open;
#[path = "shelf_collections.rs"]
mod shelf_collections;
#[path = "collection_wall.rs"]
pub mod collection_wall;
#[path = "wall_opening.rs"]
mod wall_opening;
#[path = "shelf_order.rs"]
mod shelf_order;

#[path = "ambience.rs"]
mod ambience;
#[path = "shelf_view.rs"]
mod shelf_view;
#[path = "slow_state.rs"]
mod slow_state;

#[path = "first_steps.rs"]
pub mod first_steps;
#[path = "mystery.rs"]
pub mod mystery;

#[cfg(test)]
#[path = "search_wall_checks.rs"]
mod search_wall_checks;
