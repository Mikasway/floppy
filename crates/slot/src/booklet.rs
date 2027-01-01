//! The pages of a booklet: read on a thread of their own, one ahead, and handed to the screen.
//! The files are the player's and may be anything: how much one weighs is read before it is, how
//! wide its picture is before a pixel is decoded, and a page that fails is a phrase in its place.

use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use slot_gfx::TexId;
use slot_ui::{
    booklet_case_legends, booklet_help_face, decodable, menu_detail_face, missing_box_face,
    plain_file, thumbnail,
    title_face, BookletFaces, BookletKind, NetFace, PageFace, PageWanted, UndoFace, BOOKLET_HELP_TITLE,
    BOOKLET_SIDE, BOX_HELP_TITLE, PREVIEW_HELP_TITLE,
};

use crate::app::App;
use crate::search_faces::Pictures;

/// The most a page's file may weigh: a scan at 600 points an inch weighs half of it.
pub const PAGE_BYTES_MAX: u64 = 32 << 20;

/// A page in RGBA, no side past [`BOOKLET_SIDE`].
#[derive(Clone)]
pub struct Page {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Trouble {
    TooBig,
    Damaged,
}

impl Trouble {
    /// Said of a page of a booklet, or of any other picture.
    pub fn words(self, kind: BookletKind) -> &'static str {
        match (self, kind != BookletKind::Booklet) {
            (Trouble::TooBig, false) => "This page is too big",
            (Trouble::Damaged, false) => "This page can't be read",
            (Trouble::TooBig, true) => "This picture is too big",
            (Trouble::Damaged, true) => "This picture can't be read",
        }
    }
}

pub fn read_page(path: &Path) -> Result<Page, Trouble> {
    let bytes = plain_file::read(path, PAGE_BYTES_MAX).map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => Trouble::TooBig,
        _ => Trouble::Damaged,
    })?;
    // A decoder that panics on a file takes neither the thread nor the pages after it.
    catch_unwind(AssertUnwindSafe(|| decode(&bytes))).unwrap_or(Err(Trouble::Damaged))
}

/// What the file is comes from its first bytes, whatever its name says.
fn decode(bytes: &[u8]) -> Result<Page, Trouble> {
    let (rgba, w, h) = match bytes {
        [0xFF, 0xD8, ..] => jpeg(bytes),
        [b'R', b'I', b'F', b'F', ..] => webp(bytes),
        _ => png(bytes),
    }?;
    let (rgba, w, h) = match w.max(h) > BOOKLET_SIDE {
        true => thumbnail(&rgba, w, h, BOOKLET_SIDE, BOOKLET_SIDE),
        false => (rgba, w, h),
    };
    Ok(Page { rgba, w, h })
}

type Raw = Result<(Vec<u8>, u32, u32), Trouble>;

/// Before any pixel: a file of a few bytes can claim gigabytes.
fn fits(w: u32, h: u32) -> Result<(), Trouble> {
    match decodable(w, h) {
        true => Ok(()),
        false => Err(Trouble::TooBig),
    }
}

fn jpeg(bytes: &[u8]) -> Raw {
    let damaged = |_| Trouble::Damaged;
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    decoder.read_info().map_err(damaged)?;
    let info = decoder.info().ok_or(Trouble::Damaged)?;
    fits(info.width.into(), info.height.into())?;
    // A half or a quarter of the page when that is enough: as much less to hold and to decode.
    let side = BOOKLET_SIDE as u16;
    let (w, h) = decoder.scale(side, side).map_err(damaged)?;
    let pixels = decoder.decode().map_err(damaged)?;
    let rgba = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => opaque(&pixels, 3),
        jpeg_decoder::PixelFormat::L8 => opaque(&pixels, 1),
        _ => return Err(Trouble::Damaged),
    };
    let (w, h) = (w.into(), h.into());
    Ok(match decoder.exif_data() {
        Some(exif) => slot_ui::upright(rgba, w, h, exif),
        None => (rgba, w, h),
    })
}

fn webp(bytes: &[u8]) -> Raw {
    let damaged = |_| Trouble::Damaged;
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(damaged)?;
    let (w, h) = decoder.dimensions();
    fits(w, h)?;
    let mut pixels = vec![0; decoder.output_buffer_size().ok_or(Trouble::Damaged)?];
    decoder.read_image(&mut pixels).map_err(damaged)?;
    let rgba = match decoder.has_alpha() {
        true => on_paper(pixels),
        false => opaque(&pixels, 3),
    };
    Ok(match decoder.exif_metadata() {
        Ok(Some(exif)) => slot_ui::upright(rgba, w, h, &exif),
        _ => (rgba, w, h),
    })
}

