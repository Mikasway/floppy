use slot_gfx::{Canvas, Draw, TexId};
use slot_store::{BLUE_LIGHT_MAX, BRIGHTNESS_MAX, DIM_MAX, VOLUME_MAX};

use crate::icon::icon_box;
use crate::message_frame::{draw_message_frame, FRAME_BORDER, FRAME_SIDE, TOP_FRAME_H, TOP_FRAME_Y};
use crate::text::pixel;
use crate::toast::{alarm_rect, toast_band, toast_ink_width, toast_lines, toast_rect_lines};
use crate::{readable, Badge, Icon, Toast};

pub type Millis = u64;

pub const HUD_MS: Millis = 1500;
const FADE_MS: Millis = 250;
const PULSE_MS: Millis = 500;

pub const PLATE_H: f32 = 40.0;
pub const PLATE: [f32; 4] = [0.0, 0.0, 0.0, 0.72];
pub const ALARM_BAND_H: f32 = 120.0;
/// The plate under words: [`PLATE`], or opaque with more contrast.
pub(crate) fn plate_colour() -> [f32; 4] {
    opaque(PLATE)
}

fn opaque([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r, g, b, readable::veil(a)]
}

const ALARM_BRIGHT: [f32; 4] = [0.82, 0.10, 0.10, 0.94];
const REFUSED_BORDER: f32 = 6.0;
const ALARM_DIM: [f32; 4] = [0.40, 0.03, 0.03, 0.94];
/// Behind the words of a game that cannot start: dark enough to read them over any shelf.
const NOTICE_BAND: [f32; 4] = [0.0, 0.0, 0.0, 0.86];

pub const HUD_ICON_PX: f32 = 24.0;
pub const HUD_INK: [u8; 3] = [0xf5, 0xf2, 0xef];

pub const FOOTER_INK: [u8; 3] = [0xff, 0xff, 0xff];
pub const FOOTER_INK_LIGHT: [u8; 3] = [0x36, 0x3a, 0x3a];

pub fn footer_ink(light: bool) -> [u8; 3] {
    if light {
        FOOTER_INK_LIGHT
    } else {
        FOOTER_INK
    }
}
const ICON_GAP: f32 = 10.0;

const BADGE_MARGIN: f32 = 12.0;

pub fn badge_at(canvas: Canvas, w: f32, h: f32) -> (f32, f32) {
    (canvas.w - BADGE_MARGIN - w, (PLATE_H - h) / 2.0)
}

/// The low-battery badge's corner: top left, across from the fast-forward and link badges.
pub fn low_badge_at() -> (f32, f32) {
    (BADGE_MARGIN, ((PLATE_H - crate::LOW_BADGE_H) / 2.0).round())
}

const BAR_W: f32 = 320.0;
const BAR_H: f32 = 6.0;
const BAR_Y: f32 = (PLATE_H - BAR_H) / 2.0;
pub(crate) const TRACK: [f32; 4] = [1.0, 1.0, 1.0, 0.18];
pub(crate) const FILL: [f32; 4] = [
    HUD_INK[0] as f32 / 255.0,
    HUD_INK[1] as f32 / 255.0,
    HUD_INK[2] as f32 / 255.0,
    1.0,
];

/// The pixel style's gauge: a cube a step, two pixels apart, or one plain bar.
const CUBES_W: f32 = 178.0;
const CUBES_H: f32 = 12.0;
const CUBE_GAP: f32 = 2.0;
const CUBE_OFF: [f32; 4] = [0x3a as f32 / 255.0, 0x3a as f32 / 255.0, 0x42 as f32 / 255.0, 1.0];
/// From a toast's band to the middle of its frame.
const TOAST_DROP: f32 = TOP_FRAME_Y + FRAME_BORDER / 2.0;

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub enum HudKind {
    #[default]
    Brightness,
    BlueLight,
    Volume,
    Rewind,
}

