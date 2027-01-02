use slot_gfx::Canvas;
use slot_store::GbColors;

use crate::hud::{HUD_INK, PLATE_H};
use crate::icon::{haloed, haloed_with, icon_coverage, gold_ink, Icon, HALO_PX, WARNING_INK};
use crate::lettering;
use crate::text;
use crate::{CartFace, QuickRow};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Toast {
    StateSaved,
    StateLoaded,
    /// The moment before that load could not be kept.
    StateLoadedNoWayBack,
    /// The card would not take it: it is tried again.
    StateWaits,
    /// One more waits for the card, and the oldest of them was let go.
    OldestStateLost,
    GameReset,
    ShotCaptured,
    ShotFailed,
    NeedsGpsp,
    NeedsMgba,
    NoLink,
    NoWifi,
    LinkEnded,
    PeerEnded,
    BiosMismatch,
    LinkSplit,
    LinkGarbled,
    ColourOn,
    ColourOff,
    ShaderOff,
    ShaderLcd3x,
    ShaderGrid,
    ShaderDot,
    ShaderSimpletex,
    ShaderShimmerless,
    CardUnwritable,
    CardRepair,
    CardRepairCharge,
    SaveMissing,
    CardRepaired,
    CardRepairFailed,
    Forgotten,
    Collection,
    KidUnlocked,
    TintOff,
    TintLow,
    TintMedium,
    TintHigh,
    FilterCrisp,
    FilterSharp,
    FilterSmooth,
    FilterScanlines,
    FilterCrt,
    FilterLcd,
    FilterLcdPsp,
    FilterOldTvLow,
    FilterOldTvMedium,
    FilterOldTvHigh,
    FilterClearPixelsLow,
    FilterClearPixelsMedium,
    FilterClearPixelsHigh,
    PictureFit,
    PictureFill,
    Finished,
    ToTry,
    Playing,
    OnHold,
    NoStatus,
    CheatOn,
    CheatOff,
    SyncLinked,
    SyncBadCode,
    SyncNotFound,
    SyncDone,
    SyncNothing,
    SyncFailed,
    SyncWaits,
    SyncUnlinked,
    RaSignInFailed,
    RaSignOutFailed,
    CableLoose,
    ConnectionLost,
    CableLooseSafe,
    ConnectionLostSafe,
    PeerEndedSafe,
    SaveUndone,
    LoadUndone,
    ResetUndone,
    SaveNotChanged,
    SavePutBack,
    NoCopies,
    SaveOfChd,
    SaveNotKnown,
    SaveTooBig,
    DescriptionClosed,
    GuideClosed,
    OnlyCopy,
    StateProtected,
    StateUnprotected,
    ProtectedFull,
    HardcoreBlocked,
    HardcoreNext,
    HardcoreFresh,
    /// The game could not keep up: Preemptive Frames was lowered until it ends.
    ReactiveEased,
    /// The game could not keep up: nothing is recorded for Rewind until it ends.
    RewindStopped,
    /// Said before a state that takes seconds, while the screen can still say it.
    StateSaving,
    StateLoading,
    Palette(GbColors),
    Duplicate(QuickRow),
}