fn png(bytes: &[u8]) -> Raw {
    // Its size is always at the same place. Asked first: the decoder says no more than no.
    let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Trouble::Damaged);
    }
    let (Some(w), Some(h)) = (side(16), side(20)) else {
        return Err(Trouble::Damaged);
    };
    fits(w, h)?;
    let (rgba, w, h) = slot_ui::decode_png_bytes(bytes).ok_or(Trouble::Damaged)?;
    Ok((on_paper(rgba), w, h))
}

/// Pixels of one grey or three colours, in RGBA.
fn opaque(pixels: &[u8], of: usize) -> Vec<u8> {
    let rgba = |p: &[u8]| [p[0], p[of / 2], p[of - 1], 255];
    pixels.chunks_exact(of).flat_map(rgba).collect()
}

/// What is see-through shows white: black letters would be lost on the menu's dark ground.
fn on_paper(mut rgba: Vec<u8>) -> Vec<u8> {
    for px in rgba.chunks_exact_mut(4).filter(|px| px[3] < 255) {
        let a = u32::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        px[3] = 255;
    }
    rgba
}

struct Ask {
    page: PathBuf,
    next: Option<PathBuf>,
    room: (u32, u32),
}

#[derive(Default)]
struct Desk {
    /// Only the last one: the pages gone by in between are read by no one.
    ask: Option<Ask>,
    closed: bool,
}

type Shared = Arc<(Mutex<Desk>, Condvar)>;
type Answer = (PathBuf, (u32, u32), Result<Page, Trouble>);

/// The thread that reads. It ends with this, once the page in its hands is done.
pub struct Reader {
    desk: Shared,
    done: Receiver<Answer>,
}

fn at_desk(desk: &Shared) -> MutexGuard<'_, Desk> {
    desk.0.lock().unwrap_or_else(|e| e.into_inner())
}

impl Reader {
    pub fn spawn() -> Self {
        let desk = Shared::default();
        let (tell, done) = channel();
        let theirs = desk.clone();
        let thread = std::thread::Builder::new().name("slot-booklet".into());
        if let Err(e) = thread.spawn(move || work(&theirs, &tell)) {
            eprintln!("slot: booklet: no thread: {e}");
        }
        Reader { desk, done }
    }

    /// Asks for `page` no larger than `room`, and has `next` read ahead.
    pub fn ask(&self, page: PathBuf, next: Option<PathBuf>, room: (u32, u32)) {
        at_desk(&self.desk).ask = Some(Ask { page, next, room });
        self.desk.1.notify_all();
    }

    /// The page asked for, once it is there.
    pub fn poll(&self, page: &Path, room: (u32, u32)) -> Option<Result<Page, Trouble>> {
        loop {
            match self.done.try_recv() {
                Ok((of, at, read)) if of == page && at == room => return Some(read),
                Ok(_) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some(Err(Trouble::Damaged)),
            }
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        at_desk(&self.desk).closed = true;
        self.desk.1.notify_all();
    }
}

/// The pages read, this one and the next: a zoom does not read its page again.
type Kept = Vec<(PathBuf, Result<Page, Trouble>)>;

fn work(desk: &Shared, tell: &Sender<Answer>) {
    let mut kept = Kept::new();
    loop {
        let Ask { page, next, room } = {
            let mut now = at_desk(desk);
            loop {
                if now.closed {
                    return;
                }
                if let Some(ask) = now.ask.take() {
                    break ask;
                }
                now = desk.1.wait(now).unwrap_or_else(|e| e.into_inner());
            }
        };
        // Before the next one is read: two pages held, never three.
        kept.retain(|(path, _)| *path == page || Some(path) == next.as_ref());
        let read = match keep(&mut kept, &page) {
            Ok(p) => {
                let (rgba, w, h) = thumbnail(&p.rgba, p.w, p.h, room.0, room.1);
                Ok(Page { rgba, w, h })
            }
            Err(trouble) => Err(*trouble),
        };
        if tell.send((page, room, read)).is_err() {
            return;
        }
        let idle = {
            let now = at_desk(desk);
            now.ask.is_none() && !now.closed
        };
        if let Some(next) = next.filter(|_| idle) {
            let _ = keep(&mut kept, &next);
        }
    }
}

fn keep<'a>(kept: &'a mut Kept, path: &Path) -> &'a Result<Page, Trouble> {
    let at = kept.iter().position(|(of, _)| of == path).unwrap_or_else(|| {
        let began = std::time::Instant::now();
        let read = read_page(path);
        let said = match &read {
            Ok(page) => format!("{}x{}", page.w, page.h),
            Err(trouble) => format!("{trouble:?}"),
        };
        let ms = began.elapsed().as_millis();
        eprintln!("slot: booklet: {}: {said} in {ms} ms", path.display());
        kept.push((path.into(), read));
        kept.len() - 1
    });
    &kept[at].1
}

