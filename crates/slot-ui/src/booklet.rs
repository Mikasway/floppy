//! The booklet open over a menu: one page whole or enlarged, its number over it, the menus' bar
//! under it. Which page to show and how large is told here; [`Booklet::wants`] says what to read.

use slot_gfx::{Canvas, Draw, TexId};

use crate::bitmaps::ButtonLegend;
use crate::guide::{draw_help_screen, help_rows_face};
use crate::hud::{footer_ink, PLATE_H};
use crate::plate::UndoFace;
use crate::quick_menu::{
    button_face, button_pair, draw_menu_ground, join_faces, up_down_pair, with_hint,
};
use crate::slot_chrome::MOUTH_H;
use crate::{MenuGround, NetFace};

pub const BOOKLET_HELP_TITLE: &str = "Booklet Help";
pub const BOX_HELP_TITLE: &str = "Box Help";
pub const PREVIEW_HELP_TITLE: &str = "Preview Help";
pub const BOOKLET_ZOOM_MAX: u32 = 4;
/// The most points kept on a side of a page, whatever its file holds.
pub const BOOKLET_SIDE: u32 = 2048;

const EDGE: f32 = 16.0;
/// Between the page and what is over it, then under it.
const GAPS: [f32; 2] = [4.0, 10.0];
const COUNT_Y: f32 = 6.0;
/// How far one press moves an enlarged page.
const STEP: f32 = 48.0;
const BAR_W: f32 = 3.0;
const BAR_X: f32 = 7.0;
const BAR_MIN: f32 = 16.0;
const TRACK: [f32; 4] = [1.0, 1.0, 1.0, 0.12];
const THUMB: [f32; 4] = [1.0, 1.0, 1.0, 0.6];

/// The page to read, and the room its picture is to fit in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PageWanted {
    pub page: usize,
    pub room: (u32, u32),
}

/// What stands where the page goes.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub enum PageFace {
    #[default]
    Coming,
    Picture(NetFace),
    /// The words said in its place.
    Said(NetFace),
}

#[derive(Copy, Clone)]
pub struct BookletFaces {
    /// The way out and the help, on the dark bar then on the light one.
    pub legends: [[(TexId, u32); 2]; 2],
    pub help: NetFace,
    pub help_title: TexId,
}

/// What the pages are.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum BookletKind {
    Booklet,
    /// The sides of the game's box.
    Box,
    /// What the game looks like.
    Preview,
}

pub struct Booklet {
    kind: BookletKind,
    pub crystal_available: bool,
    crystal: bool,
    pub(crate) save_report: Option<slot_store::BoxSave>,
    pages: usize,
    page: usize,
    zoom: u32,
    /// The point of the page in the middle of the room, from 0 to 1 on each side.
    centre: (f32, f32),
    face: PageFace,
    count: Option<NetFace>,
    help: bool,
    faces: Option<BookletFaces>,
}

/// Left, top, width and height of the room a page has.
pub fn booklet_room(canvas: Canvas) -> [f32; 4] {
    let top = PLATE_H + GAPS[0];
    [EDGE, top, canvas.w - 2.0 * EDGE, canvas.h - MOUTH_H - GAPS[1] - top]
}

impl Booklet {
    /// `page` may be past the end: pages may have gone since it was kept.
    pub fn new(pages: usize, page: usize) -> Self {
        Booklet {
            kind: BookletKind::Booklet,
            crystal_available: false,
            crystal: false,
            save_report: None,
            pages,
            page: page.min(pages.saturating_sub(1)),
            zoom: 1,
            centre: (0.5, 0.5),
            face: PageFace::Coming,
            count: None,
            help: false,
            faces: None,
        }
    }

    /// The box of a game, with its pictures or instructions when it has none.
    pub fn of_box(sides: usize) -> Self {
        Booklet { kind: BookletKind::Box, ..Booklet::new(sides, 0) }
    }

    pub fn of_preview(pictures: usize) -> Self {
        Booklet { kind: BookletKind::Preview, ..Booklet::new(pictures, 0) }
    }

    pub fn add_save_report(&mut self, report: slot_store::BoxSave) {
        self.pages += usize::from(self.save_report.is_none());
        self.save_report = Some(report);
    }

    pub fn save_report_face(&self) -> Option<UndoFace> {
        self.save_report.as_ref().map(crate::save_summary::face)
    }

    pub fn use_crystal_case(&mut self, available: bool) {
        self.crystal_available = available;
    }

    pub fn toggle_crystal_case(&mut self) {
        if self.crystal_available {
            self.crystal = !self.crystal;
        }
    }