impl Toast {
    const FIXED: [Toast; 97] = [
        Toast::StateSaved,
        Toast::StateLoaded,
        Toast::StateLoadedNoWayBack,
        Toast::StateWaits,
        Toast::OldestStateLost,
        Toast::GameReset,
        Toast::ShotCaptured,
        Toast::ShotFailed,
        Toast::NeedsGpsp,
        Toast::NeedsMgba,
        Toast::NoLink,
        Toast::NoWifi,
        Toast::LinkEnded,
        Toast::PeerEnded,
        Toast::BiosMismatch,
        Toast::LinkSplit,
        Toast::LinkGarbled,
        Toast::ColourOn,
        Toast::ColourOff,
        Toast::ShaderOff,
        Toast::ShaderLcd3x,
        Toast::ShaderGrid,
        Toast::ShaderDot,
        Toast::ShaderSimpletex,
        Toast::ShaderShimmerless,
        Toast::CardUnwritable,
        Toast::CardRepair,
        Toast::CardRepairCharge,
        Toast::SaveMissing,
        Toast::CardRepaired,
        Toast::CardRepairFailed,
        Toast::Forgotten,
        Toast::Collection,
        Toast::KidUnlocked,
        Toast::TintOff,
        Toast::TintLow,
        Toast::TintMedium,
        Toast::TintHigh,
        Toast::FilterCrisp,
        Toast::FilterSharp,
        Toast::FilterSmooth,
        Toast::FilterScanlines,
        Toast::FilterCrt,
        Toast::FilterLcd,
        Toast::FilterLcdPsp,
        Toast::PictureFit,
        Toast::PictureFill,
        Toast::Finished,
        Toast::ToTry,
        Toast::Playing,
        Toast::OnHold,
        Toast::NoStatus,
        Toast::CheatOn,
        Toast::CheatOff,
        Toast::SyncLinked,
        Toast::SyncBadCode,
        Toast::SyncNotFound,
        Toast::SyncDone,
        Toast::SyncNothing,
        Toast::SyncFailed,
        Toast::SyncWaits,
        Toast::SyncUnlinked,
        Toast::RaSignInFailed,
        Toast::RaSignOutFailed,
        Toast::CableLoose,
        Toast::ConnectionLost,
        Toast::CableLooseSafe,
        Toast::ConnectionLostSafe,
        Toast::PeerEndedSafe,
        Toast::SaveUndone,
        Toast::LoadUndone,
        Toast::ResetUndone,
        Toast::SaveNotChanged,
        Toast::SavePutBack,
        Toast::NoCopies,
        Toast::SaveOfChd,
        Toast::SaveNotKnown,
        Toast::SaveTooBig,
        Toast::DescriptionClosed,
        Toast::GuideClosed,
        Toast::OnlyCopy,
        Toast::StateProtected,
        Toast::StateUnprotected,
        Toast::ProtectedFull,
        Toast::FilterOldTvLow,
        Toast::FilterOldTvMedium,
        Toast::FilterOldTvHigh,
        Toast::FilterClearPixelsLow,
        Toast::FilterClearPixelsMedium,
        Toast::FilterClearPixelsHigh,
        Toast::HardcoreBlocked,
        Toast::HardcoreNext,
        Toast::HardcoreFresh,
        Toast::ReactiveEased,
        Toast::RewindStopped,
        Toast::StateSaving,
        Toast::StateLoading,
    ];

    pub fn all() -> Vec<Toast> {
        Self::FIXED
            .into_iter()
            .chain(GbColors::all().map(Toast::Palette))
            .chain(bound_rows().map(Toast::Duplicate))
            .collect()
    }

    pub fn index(self) -> usize {
        match self {
            Toast::Palette(p) => Self::FIXED.len() + p.index(),
            Toast::Duplicate(row) => {
                Self::FIXED.len()
                    + GbColors::all().count()
                    + bound_rows().position(|r| r == row).unwrap_or(0)
            }
            fixed => Self::FIXED.iter().position(|t| *t == fixed).unwrap_or(0),
        }
    }

    pub fn icon(self) -> Option<Icon> {
        match self {
            Toast::Duplicate(_)
            | Toast::ShotFailed
            | Toast::SyncBadCode
            | Toast::SyncFailed
            | Toast::SaveNotChanged
            | Toast::DescriptionClosed
            | Toast::GuideClosed
            | Toast::RaSignInFailed
            | Toast::RaSignOutFailed => Some(Icon::Alert),
            Toast::ShotCaptured => Some(Icon::Camera),
            _ => None,
        }
    }

    pub fn alarm(self) -> bool {
        matches!(
            self,
            Toast::CardUnwritable
                | Toast::CardRepair
                | Toast::CardRepairCharge
                | Toast::SaveMissing
        )
    }

    pub fn hold_ms(self) -> crate::hud::Millis {
        match self {
            Toast::CardRepaired | Toast::CardRepairFailed => REPAIR_HOLD_MS,
            Toast::Duplicate(_) | Toast::KidUnlocked | Toast::OnlyCopy | Toast::DescriptionClosed | Toast::GuideClosed => {
                WARNING_HOLD_MS
            },
            Toast::ReactiveEased | Toast::RewindStopped => WARNING_HOLD_MS,
            Toast::TintOff | Toast::TintLow | Toast::TintMedium | Toast::TintHigh => TINT_HOLD_MS,
            _ => crate::hud::HUD_MS,
        }
    }