impl HudKind {
    pub fn icon(self, value: u8, muted: bool, headphones: bool) -> Icon {
        match self {
            HudKind::Brightness => Icon::Brightness,
            HudKind::BlueLight => Icon::BlueLight,
            HudKind::Volume if headphones && muted => Icon::HeadphonesMuted,
            HudKind::Volume if headphones => Icon::Headphones,
            HudKind::Volume if muted => Icon::VolumeMuted,
            HudKind::Volume if value == 0 => Icon::VolumeZero,
            HudKind::Volume => Icon::Volume,
            HudKind::Rewind => Icon::Rewind,
        }
    }

    fn max(self) -> u8 {
        match self {
            HudKind::Brightness => BRIGHTNESS_MAX + DIM_MAX,
            HudKind::BlueLight => BLUE_LIGHT_MAX,
            HudKind::Volume => VOLUME_MAX,
            HudKind::Rewind => 100,
        }
    }

    /// The cubes of its gauge: one a press. None for the rewind, which runs on.
    fn cubes(self) -> Option<u8> {
        match self {
            HudKind::Rewind => None,
            HudKind::Volume => Some(VOLUME_MAX / 5),
            other => Some(other.max()),
        }
    }
}

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub enum FfState {
    #[default]
    Off,
    Held,
    Latched,
}

pub fn ff_badge(state: FfState) -> Option<Icon> {
    match state {
        FfState::Off => None,
        FfState::Held => Some(Icon::FastForward),
        FfState::Latched => Some(Icon::FastForwardLatched),
    }
}

pub const LINK_HOST_INK: [u8; 3] = [0x8a, 0x74, 0xcf];
pub const LINK_JOIN_INK: [u8; 3] = [0xb2, 0xb2, 0xb8];

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub enum LinkBadge {
    #[default]
    Off,
    Hosting,
    Joined,
    HostingLost,
    JoinedLost,
}

impl LinkBadge {
    pub const FACES: [LinkBadge; 4] = [
        LinkBadge::Hosting,
        LinkBadge::Joined,
        LinkBadge::HostingLost,
        LinkBadge::JoinedLost,
    ];

    pub fn face_index(self) -> Option<usize> {
        LinkBadge::FACES.iter().position(|b| *b == self)
    }

    pub fn badge(self) -> Option<Badge> {
        match self {
            LinkBadge::Off => None,
            LinkBadge::Hosting | LinkBadge::Joined => Some(Badge::Link),
            LinkBadge::HostingLost | LinkBadge::JoinedLost => Some(Badge::LinkBroken),
        }
    }

    pub fn colour(self) -> Option<[u8; 3]> {
        match self {
            LinkBadge::Off => None,
            LinkBadge::Hosting | LinkBadge::HostingLost => Some(LINK_HOST_INK),
            LinkBadge::Joined | LinkBadge::JoinedLost => Some(LINK_JOIN_INK),
        }
    }
}

#[derive(Default)]
pub struct Hud {
    pub kind: HudKind,
    pub value: u8,
    pub shown_at: Option<Millis>,
    held: bool,
    reduced_motion: bool,
    muted: bool,
    headphones: bool,
    ff: FfState,
    said: Option<(Toast, Millis)>,
    said_lines: usize,
    said_w: f32,
    alarm: Option<Millis>,
    alarm_toast: Option<Toast>,
    alarm_file: bool,
    notice: Option<Millis>,
    notice_face: Option<TexId>,
    icons: Vec<TexId>,
    toasts: Vec<TexId>,
    link: LinkBadge,
    link_faces: Vec<TexId>,
    low_battery: bool,
    refused: Option<Millis>,
}