    pub fn kind(&self) -> BookletKind {
        self.kind
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn zoom(&self) -> u32 {
        self.zoom
    }

    pub fn face(&self) -> PageFace {
        self.face
    }

    pub fn help(&self) -> bool {
        self.help
    }

    pub fn toggle_help(&mut self) {
        if self.pages != 0 {
            self.help = !self.help;
        }
    }

    pub fn count_text(&self) -> String {
        format!("{}/{}", self.page + 1, self.pages)
    }

    /// The next page is read from its top, as large as this one. Any other picture comes whole.
    pub fn turn(&mut self, by: isize) {
        let to = self.page.saturating_add_signed(by).min(self.pages.saturating_sub(1));
        if to != self.page {
            self.page = to;
            self.face = PageFace::Coming;
            self.centre = (0.0, 0.0);
            if self.kind != BookletKind::Booklet {
                self.zoom = 1;
            }
        }
    }

    /// Only a page that is there grows or shrinks.
    pub fn zoom_by(&mut self, by: i32, canvas: Canvas) {
        if self.crystal {
            return;
        }
        if let PageFace::Picture(_) = self.face {
            self.settle(canvas);
            self.zoom = self.zoom.saturating_add_signed(by).clamp(1, BOOKLET_ZOOM_MAX);
        }
    }

    pub fn pan(&mut self, dx: i32, dy: i32, canvas: Canvas) {
        if self.crystal {
            return;
        }
        let Some((w, h)) = self.size(canvas) else {
            return;
        };
        self.settle(canvas);
        self.centre.0 += dx as f32 * STEP / w;
        self.centre.1 += dy as f32 * STEP / h;
    }

    /// The page follows the finger, `by` points of the screen. False when it has nowhere to go.
    pub fn drag(&mut self, by: (f32, f32), canvas: Canvas) -> bool {
        let Some((w, h)) = self.size(canvas).filter(|_| !self.crystal) else {
            return false;
        };
        self.settle(canvas);
        let before = self.centre;
        self.centre = (before.0 - by.0 / w, before.1 - by.1 / h);
        self.settle(canvas);
        self.centre != before
    }

    pub fn wants(&self, canvas: Canvas) -> PageWanted {
        let [_, _, w, h] = booklet_room(canvas);
        let zoom = if self.crystal { 1 } else { self.zoom };
        let side = |room: f32| ((room * zoom as f32) as u32).clamp(1, BOOKLET_SIDE);
        PageWanted {
            page: self.page,
            room: (side(w), side(h)),
        }
    }

    pub fn set_face(&mut self, face: PageFace) {
        self.face = face;
    }

    pub fn set_count_face(&mut self, face: NetFace) {
        self.count = Some(face);
    }

    pub fn set_faces(&mut self, faces: BookletFaces) {
        self.faces = Some(faces);
    }

    /// The page's size on screen.
    fn size(&self, canvas: Canvas) -> Option<(f32, f32)> {
        let PageFace::Picture((_, w, h)) = self.face else {
            return None;
        };
        let (w, h) = (w as f32, h as f32);
        let [_, _, room_w, room_h] = booklet_room(canvas);
        let scale = (room_w / w).min(room_h / h) * self.zoom as f32;
        // Made for this size, to a point: drawn as it is, its letters stay sharp.
        let scale = if (scale - 1.0).abs() < 0.01 { 1.0 } else { scale };
        Some((w * scale, h * scale))
    }

    /// Where the room starts in a page `len` long, `at` being its middle.
    fn start(at: f32, len: f32, room: f32) -> f32 {
        (at * len - room / 2.0).clamp(0.0, (len - room).max(0.0))
    }

    /// Brings the middle back inside the page: a press takes effect at once after an edge.
    fn settle(&mut self, canvas: Canvas) {
        let Some((w, h)) = self.size(canvas) else {
            return;
        };
        let [_, _, room_w, room_h] = booklet_room(canvas);
        let middle = |at: f32, len: f32, room: f32| match len <= room {
            true => 0.5,
            false => (Self::start(at, len, room) + room / 2.0) / len,
        };
        self.centre = (middle(self.centre.0, w, room_w), middle(self.centre.1, h, room_h));
    }

    /// The part of the page on screen: its place, and what of the picture it shows.
    pub fn shown(&self, canvas: Canvas) -> Option<([f32; 4], [f32; 4])> {
        let (w, h) = self.size(canvas)?;
        let [left, top, room_w, room_h] = booklet_room(canvas);
        let axis = |at: f32, len: f32, from: f32, room: f32| {
            let seen = len.min(room);
            let place = (from + (room - seen) / 2.0).floor();
            (place, seen, Self::start(at, len, room) / len, seen / len)
        };
        let (x, sw, u, uw) = axis(self.centre.0, w, left, room_w);
        let (y, sh, v, vh) = axis(self.centre.1, h, top, room_h);
        Some(([x, y, sw, sh], [u, v, uw, vh]))
    }

    pub fn draw(&self, canvas: Canvas, ground: Option<MenuGround>, out: &mut Vec<Draw>) {
        draw_menu_ground(canvas, ground, out);
        if let (true, Some(f)) = (self.help, &self.faces) {
            return draw_help_screen(canvas, Some(f.help_title), None, Some(f.help), out);
        }
        self.draw_count(canvas, |_| COUNT_Y, out);
        self.draw_page(canvas, out);
    }

    /// The number of the page, its top at `y` of its height.
    pub(crate) fn draw_count(&self, canvas: Canvas, y: impl Fn(f32) -> f32, out: &mut Vec<Draw>) {
        if let Some(count) = self.count {
            centred(canvas, count, y(count.2 as f32).round(), out);
        }
    }

    /// The page alone, without its number nor its keys.
    pub(crate) fn draw_page(&self, canvas: Canvas, out: &mut Vec<Draw>) {
        match self.face {
            PageFace::Coming => {}
            PageFace::Said(words) => {
                let [_, top, _, room] = booklet_room(canvas);
                centred(canvas, words, (top + (room - words.2 as f32) / 2.0).floor(), out);
            }
            PageFace::Picture(cover) if self.crystal => {
                crate::crystal_case::draw(booklet_room(canvas), cover, out);
            }
            PageFace::Picture((tex, ..)) => {
                let Some(([x, y, w, h], uv)) = self.shown(canvas) else {
                    return;
                };
                out.push(Draw::Part { x, y, w, h, tex, alpha: 1.0, uv });
                draw_bar(canvas, uv, out);
            }
        }
    }

    pub fn draw_legends(&self, canvas: Canvas, light: bool, y: f32, out: &mut Vec<Draw>) {
        if let Some(faces) = &self.faces {
            let [close, help] = faces.legends[light as usize];
            crate::draw_legends(canvas, &[(close, 1.0)], false, y, out);
            if self.pages != 0 {
                crate::draw_legends(canvas, &[(help, 1.0)], true, y, out);
            }
        }
    }
}

fn centred(canvas: Canvas, (tex, w, h): NetFace, y: f32, out: &mut Vec<Draw>) {
    let (w, h) = (w as f32, h as f32);
    let x = canvas.centred(w).floor();
    out.push(Draw::Tex { x, y, w, h, tex, alpha: 1.0 });
}

/// How far down a page taller than the room is.
fn draw_bar(canvas: Canvas, [_, v, _, vh]: [f32; 4], out: &mut Vec<Draw>) {
    if vh >= 1.0 {
        return;
    }
    let [_, y, _, h] = booklet_room(canvas);
    let x = canvas.w - BAR_X - BAR_W;
    let thumb = (h * vh).max(BAR_MIN);
    out.push(Draw::Rect { x, y, w: BAR_W, h, colour: TRACK });
    out.push(Draw::Rect {
        x,
        y: y + (h - thumb) * v / (1.0 - vh),
        w: BAR_W,
        h: thumb,
        colour: THUMB,
    });
}

/// Y and MENU, for a bar that is `light` or not.
pub fn booklet_legends(light: bool) -> [UndoFace; 2] {
    booklet_case_legends(light, false)
}

pub fn booklet_case_legends(light: bool, crystal: bool) -> [UndoFace; 2] {
    let ink = Some(footer_ink(light));
    let close = with_hint(button_face(ButtonLegend::Y), "Close", ink, true);
    let help = with_hint(button_face(ButtonLegend::Menu), "Help", ink, false);
    let help = if crystal {
        let change = with_hint(button_face(ButtonLegend::X), "Case", ink, false);
        let gap = 8;
        let w = change.w + gap + help.w;
        let h = change.h.max(help.h);
        let mut rgba = vec![0; (w * h * 4) as usize];
        crate::plate::blit(&mut rgba, w, &change.rgba, change.w, change.h, 0, 0);
        crate::plate::blit(&mut rgba, w, &help.rgba, help.w, help.h, change.w + gap, 0);
        UndoFace { rgba, w, h }
    } else {
        help
    };
    [close, help]
}

/// Instructions shown where the box pictures would be.
pub fn missing_box_face() -> UndoFace {
    use crate::message_frame::{message_detail_face, message_title_face};
    use crate::plate::blit;

    let lines = [
        message_title_face("No box pictures"),
        message_detail_face("In Gamebit, open Tools, then File Manager."),
        message_detail_face("Open Boxes and your console's folder."),
        message_detail_face("Upload a JPG with the ROM file name."),
        message_detail_face("Example: Boxes/GBA/Game.front.jpg."),
    ];
    let w = lines.iter().map(|line| line.w).max().unwrap_or(0);
    let h = lines.iter().map(|line| line.h).sum();
    let mut rgba = vec![0; (w * h * 4) as usize];
    let mut y = 0;
    for line in lines {
        blit(&mut rgba, w, &line.rgba, line.w, line.h, (w - line.w) / 2, y);
        y += line.h;
    }
    UndoFace { rgba, w, h }
}

pub fn booklet_help_face(kind: BookletKind) -> UndoFace {
    let turned = match kind {
        BookletKind::Booklet => "Page",
        BookletKind::Box => "Side",
        BookletKind::Preview => "Picture",
    };
    let cross = join_faces(
        &button_pair(ButtonLegend::Left, ButtonLegend::Right),
        &up_down_pair(),
    );
    help_rows_face(vec![
        (button_pair(ButtonLegend::L1, ButtonLegend::R1), turned),
        (button_pair(ButtonLegend::A, ButtonLegend::B), "Zoom"),
        (cross, "Pan"),
    ])
}