    pub fn detail(self) -> Option<&'static str> {
        match self {
            Toast::CardUnwritable => Some("Progress is not being saved"),
            Toast::CardRepair => Some("Press SELECT + START to repair"),
            Toast::CardRepairCharge => Some("Charge the battery to repair"),
            Toast::SaveMissing => Some("Your last progress did not come back"),
            _ => None,
        }
    }

    /// A line of its own under the text: the save was checked on the card as the link ended, or
    /// what to do.
    pub fn second(self) -> Option<&'static str> {
        match self {
            Toast::CableLooseSafe | Toast::ConnectionLostSafe | Toast::PeerEndedSafe => {
                Some("Your save is safe")
            }
            Toast::DescriptionClosed => Some("Too long or unreadable"),
            Toast::GuideClosed => Some("Too big or unreadable"),
            Toast::OnlyCopy => Some("Do it again to go on anyway"),
            Toast::ReactiveEased | Toast::RewindStopped => Some("Too heavy for this game"),
            _ => None,
        }
    }

    /// The same words, with the line that says the save is safe.
    pub fn with_save_safe(self) -> Toast {
        match self {
            Toast::CableLoose => Toast::CableLooseSafe,
            Toast::ConnectionLost => Toast::ConnectionLostSafe,
            Toast::PeerEnded => Toast::PeerEndedSafe,
            other => other,
        }
    }

    pub fn text(self) -> String {
        match self {
            Toast::Duplicate(row) if row.game_button().is_some() => {
                let button = row.game_button().map_or(row.label(), |b| b.label());
                format!("Same as Console {button}")
            }
            // Only a DS game has buttons that may take one of its own.
            #[cfg(feature = "nds")]
            Toast::Duplicate(row) if row.local_game_button().is_some() => {
                let button = row.local_game_button().map_or(row.label(), |b| b.name_on(slot_store::Platform::Nds));
                format!("Same as {button}")
            }
            Toast::Duplicate(row) => format!("Same as {}", row.label()),
            other => other.fixed_text().to_string(),
        }
    }

    fn fixed_text(self) -> &'static str {
        match self {
            Toast::StateSaved => "State Saved",
            Toast::StateLoaded => "State Loaded",
            Toast::StateLoadedNoWayBack => "Loaded but no way back kept",
            Toast::StateWaits => "State not saved yet",
            Toast::OldestStateLost => "Oldest state lost",
            Toast::GameReset => "Game Reset",
            Toast::ShotCaptured => "Screenshot Captured",
            Toast::ShotFailed => "Screenshot Failed",
            Toast::NeedsGpsp => "Please switch to gpSP",
            Toast::NeedsMgba => "Please switch to mGBA",
            Toast::NoLink => "No link support",
            Toast::NoWifi => "This device has no Wi-Fi",
            Toast::LinkEnded => "Link ended",
            Toast::PeerEnded | Toast::PeerEndedSafe => "Your friend unplugged",
            Toast::BiosMismatch => "BIOS does not match",
            Toast::LinkSplit => "The games went out of step",
            Toast::LinkGarbled => "Link stopped: unreadable data",
            Toast::ColourOn => "Correction On",
            Toast::ColourOff => "Correction Off",
            Toast::ShaderOff => "Shader: Off",
            Toast::ShaderLcd3x => "Shader: LCD",
            Toast::ShaderGrid => "Shader: Grid",
            Toast::ShaderDot => "Shader: Dot",
            Toast::ShaderSimpletex => "Shader: Simpletex",
            Toast::ShaderShimmerless => "Shader: Shimmerless",
            Toast::CardUnwritable => "Can't write to SD card",
            Toast::CardRepair | Toast::CardRepairCharge => "Can't write to SD card",
            Toast::SaveMissing => "A save is missing",
            Toast::CardRepaired => "SD card repaired",
            Toast::CardRepairFailed => "Card repair failed",
            Toast::Forgotten => "Network forgotten",
            Toast::Collection => "Collection",
            Toast::KidUnlocked => "Kid Mode is off until restart",
            Toast::TintOff => "Wallpaper Tint: Off",
            Toast::TintLow => "Wallpaper Tint: 25%",
            Toast::TintMedium => "Wallpaper Tint: 45%",
            Toast::TintHigh => "Wallpaper Tint: 65%",
            Toast::FilterCrisp => "Filter: Crisp",
            Toast::FilterSharp => "Filter: Sharp",
            Toast::FilterSmooth => "Filter: Smooth",
            Toast::FilterScanlines => "Filter: Scanlines",
            Toast::FilterCrt => "Filter: CRT",
            Toast::FilterLcd => "Filter: LCD 1x",
            Toast::FilterLcdPsp => "Filter: LCD PSP",
            Toast::FilterOldTvLow => "Filter: Old TV 1",
            Toast::FilterOldTvMedium => "Filter: Old TV 2",
            Toast::FilterOldTvHigh => "Filter: Old TV 3",
            Toast::FilterClearPixelsLow => "Filter: Clear pixels 1",
            Toast::FilterClearPixelsMedium => "Filter: Clear pixels 2",
            Toast::FilterClearPixelsHigh => "Filter: Clear pixels 3",
            Toast::PictureFit => "Picture: 4:3",
            Toast::PictureFill => "Picture: Fill",
            Toast::Finished => "Finished!",
            Toast::ToTry => "To Try",
            Toast::Playing => "Playing",
            Toast::OnHold => "On Hold",
            Toast::NoStatus => "No status",
            Toast::CheatOn => "Cheat on",
            Toast::CheatOff => "Cheat off",
            Toast::SyncLinked => "Console linked",
            Toast::SyncBadCode => "Wrong code",
            Toast::SyncNotFound => "No console found",
            Toast::SyncDone => "Synced",
            Toast::SyncNothing => "Already in sync",
            Toast::SyncFailed => "Sync failed",
            Toast::SyncWaits => "Sync waits for the card",
            Toast::SyncUnlinked => "Console unlinked",
            Toast::RaSignInFailed => "Sign-in failed",
            Toast::RaSignOutFailed => "Could not sign out",
            Toast::CableLoose | Toast::CableLooseSafe => "The cable came loose",
            Toast::ConnectionLost | Toast::ConnectionLostSafe => "Lost the connection",
            Toast::SaveUndone => "Save Undone",
            Toast::LoadUndone => "Load Undone",
            Toast::ResetUndone => "Reset Undone",
            Toast::SaveNotChanged => "Save not changed",
            Toast::SavePutBack => "Save put back",
            Toast::NoCopies => "No copy of this game",
            Toast::SaveOfChd => "CHD: save not recognized",
            Toast::SaveNotKnown => "Save not recognized",
            Toast::SaveTooBig => "Save too big to keep",
            Toast::DescriptionClosed => "Description not opened",
            Toast::GuideClosed => "Guide not opened",
            Toast::OnlyCopy => "A game is not saved",
            Toast::StateProtected => "State protected",
            Toast::StateUnprotected => "Protection removed",
            Toast::ProtectedFull => "10 protected states at most",
            Toast::HardcoreBlocked => "Hardcore: blocked",
            Toast::HardcoreNext => "Hardcore next game",
            Toast::HardcoreFresh => "Hardcore: no resume",
            Toast::ReactiveEased => "Preemptive Frames lowered",
            Toast::RewindStopped => "Rewind turned off",
            Toast::StateSaving => "Saving State",
            Toast::StateLoading => "Loading State",
            Toast::Palette(p) => p.label(),
            Toast::Duplicate(_) => "",
        }
    }
}