impl Hud {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
    }

    pub fn set_icons(&mut self, icons: Vec<TexId>) {
        self.icons = icons;
    }

    pub fn set_toasts(&mut self, toasts: Vec<TexId>) {
        self.toasts = toasts;
    }

    pub fn toast_tex(&self, toast: Toast) -> Option<TexId> {
        self.toasts.get(toast.index()).copied()
    }

    pub fn toast(&mut self, toast: Toast, now: Millis) {
        self.toast_saying(toast, &toast.text(), now);
    }

    pub fn toast_saying(&mut self, toast: Toast, said: &str, now: Millis) {
        self.said = Some((toast, now));
        self.said_lines = toast_lines(toast, said);
        self.said_w = toast_ink_width(toast, said);
    }

    pub fn hush(&mut self) {
        self.said = None;
    }

    /// What was said or refused at `from` counts from `to`. Whether something was refused.
    pub fn restamp(&mut self, from: Millis, to: Millis) -> bool {
        if let Some((_, at)) = self.said.as_mut().filter(|(_, at)| *at == from) {
            *at = to;
        }
        let refused = self.refused == Some(from);
        if refused {
            self.refused = Some(to);
        }
        refused
    }

    pub fn set_alarm(&mut self, on: bool, now: Millis) {
        self.alarm = match (on, self.alarm) {
            (true, Some(since)) => Some(since),
            (true, None) => Some(now),
            (false, _) => None,
        };
    }

    pub fn set_alarm_toast(&mut self, toast: Toast) {
        self.alarm_toast = Some(toast);
    }

    /// Whether the alarm's face carries the line naming the file that failed.
    pub fn set_alarm_file(&mut self, named: bool) {
        self.alarm_file = named;
    }

    /// The face of the game that cannot start ([`crate::launch_notice_face`]).
    pub fn set_notice_face(&mut self, tex: TexId) {
        self.notice_face = Some(tex);
    }

    /// Shows the notice from `now`, for [`crate::NOTICE_HOLD_MS`] or until it is hushed.
    pub fn notify(&mut self, now: Millis) {
        self.notice = Some(now);
    }

    pub fn hush_notice(&mut self) {
        self.notice = None;
    }

    pub fn notice_visible(&self, now: Millis) -> bool {
        self.notice_alpha(now) > 0.0
    }

    fn notice_alpha(&self, now: Millis) -> f32 {
        self.notice
            .map_or(0.0, |shown| self.fade_over(shown, now, crate::NOTICE_HOLD_MS))
    }

    pub fn alarm_toast(&self) -> Option<Toast> {
        self.alarm
            .map(|_| self.alarm_toast.unwrap_or(Toast::CardUnwritable))
    }

    pub fn alarmed(&self) -> bool {
        self.alarm.is_some()
    }

    pub fn toast_visible(&self, now: Millis) -> bool {
        self.toast_alpha(now) > 0.0
    }

    pub fn said(&self, now: Millis) -> Option<Toast> {
        self.toast_visible(now)
            .then(|| self.said.map(|(t, _)| t))
            .flatten()
    }

    pub fn show(&mut self, kind: HudKind, value: u8, muted: bool, now: Millis) {
        self.kind = kind;
        self.value = value;
        self.muted = muted;
        self.shown_at = Some(now);
        self.held = kind == HudKind::Rewind;
    }

    pub fn release_rewind(&mut self) {
        if self.kind == HudKind::Rewind {
            self.shown_at = None;
        }
        self.held = false;
    }

    pub fn glyph(&self) -> Icon {
        self.kind.icon(self.value, self.muted, self.headphones)
    }

    pub fn set_headphones(&mut self, on: bool) {
        self.headphones = on;
    }

    pub fn badge(&self) -> Option<Icon> {
        ff_badge(self.ff)
    }

    pub fn set_ff(&mut self, ff: FfState) {
        self.ff = ff;
    }

    pub fn set_link(&mut self, badge: LinkBadge) {
        self.link = badge;
    }

    pub fn link(&self) -> LinkBadge {
        self.link
    }

    pub fn set_link_faces(&mut self, faces: Vec<TexId>) {
        self.link_faces = faces;
    }

    /// The blinking low-battery badge over the game, on or off.
    pub fn set_low_battery(&mut self, on: bool) {
        self.low_battery = on;
    }

    /// Something was just refused: without movement, a frame says it where the screen would shake.
    pub fn refuse(&mut self, now: Millis) {
        self.refused = Some(now);
    }

    pub fn low_battery(&self) -> bool {
        self.low_battery
    }

    pub fn visible(&self, now: Millis) -> bool {
        self.alpha(now) > 0.0
    }

    /// The plate a screen lays over its own top, under the HUD: as the HUD's plate comes and goes
    /// over it, the two together stay as dark as [`PLATE`]. The pixel style's HUD has a frame
    /// and no plate across the screen: nothing to make up for.
    pub fn plate_under(&self, now: Millis) -> [f32; 4] {
        if pixel() || readable::opaque() {
            return plate_colour();
        }
        let shown = self.alpha(now).max(self.toast_alpha(now));
        faded(PLATE, (1.0 - shown) / (1.0 - PLATE[3] * shown))
    }

    /// Whether `draws` has the message being said.
    pub fn drew_toast(&self, draws: &[Draw]) -> bool {
        let said = self.said.and_then(|(t, _)| self.toasts.get(t.index()));
        draws.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if Some(tex) == said))
    }

    /// The message being said, alone.
    pub fn draw_message(&self, canvas: Canvas, now: Millis, out: &mut Vec<Draw>) {
        let alpha = self.toast_alpha(now);
        if alpha > 0.0 && !pixel() {
            let h = toast_band(self.said_lines);
            out.push(Draw::Rect { x: 0.0, y: 0.0, w: canvas.w, h, colour: faded(plate_colour(), alpha) });
        }
        self.draw_toast(canvas, now, out);
    }

    pub fn draw(&self, canvas: Canvas, now: Millis, out: &mut Vec<Draw>) {
        let alpha = self.alpha(now);
        let toast = self.toast_alpha(now);
        if pixel() {
            if toast > 0.0 {
                self.draw_toast(canvas, now, out);
            } else if alpha > 0.0 {
                self.draw_cubes(canvas, alpha, out);
            }
        } else if alpha > 0.0 || toast > 0.0 {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: canvas.w,
                h: match toast > 0.0 {
                    true => toast_band(self.said_lines),
                    false => PLATE_H,
                },
                colour: faded(plate_colour(), alpha.max(toast)),
            });
            if toast > 0.0 {
                self.draw_toast(canvas, now, out);
            } else {
                self.draw_bar(canvas, alpha, out);
            }
        }
        let link = self
            .link
            .face_index()
            .and_then(|i| self.link_faces.get(i).copied());
        let ff = ff_badge(self.ff).and_then(|i| self.icons.get(i.index()).copied());
        if let Some(tex) = link.or(ff) {
            self.place_badge(canvas, tex, out);
        }
        if self.low_battery && (self.reduced_motion || crate::low_badge_lit(now)) {
            let (x, y) = low_badge_at();
            crate::draw_low_badge(x, y, out);
        }
        if self.reduced_motion && self.refused.is_some_and(|at| crate::Refusal::started(at).active(now)) {
            draw_refused(canvas, out);
        }
        self.draw_notice(canvas, now, out);
        if let Some(since) = self.alarm {
            self.draw_alarm(canvas, now.saturating_sub(since), out);
        }
    }

    fn draw_notice(&self, canvas: Canvas, now: Millis, out: &mut Vec<Draw>) {
        let alpha = self.notice_alpha(now);
        let (true, Some(tex)) = (alpha > 0.0, self.notice_face) else {
            return;
        };
        let (x, y, w, h) = crate::launch_notice_rect(canvas);
        match pixel() {
            true => draw_message_frame(band_frame(canvas, w), None, alpha, out),
            false => out.push(Draw::Rect {
                x: 0.0,
                y: (canvas.h - ALARM_BAND_H) / 2.0,
                w: canvas.w,
                h: ALARM_BAND_H,
                colour: faded(opaque(NOTICE_BAND), alpha),
            }),
        }
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha,
        });
    }

    fn draw_bar(&self, canvas: Canvas, alpha: f32, out: &mut Vec<Draw>) {
        let x = canvas.centred(BAR_W);
        if let Some(tex) = self.icon() {
            let (w, h) = icon_box(HUD_ICON_PX);
            out.push(Draw::Tex {
                x: x - ICON_GAP - w as f32,
                y: (PLATE_H - h as f32) / 2.0,
                w: w as f32,
                h: h as f32,
                tex,
                alpha,
            });
        }
        out.push(Draw::Rect {
            x,
            y: BAR_Y,
            w: BAR_W,
            h: BAR_H,
            colour: faded(TRACK, alpha),
        });
        out.push(Draw::Rect {
            x,
            y: BAR_Y,
            w: BAR_W * self.fraction(),
            h: BAR_H,
            colour: faded(FILL, alpha),
        });
    }

    fn draw_cubes(&self, canvas: Canvas, alpha: f32, out: &mut Vec<Draw>) {
        let (icon_w, icon_h) = icon_box(HUD_ICON_PX);
        let (icon_w, icon_h) = (icon_w as f32, icon_h as f32);
        let w = 2.0 * FRAME_SIDE + icon_w + ICON_GAP + CUBES_W;
        let left = canvas.centred(w).round();
        draw_message_frame((left, TOP_FRAME_Y, w, TOP_FRAME_H), None, alpha, out);
        let middle = TOP_FRAME_Y + TOP_FRAME_H / 2.0;
        let x = left + FRAME_SIDE;
        if let Some(tex) = self.icon() {
            out.push(Draw::Tex {
                x,
                y: (middle - icon_h / 2.0).round(),
                w: icon_w,
                h: icon_h,
                tex,
                alpha,
            });
        }
        let x = x + icon_w + ICON_GAP;
        let y = middle - CUBES_H / 2.0;
        let mut bar = |x: f32, y: f32, w: f32, colour| {
            out.push(Draw::Rect { x, y, w, h: CUBES_H, colour: faded(colour, alpha) })
        };
        const SHADE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
        let Some(cubes) = self.kind.cubes() else {
            bar(x + CUBE_GAP, y + CUBE_GAP, CUBES_W, SHADE);
            bar(x, y, CUBES_W, CUBE_OFF);
            return bar(x, y, (CUBES_W * self.fraction()).round(), FILL);
        };
        let pitch = (CUBES_W + CUBE_GAP) / f32::from(cubes);
        // A step begun is a cube lit: only silence, or the lowest light, leaves none.
        let lit = (self.fraction() * f32::from(cubes)).ceil() as u8;
        for cube in 0..cubes {
            let x = x + f32::from(cube) * pitch;
            bar(x + CUBE_GAP, y + CUBE_GAP, pitch - CUBE_GAP, SHADE);
            bar(x, y, pitch - CUBE_GAP, if cube < lit { FILL } else { CUBE_OFF });
        }
    }

    fn place_badge(&self, canvas: Canvas, tex: TexId, out: &mut Vec<Draw>) {
        let (w, h) = icon_box(HUD_ICON_PX);
        let (w, h) = (w as f32, h as f32);
        let (x, y) = badge_at(canvas, w, h);
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: 1.0,
        });
    }

    fn draw_alarm(&self, canvas: Canvas, age: Millis, out: &mut Vec<Draw>) {
        let alarm = self.alarm_toast.unwrap_or(Toast::CardUnwritable);
        let (x, y, w, h) = alarm_rect(canvas, alarm, self.alarm_file);
        let colour = if self.reduced_motion { ALARM_BRIGHT } else { pulse(age) };
        match pixel() {
            true => draw_message_frame(band_frame(canvas, w), Some(solid(colour)), 1.0, out),
            false => out.push(Draw::Rect {
                x: 0.0,
                y: (canvas.h - ALARM_BAND_H) / 2.0,
                w: canvas.w,
                h: ALARM_BAND_H,
                colour: opaque(colour),
            }),
        }
        let Some(tex) = self.toasts.get(alarm.index()).copied() else {
            return;
        };
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: 1.0,
        });
    }

    fn draw_toast(&self, canvas: Canvas, now: Millis, out: &mut Vec<Draw>) {
        let alpha = self.toast_alpha(now);
        if alpha <= 0.0 {
            return;
        }
        let Some(tex) = self
            .said
            .and_then(|(t, _)| self.toasts.get(t.index()))
            .copied()
        else {
            return;
        };
        let Some((said, _)) = self.said else {
            return;
        };
        let (x, mut y, w, h) = toast_rect_lines(canvas, said, self.said_lines);
        if pixel() {
            let frame_w = self.said_w + 2.0 * FRAME_SIDE;
            let frame_h = toast_band(self.said_lines) + FRAME_BORDER;
            let rect = (canvas.centred(frame_w), TOP_FRAME_Y, frame_w, frame_h);
            draw_message_frame(rect, None, alpha, out);
            y += TOAST_DROP;
        }
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha,
        });
    }

    fn icon(&self) -> Option<TexId> {
        self.icons.get(self.glyph().index()).copied()
    }

    fn fraction(&self) -> f32 {
        let max = self.kind.max();
        if max == 0 {
            return 0.0;
        }
        self.value.min(max) as f32 / max as f32
    }

    fn alpha(&self, now: Millis) -> f32 {
        let Some(shown) = self.shown_at else {
            return 0.0;
        };
        if self.held {
            return 1.0;
        }
        self.fade_over(shown, now, HUD_MS)
    }

    fn toast_alpha(&self, now: Millis) -> f32 {
        match self.said {
            Some((toast, shown)) => self.fade_over(shown, now, toast.hold_ms()),
            None => 0.0,
        }
    }

    fn fade_over(&self, shown: Millis, now: Millis, hold: Millis) -> f32 {
        let age = now.saturating_sub(shown);
        if age >= hold {
            return 0.0;
        }
        if self.reduced_motion {
            return 1.0;
        }
        ((hold - age) as f32 / FADE_MS as f32).min(1.0)
    }
}

