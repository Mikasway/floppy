use crate::battery::Gauge;
use slot_gfx::{Canvas, Draw, TexId};
use slot_store::{parse_stamp, Moment, StateEntry, RING_MAX};

use crate::album_legend::draw_album_legends;
use crate::album_title::ALBUM_TITLE_H;
use crate::art;
use crate::footer::{draw_corners, Printed};
use crate::hud::{plate_colour, PLATE_H};
use crate::icon::gold_ink;
use crate::plate::{hint_row, Hint, TITLE_W};
use crate::protect_tag::draw_protect_tag;

pub const PHOTO_W: u32 = 240;
pub const PHOTO_H: u32 = 160;

const BLANK: [u8; 3] = [0x3a, 0x3a, 0x3e];

pub const DOT: f32 = 6.0;
/// A full ring and the two moments slot keeps by itself, twelve dots, stand between the French
/// legends of a 640 screen. The normal style's words are wider, and leave less.
pub const DOTS_MAX: usize = RING_MAX + Moment::ALL.len();
const PIXEL_DOT_GAP: f32 = 4.0;
const NORMAL_DOT_GAP: f32 = 3.0;
/// Three to one against the plate, even over a white photo.
const DOT_DIM: f32 = 0.45;

pub const LEGEND: [(&str, &str); 3] = [("B", "Leave"), ("Y", "Delete"), ("A", "Load")];
const WAYS_OUT: usize = 2;
const UNDO_KEY: &str = "X";
const BEFORE_LOAD: &str = "Before Load";
const SESSION_START: &str = "Session Start";

pub struct PhotoFace {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

pub fn photo_face(entry: &StateEntry) -> PhotoFace {
    face_of(art::cover(&entry.thumb, PHOTO_W, PHOTO_H))
}

/// The photo of a state that is not on the card yet.
pub fn photo_face_of(png: &[u8]) -> PhotoFace {
    face_of(art::cover_bytes(png, PHOTO_W, PHOTO_H))
}

fn face_of(cover: Option<Vec<u8>>) -> PhotoFace {
    let rgba = cover.unwrap_or_else(|| {
        std::iter::repeat_n(
            [BLANK[0], BLANK[1], BLANK[2], 255],
            (PHOTO_W * PHOTO_H) as usize,
        )
        .flatten()
        .collect()
    });
    PhotoFace {
        rgba,
        w: PHOTO_W,
        h: PHOTO_H,
    }
}

pub struct Polaroids {
    pub entries: Vec<StateEntry>,
    pub index: usize,
    faces: Vec<TexId>,
    title: Option<TexId>,
    hint_faces: Vec<(TexId, u32)>,
    undo: Option<String>,
    protect_faces: Option<[(TexId, u32, u32); 2]>,
}

impl Polaroids {
    pub fn new(entries: Vec<StateEntry>) -> Self {
        Polaroids {
            entries,
            index: 0,
            faces: Vec::new(),
            title: None,
            hint_faces: Vec::new(),
            undo: None,
            protect_faces: None,
        }
    }

    pub fn set_faces(&mut self, faces: Vec<TexId>) {
        self.faces = faces;
    }

    pub fn set_title_face(&mut self, face: Option<TexId>) {
        self.title = face;
    }

    pub fn set_hint_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.hint_faces = faces;
    }

    /// The tag of a save, not protected then protected.
    pub fn set_protect_faces(&mut self, faces: Option<[(TexId, u32, u32); 2]>) {
        self.protect_faces = faces;
    }

    pub fn set_protected(&mut self, on: bool) {
        if let Some(e) = self.entries.get_mut(self.index) {
            e.protected = on;
        }
    }

    pub fn set_undo(&mut self, label: Option<&str>) {
        self.undo = label.map(str::to_string);
    }