fn bound_rows() -> impl Iterator<Item = QuickRow> {
    QuickRow::ALL.into_iter().filter(|r| r.binds())
}

const REPAIR_HOLD_MS: crate::hud::Millis = 6_000;
const WARNING_HOLD_MS: crate::hud::Millis = 4_000;
pub const TINT_HOLD_MS: crate::hud::Millis = 1_000;

const TOAST_W: u32 = 400;
const TOAST_H: u32 = 28;
const TOAST_PX: f32 = 20.0;
const TOAST_MIN_PX: f32 = 12.0;
const ICON_GAP: u32 = 8;
const TOAST_ICON_PX: f32 = 22.0;

const ALARM_W: u32 = 560;
const ALARM_H: u32 = 44;
const ALARM_PX: f32 = 32.0;
const DETAIL_H: u32 = 30;
const DETAIL_PX: f32 = 20.0;

struct Setting {
    w: u32,
    h: u32,
    px: f32,
    min_px: f32,
    lines: usize,
}

fn setting(toast: Toast) -> Setting {
    match toast.alarm() {
        true => Setting {
            w: ALARM_W,
            h: ALARM_H,
            px: ALARM_PX,
            min_px: ALARM_PX,
            lines: 1,
        },
        false => Setting {
            w: TOAST_W,
            h: TOAST_H,
            px: TOAST_PX,
            min_px: TOAST_MIN_PX,
            lines: 2,
        },
    }
}