/// The frame of the alarm and of the notice: the band's height, around a face `w` wide.
fn band_frame(canvas: Canvas, w: f32) -> (f32, f32, f32, f32) {
    let w = w + 2.0 * (FRAME_SIDE - FRAME_BORDER);
    (canvas.centred(w), (canvas.h - ALARM_BAND_H) / 2.0, w, ALARM_BAND_H)
}

/// The edge of the whole screen, in the alarm's red.
fn draw_refused(canvas: Canvas, out: &mut Vec<Draw>) {
    let (w, h, b) = (canvas.w, canvas.h, REFUSED_BORDER);
    for (x, y, w, h) in [
        (0.0, 0.0, w, b),
        (0.0, h - b, w, b),
        (0.0, b, b, h - 2.0 * b),
        (w - b, b, b, h - 2.0 * b),
    ] {
        out.push(Draw::Rect { x, y, w, h, colour: solid(ALARM_BRIGHT) });
    }
}

fn pulse(age: Millis) -> [f32; 4] {
    let phase = (age % PULSE_MS) as f32 / PULSE_MS as f32;
    let t = 0.5 + 0.5 * (phase * std::f32::consts::TAU).cos();
    std::array::from_fn(|i| ALARM_DIM[i] + (ALARM_BRIGHT[i] - ALARM_DIM[i]) * t)
}

fn solid([r, g, b, _]: [f32; 4]) -> [f32; 4] {
    [r, g, b, 1.0]
}

fn faded(colour: [f32; 4], alpha: f32) -> [f32; 4] {
    [colour[0], colour[1], colour[2], colour[3] * alpha]
}