/// Puts on screen what the open booklet wants. Its pictures are kept from one to the next.
#[derive(Default)]
pub struct BookletSync {
    reader: Option<Reader>,
    asked: Option<PageWanted>,
    /// Whether the page asked for is still to come.
    waiting: bool,
    count: String,
    page: Option<TexId>,
    others: Vec<TexId>,
}

impl BookletSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let canvas = app.canvas();
        let Some((booklet, pages)) = app.booklet() else {
            if self.reader.take().is_some() {
                // The largest picture of all: not kept for a booklet that may never open again.
                let point = UndoFace { rgba: vec![0; 4], w: 1, h: 1 };
                self.page = self.page.map(|id| pictures.put(Some(id), &point));
                (self.asked, self.waiting) = (None, false);
                self.count.clear();
            }
            return;
        };
        let (wants, count, kind) = (booklet.wants(canvas), booklet.count_text(), booklet.kind());
        // Opened again since the last frame, it has none of what the one before was given.
        let crystal = booklet.crystal_available;
        let anew = booklet.face() == PageFace::Coming && (!self.waiting || pages.is_empty());
        if kind == BookletKind::Box && wants.page == pages.len() && (anew || self.asked != Some(wants)) {
            if let Some(face) = booklet.save_report_face() {
                self.reader = None;
                self.waiting = false;
                self.asked = Some(wants);
                let labels = self.faces(kind, crystal, pictures);
                let count_face = self.put(pictures, 0, &menu_detail_face(&count));
                let page = self.put(pictures, 9, &face);
                app.set_booklet_faces(labels);
                app.set_booklet_count(count_face);
                app.set_booklet_page(PageFace::Picture(page));
                self.count = count;
                return;
            }
        }
        let Some(page) = pages.get(wants.page).cloned() else {
            if anew {
                app.set_booklet_faces(self.faces(kind, crystal, pictures));
                let message = if kind == BookletKind::Box {
                    missing_box_face()
                } else {
                    menu_detail_face(Trouble::Damaged.words(kind))
                };
                app.set_booklet_page(PageFace::Said(self.put(pictures, 1, &message)));
            }
            return;
        };
        let next = pages.get(wants.page + 1).cloned();
        if self.reader.is_none() || anew {
            app.set_booklet_faces(self.faces(kind, crystal, pictures));
            self.count.clear();
        }
        let reader = self.reader.get_or_insert_with(Reader::spawn);
        if self.asked != Some(wants) || anew {
            reader.ask(page.clone(), next, wants.room);
            (self.asked, self.waiting) = (Some(wants), true);
        }
        let read = reader.poll(&page, wants.room);
        if self.count != count {
            let face = self.put(pictures, 0, &menu_detail_face(&count));
            app.set_booklet_count(face);
            self.count = count;
        }
        let Some(read) = read.filter(|_| self.waiting) else {
            return;
        };
        self.waiting = false;
        app.set_booklet_page(match read {
            Ok(Page { rgba, w, h }) => {
                let id = pictures.put(self.page, &UndoFace { rgba, w, h });
                self.page = Some(id);
                PageFace::Picture((id, w, h))
            }
            Err(trouble) => {
                PageFace::Said(self.put(pictures, 1, &menu_detail_face(trouble.words(kind))))
            }
        });
    }

    /// Made anew for each booklet: the style and the language may have changed since.
    fn faces(&mut self, kind: BookletKind, crystal: bool, pictures: &mut impl Pictures) -> BookletFaces {
        let mut legend = |at: usize, face: &UndoFace| {
            let (id, w, _) = self.put(pictures, at, face);
            (id, w)
        };
        let [dark, light] = [false, true].map(|light| booklet_case_legends(light, crystal));
        let legends = [
            [legend(2, &dark[0]), legend(3, &dark[1])],
            [legend(4, &light[0]), legend(5, &light[1])],
        ];
        let title = match kind {
            BookletKind::Booklet => BOOKLET_HELP_TITLE,
            BookletKind::Box => BOX_HELP_TITLE,
            BookletKind::Preview => PREVIEW_HELP_TITLE,
        };
        let (help_title, _) = legend(6, &title_face(title));
        BookletFaces {
            legends,
            help: self.put(pictures, 7, &booklet_help_face(kind)),
            help_title,
        }
    }

    fn put(&mut self, pictures: &mut impl Pictures, at: usize, face: &UndoFace) -> NetFace {
        while self.others.len() <= at {
            let point = UndoFace { rgba: vec![0; 4], w: 1, h: 1 };
            let id = pictures.put(None, &point);
            self.others.push(id);
        }
        let id = pictures.put(Some(self.others[at]), face);
        self.others[at] = id;
        (id, face.w, face.h)
    }
}