fn layout_for(font: &fontdue::Font, toast: Toast, said: &str) -> text::Layout {
    let s = setting(toast);
    let room = toast
        .icon()
        .and_then(|i| icon_coverage(i, TOAST_ICON_PX))
        .map_or(s.w, |(_, iw, _)| s.w.saturating_sub(iw + ICON_GAP));
    if let Some(second) = toast.second() {
        return stacked(font, said, second, room as f32, &s);
    }
    match s.lines {
        1 => lettering::fit(font, said, room as f32, 1, s.px, s.min_px),
        _ => lettering::fit_even(font, said, room as f32, s.px, s.min_px),
    }
}

/// `first` over `second`, each whole on its own line, both at the size of the smaller.
fn stacked(
    font: &fontdue::Font,
    first: &str,
    second: &str,
    room: f32,
    s: &Setting,
) -> text::Layout {
    let line = |said: &str| lettering::fit(font, said, room, 1, s.px, s.min_px);
    let (a, b) = (line(first), line(second));
    let lines = vec![a.lines.join(" "), b.lines.join(" ")];
    let longer = lines[1].chars().count() > lines[0].chars().count();
    let set = match b.px < a.px || (b.px == a.px && longer) {
        true => b,
        false => a,
    };
    text::Layout { lines, ..set }
}

pub fn toast_lines(toast: Toast, said: &str) -> usize {
    text::label_font().map_or(1, |font| layout_for(font, toast, said).lines.len().max(1))
}

/// The words' own width with the icon beside them, for a frame that fits them.
pub fn toast_ink_width(toast: Toast, said: &str) -> f32 {
    let Some(font) = text::label_font() else {
        return 0.0;
    };
    let layout = layout_for(font, toast, said);
    let words = layout.lines.iter().map(|l| lettering::width(font, &layout, l));
    let icon = toast.icon().and_then(|i| icon_coverage(i, TOAST_ICON_PX));
    words.fold(0.0, f32::max) + icon.map_or(0.0, |(_, w, _)| (w + ICON_GAP) as f32)
}

pub fn toast_band(lines: usize) -> f32 {
    PLATE_H + TOAST_H as f32 * lines.saturating_sub(1) as f32
}

pub fn toast_rect(canvas: Canvas, toast: Toast) -> (f32, f32, f32, f32) {
    toast_rect_lines(canvas, toast, toast_lines(toast, &toast.text()))
}

pub fn toast_rect_lines(canvas: Canvas, toast: Toast, lines: usize) -> (f32, f32, f32, f32) {
    let (w, h) = toast_box_lines(toast, lines);
    let (w, h) = (w as f32, h as f32);
    let middle = match toast.alarm() {
        true => canvas.h / 2.0,
        false => toast_band(lines) / 2.0,
    };
    (canvas.centred(w), middle - h / 2.0, w, h)
}

pub fn toast_box(toast: Toast) -> (u32, u32) {
    toast_box_lines(toast, toast_lines(toast, &toast.text()))
}

fn toast_box_lines(toast: Toast, lines: usize) -> (u32, u32) {
    let s = setting(toast);
    (
        s.w + 2 * HALO_PX,
        s.h * lines as u32 + detail_h(toast) + 2 * HALO_PX,
    )
}

fn detail_h(toast: Toast) -> u32 {
    match toast.detail() {
        Some(_) => DETAIL_H,
        None => 0,
    }
}

pub fn toast_face(toast: Toast) -> CartFace {
    toast_face_text(toast, &toast.text())
}