    pub fn hints(&self) -> Vec<Hint> {
        let mut out = hint_row(&LEGEND);
        if let Some(label) = &self.undo {
            out.push(Hint {
                key: UNDO_KEY,
                label: label.clone(),
            });
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn selected(&self) -> Option<&StateEntry> {
        self.entries.get(self.index)
    }

    pub fn dots(&self) -> (usize, usize) {
        (self.entries.len(), self.index)
    }

    pub fn title(&self, now: &str, clock_24h: bool) -> String {
        let Some(e) = self.selected() else {
            return String::new();
        };
        // Named: there is only ever one of each, and [`Self::date`] goes under the name.
        match e.moment() {
            Some(Moment::BeforeLoad) => BEFORE_LOAD.to_string(),
            Some(Moment::SessionStart) => SESSION_START.to_string(),
            None => Self::relative_time(&e.stamp, now, clock_24h),
        }
    }

    /// The date and time of the polaroid on screen when its title is a name.
    pub fn date(&self, clock_24h: bool) -> Option<String> {
        let e = self.selected().filter(|e| e.moment().is_some())?;
        Some(match parse_stamp(&e.stamp) {
            Some(at) => Self::day_and_time(&e.stamp, at, clock_24h),
            None => e.stamp.clone(),
        })
    }

    pub fn remove_selected(&mut self) {
        if self.index >= self.entries.len() {
            return;
        }
        self.entries.remove(self.index);
        if self.index < self.faces.len() {
            self.faces.remove(self.index);
        }
        self.index = self.index.min(self.entries.len().saturating_sub(1));
    }

    pub fn left(&mut self) {
        self.index = self.index.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.index = (self.index + 1).min(self.entries.len().saturating_sub(1));
    }

    pub fn draw(&self, gauge: Gauge, bolt: Option<TexId>, clock: Printed, out: &mut Vec<Draw>) {
        self.draw_photo(Canvas::FRAMED, out);
        self.draw_chrome(Canvas::FRAMED, gauge, bolt, clock, out);
    }

    pub fn draw_chrome(
        &self,
        canvas: Canvas,
        gauge: Gauge,
        bolt: Option<TexId>,
        clock: Printed,
        out: &mut Vec<Draw>,
    ) {
        self.draw_chrome_under(canvas, None, gauge, bolt, clock, out);
    }

    /// [`Self::draw_chrome`], with a message in the place of the title: see [`AlbumChrome`].
    pub fn draw_chrome_under(
        &self,
        canvas: Canvas,
        message: Option<[f32; 4]>,
        gauge: Gauge,
        bolt: Option<TexId>,
        clock: Printed,
        out: &mut Vec<Draw>,
    ) {
        let (left, right) = self.hint_faces.split_at(WAYS_OUT.min(self.hint_faces.len()));
        // A stands at the edge, as in the menus, and stays there when X comes or goes.
        let mut right: Vec<_> = right.iter().take(self.hints().len() - WAYS_OUT).copied().collect();
        right.reverse();
        draw_album_chrome(
            canvas,
            AlbumChrome {
                title: self.title,
                message,
                left,
                right: &right,
                dots: Some(self.dots()),
            },
            gauge,
            bolt,
            clock,
            out,
        );
        let save = self.selected().filter(|e| e.moment().is_none());
        if let (Some(e), Some(faces)) = (save, self.protect_faces) {
            draw_protect_tag(canvas, faces[usize::from(e.protected)], out);
        }
    }

    pub fn draw_photo(&self, canvas: Canvas, out: &mut Vec<Draw>) {
        let (w, h) = (canvas.w, canvas.h);
        out.push(match self.faces.get(self.index) {
            Some(tex) => Draw::Shot { tex: *tex },
            None => Draw::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                colour: [
                    BLANK[0] as f32 / 255.0,
                    BLANK[1] as f32 / 255.0,
                    BLANK[2] as f32 / 255.0,
                    1.0,
                ],
            },
        });
    }

    pub fn relative_time(stamp: &str, now: &str, clock_24h: bool) -> String {
        const RELATIVE_WINDOW: i64 = 12 * 3600;
        let seconds = stamp.get(..19).unwrap_or(stamp);
        let (Some(then), Some(parsed)) = (parse_stamp(seconds), parse_stamp(now)) else {
            return stamp.to_string();
        };
        let delta = parsed - then;
        if delta < 60 {
            return "just now".into();
        }
        if delta < 3600 {
            return format!("{} min ago", delta / 60);
        }
        if delta < RELATIVE_WINDOW {
            return format!("{} hr ago", delta / 3600);
        }
        Self::day_and_time(stamp, then, clock_24h)
    }

    fn day_and_time(stamp: &str, at: i64, clock_24h: bool) -> String {
        format!("{} {}", &stamp[..10], crate::clock::time_text(at, clock_24h))
    }
}

pub(crate) fn plate(canvas: Canvas, y: f32) -> Draw {
    Draw::Rect {
        x: 0.0,
        y,
        w: canvas.w,
        h: PLATE_H,
        colour: plate_colour(),
    }
}

pub struct AlbumChrome<'a> {
    pub title: Option<TexId>,
    /// A message has the top plate, over a plate of this colour: the title is not under it.
    pub message: Option<[f32; 4]>,
    /// The legends of each end of the bottom plate, left to right, with their widths.
    pub left: &'a [(TexId, u32)],
    pub right: &'a [(TexId, u32)],
    pub dots: Option<(usize, usize)>,
}

pub fn draw_album_chrome(
    canvas: Canvas,
    chrome: AlbumChrome,
    gauge: Gauge,
    bolt: Option<TexId>,
    clock: Printed,
    out: &mut Vec<Draw>,
) {
    let mut top = plate(canvas, 0.0);
    if let (Draw::Rect { colour, .. }, Some(under)) = (&mut top, chrome.message) {
        *colour = under;
    }
    out.push(top);
    if let Some(tex) = chrome.title.filter(|_| chrome.message.is_none()) {
        out.push(Draw::Tex {
            x: canvas.centred(TITLE_W as f32),
            y: 0.0,
            w: TITLE_W as f32,
            h: ALBUM_TITLE_H as f32,
            tex,
            alpha: 1.0,
        });
    }
    // The normal style's message goes across the screen, the pixel one keeps to its frame.
    if chrome.message.is_none() || crate::text::pixel() {
        draw_corners(canvas, gauge, bolt, clock, out);
    }

    let top = canvas.h - PLATE_H;
    out.push(plate(canvas, top));
    draw_album_legends(canvas, chrome.left, false, out);
    draw_album_legends(canvas, chrome.right, true, out);

    let Some((n, index)) = chrome.dots else {
        return;
    };
    let gap = match crate::text::pixel() {
        true => PIXEL_DOT_GAP,
        false => NORMAL_DOT_GAP,
    };
    // Past what fits, the row slides under the one on screen.
    let shown = n.min(DOTS_MAX);
    let first = index.saturating_sub(shown / 2).min(n - shown);
    let row = shown as f32 * DOT + (shown as f32 - 1.0).max(0.0) * gap;
    let mut x = canvas.centred(row);
    let [r, g, b] = gold_ink([0xff; 3]).map(|c| c as f32 / 255.0);
    for i in first..first + shown {
        out.push(Draw::Rect {
            x,
            y: top + (PLATE_H - DOT) / 2.0,
            w: DOT,
            h: DOT,
            colour: match i == index {
                true => [r, g, b, 1.0],
                false => [1.0, 1.0, 1.0, DOT_DIM],
            },
        });
        x += DOT + gap;
    }
}