pub fn toast_face_text(toast: Toast, said: &str) -> CartFace {
    let Some(font) = text::label_font() else {
        return CartFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let s = setting(toast);
    let icon = toast.icon().and_then(|i| icon_coverage(i, TOAST_ICON_PX));
    let layout = layout_for(font, toast, said);
    let tall = s.h * layout.lines.len().max(1) as u32;
    let (mut cov, tinted) = match icon {
        Some(icon) => beside(icon, font, &layout, s.w, s.h),
        None => (rows(s.w, s.h, &layout), 0..0),
    };
    if let Some(detail) = toast.detail() {
        cov.extend(detail_line(font, detail));
    }
    if tinted.is_empty() || toast.icon() != Some(Icon::Alert) {
        return haloed(&cov, s.w, tall + detail_h(toast), HUD_INK);
    }
    let warning = gold_ink(WARNING_INK);
    haloed_with(&cov, s.w, tall + detail_h(toast), |x, _| {
        match tinted.contains(&(x as u32)) {
            true => warning,
            false => HUD_INK,
        }
    })
}

/// [`toast_rect`] for the card alarm, one line taller when it names the file that failed.
pub fn alarm_rect(canvas: Canvas, toast: Toast, named: bool) -> (f32, f32, f32, f32) {
    let (x, y, w, h) = toast_rect(canvas, toast);
    let more = if named { DETAIL_H as f32 } else { 0.0 };
    (x, y - more / 2.0, w, h + more)
}

/// The card alarm with a last line naming the game whose file is not on the card, and why.
pub fn alarm_face(toast: Toast, failing: Option<(&str, &str)>) -> CartFace {
    let (Some(font), Some((file, cause))) = (text::label_font(), failing) else {
        return toast_face(toast);
    };
    let s = setting(toast);
    let title = layout_for(font, toast, &toast.text());
    let mut cov = text::coverage(s.w, s.h, &title);
    if let Some(detail) = toast.detail() {
        cov.extend(detail_line(font, detail));
    }
    let line = failing_line(font, file, cause);
    cov.extend(text::coverage(s.w, DETAIL_H, &line));
    haloed(&cov, s.w, s.h + detail_h(toast) + DETAIL_H, HUD_INK)
}

/// "Game: card full" on one line, for the file `game.sav`: its ending is for the log. Too long,
/// the game's name is cut, never its version nor the cause, which is alone when there is no game.
fn failing_line(font: &fontdue::Font, file: &str, cause: &str) -> text::Layout {
    // Only these two: a PSP game or a PC game is named without a file, and may have a dot.
    let game = [".sav", ".state"].iter().find_map(|end| file.strip_suffix(end)).unwrap_or(file);
    let cause = crate::i18n::tr(cause);
    let colon = match crate::i18n::lang() {
        crate::i18n::Lang::Fr => " :",
        crate::i18n::Lang::En => ":",
    };
    // "[FR v1]" tells a patched version from its original: the cut is before it, unless it is as
    // long as a name.
    let version = game.rfind(" [").filter(|at| game.len() - at <= 24);
    let (title, version) = game.split_at(version.unwrap_or(game.len()));
    let mut kept: Vec<char> = title.chars().collect();
    let mut cut = "";
    loop {
        let name: String = kept.iter().collect();
        let said = match game.is_empty() {
            true => cause.to_string(),
            false => format!("{}{cut}{version}{colon} {cause}", name.trim_end()),
        };
        // Laid out with room to spare, then measured: fitting would cut the end of it.
        let layout = lettering::fit_verbatim(font, &said, f32::MAX, 1, DETAIL_PX, DETAIL_PX);
        let w = layout
            .lines
            .iter()
            .map(|l| lettering::width(font, &layout, l))
            .fold(0.0, f32::max);
        if w <= ALARM_W as f32 || kept.pop().is_none() {
            return layout;
        }
        cut = "...";
    }
}

fn detail_line(font: &fontdue::Font, detail: &str) -> Vec<u8> {
    let layout = lettering::fit(font, detail, ALARM_W as f32, 1, DETAIL_PX, DETAIL_PX);
    text::coverage(ALARM_W, DETAIL_H, &layout)
}

/// Each line in a row of its own, `row_h` tall: an accent never meets the line above it.
fn rows(w: u32, row_h: u32, layout: &text::Layout) -> Vec<u8> {
    if layout.lines.is_empty() {
        return vec![0; (w * row_h) as usize];
    }
    layout
        .lines
        .iter()
        .flat_map(|line| {
            let one = text::Layout {
                lines: vec![line.clone()],
                px: layout.px,
                tracking: layout.tracking,
                lettering: layout.lettering,
            };
            text::coverage(w, row_h, &one)
        })
        .collect()
}

fn beside(
    (icon, iw, ih): (Vec<u8>, u32, u32),
    font: &fontdue::Font,
    layout: &text::Layout,
    w: u32,
    row_h: u32,
) -> (Vec<u8>, std::ops::Range<u32>) {
    let h = row_h * layout.lines.len().max(1) as u32;
    let set = layout
        .lines
        .iter()
        .map(|l| lettering::width(font, layout, l))
        .fold(0.0, f32::max);
    let tw = (set.ceil() as u32 + 2).min(w.saturating_sub(iw + ICON_GAP));
    let words = rows(tw, row_h, layout);
    let left = w.saturating_sub(iw + ICON_GAP + tw) / 2;
    let mut cov = vec![0u8; (w * h) as usize];
    let top = h.saturating_sub(ih) / 2;
    for y in 0..ih.min(h) {
        for x in 0..iw {
            cov[((top + y) * w + left + x) as usize] = icon[(y * iw + x) as usize];
        }
    }
    let at = left + iw + ICON_GAP;
    for y in 0..h {
        for x in 0..tw {
            cov[(y * w + at + x) as usize] = words[(y * tw + x) as usize];
        }
    }
    (cov, left..left + iw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink_rows(face: &CartFace) -> (u32, u32) {
        let mut first = None;
        let mut last = 0;
        for y in 0..face.h {
            let inked = (0..face.w).any(|x| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0);
            if inked {
                first.get_or_insert(y);
                last = y;
            }
        }
        (first.unwrap_or(0), last)
    }

    fn ink_height_at(toast: Toast, px: f32) -> u32 {
        let font = text::label_font().expect("label font");
        let layout = text::fit(font, &toast.text(), TOAST_W as f32, 1, px, px);
        let cov = text::coverage(TOAST_W, TOAST_H, &layout);
        let rows: Vec<u32> = (0..TOAST_H)
            .filter(|y| (0..TOAST_W).any(|x| cov[(y * TOAST_W + x) as usize] > 0))
            .collect();
        match (rows.first(), rows.last()) {
            (Some(a), Some(b)) => b - a + 1,
            _ => 0,
        }
    }

    #[test]
    fn the_ended_line_is_rastered_the_size_the_others_are() {
        let ended = toast_face(Toast::LinkEnded);
        let saved = toast_face(Toast::StateSaved);
        assert_eq!(
            (ended.w, ended.h),
            (saved.w, saved.h),
            "one box holds every banner"
        );
        let (top, bottom) = ink_rows(&ended);
        assert!(bottom > top, "the line rastered to nothing at all");

        let shipped = ink_height_at(Toast::LinkEnded, TOAST_PX);
        let shrunk = ink_height_at(Toast::LinkEnded, TOAST_MIN_PX);
        assert!(
            shipped > shrunk,
            "the shipped line is no taller than the {TOAST_MIN_PX} px fallback: {shipped} against {shrunk}"
        );
        let reference = ink_height_at(Toast::StateSaved, TOAST_PX);
        assert!(
            shipped.abs_diff(reference) <= 1,
            "LINK ENDED is {shipped} px of ink where STATE SAVED is {reference}"
        );
    }


    #[test]
    fn every_toast_fits_its_pixel_box() {
        let font = text::label_font().expect("label font");
        for t in Toast::all() {
            let s = setting(t);
            let layout = layout_for(font, t, &t.text());
            assert!(layout.lines.len() <= s.lines, "{t:?} took {} lines", layout.lines.len());
            for line in &layout.lines {
                let w = lettering::width(font, &layout, line);
                assert!(w <= s.w as f32, "{t:?} is {w} px wide in a {} px box", s.w);
            }
        }
    }

    #[test]
    fn the_safe_line_is_the_second_line_whole() {
        let font = text::label_font().expect("label font");
        for t in Toast::all().into_iter().filter(|t| t.second().is_some()) {
            let layout = layout_for(font, t, &t.text());
            assert_eq!(
                layout.lines,
                [t.text().to_uppercase(), t.second().unwrap().to_uppercase()],
                "{t:?}"
            );
        }
    }

    #[test]
    fn a_game_named_without_a_file_has_no_dot_after_it() {
        let font = text::label_font().expect("label font");
        let line = |file: &str| failing_line(font, file, "card full").lines.join(" ").to_uppercase();
        assert_eq!(line("Lumines"), "LUMINES: CARD FULL");
        assert_eq!(line("Emerald.sav"), "EMERALD: CARD FULL");
        let long = "Lumines and every puzzle that came after it on the same console";
        assert!(line(long).contains("...: CARD FULL") && !line(long).contains("...."), "{}", line(long));
        let patched = format!("{long} [FR v1.0].sav");
        assert!(line(&patched).contains("... [FR V1.0]: CARD FULL"), "{}", line(&patched));
    }
}
