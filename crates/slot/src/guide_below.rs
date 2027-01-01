//! The guide, or the pictures beside it, on the second screen while the game plays on the first.
//! It is read with the finger: the game keeps every button. The card is read and written on a
//! thread of its own, and the screen is drawn again only when `below_stamp` changes.

use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Duration;

use slot_ui::{Booklet, PadFaces, PadKey, PadState};

use super::*;

/// How long the console waits for the places to be on the card before it stops.
const KEPT_WAIT: Duration = Duration::from_secs(2);

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Sheet {
    Text,
    Pictures,
}

enum Loaded {
    Text(Box<Guide>, PathBuf),
    Pictures(Box<Booklet>, Vec<PathBuf>, PathBuf),
    Missing,
    Unreadable,
}

pub(super) struct Below {
    game: (Platform, String),
    sheet: Sheet,
    /// The game has a text and pictures.
    both: bool,
    text: Option<(Guide, PathBuf)>,
    pictures: Option<(Booklet, Vec<PathBuf>, PathBuf)>,
    coming: Option<Receiver<(Loaded, bool)>>,
    faces: Option<PadFaces>,
    pressed: Option<PadKey>,
    /// Where the finger was. None before it is lifted once: one already down opened nothing here.
    finger: Option<(f32, f32)>,
    lifted: bool,
}

type Job = Box<dyn FnOnce() + Send>;

/// One job after the other: a place is on the card before it is read again.
#[derive(Default)]
pub(super) struct Desk(Option<Sender<Job>>);

impl Desk {
    fn give(&mut self, job: Job) {
        let jobs = self.0.get_or_insert_with(|| {
            let (jobs, work) = channel::<Job>();
            let thread = std::thread::Builder::new().name("slot-guide".into());
            if let Err(e) = thread.spawn(move || work.into_iter().for_each(|job| job())) {
                eprintln!("slot: guide: no thread: {e}");
            }
            jobs
        });
        // No thread to do it: done here.
        if let Err(back) = jobs.send(job) {
            self.0 = None;
            back.0();
        }
    }

    fn finish(&mut self) {
        if self.0.is_some() {
            let (tell, done) = channel();
            self.give(Box::new(move || {
                let _ = tell.send(());
            }));
            let _ = done.recv_timeout(KEPT_WAIT);
        }
    }
}

/// What is asked for, and whether the game has the other as well.
fn load(root: &Path, platform: Platform, stem: &str, sheet: Sheet, canvas: Canvas) -> (Loaded, bool) {
    let text = slot_store::find_guide(root, platform, stem);
    let pictures = slot_store::find_booklet(root, platform, stem);
    let both = text.is_some() && pictures.is_some();
    let loaded = match sheet {
        Sheet::Text => text.map(|path| load_text(root, path, canvas)),
        Sheet::Pictures => pictures.map(|dir| load_pictures(root, dir)),
    };
    (loaded.unwrap_or(Loaded::Missing), both)
}

fn load_pictures(root: &Path, dir: PathBuf) -> Loaded {
    let pages = slot_store::booklet_pages(&dir);
    let at = slot_store::read_booklet_spot(root, &dir);
    Loaded::Pictures(Box::new(Booklet::new(pages.len(), at)), pages, dir)
}

fn load_text(root: &Path, path: PathBuf, canvas: Canvas) -> Loaded {
    match slot_store::read_guide(&path) {
        Ok(lines) => {
            let mut guide = Guide::new(lines, slot_store::read_guide_spot(root, &path), canvas);
            // There is no key to go sideways.
            if !guide.wrap() {
                guide.toggle_wrap(canvas);
            }
            Loaded::Text(Box::new(guide), path)
        }
        Err(e) => {
            eprintln!("slot: guide: {}: {e}", path.display());
            Loaded::Unreadable
        }
    }
}

impl App {
    /// Whether what is asked for in the game is read on the second screen: there is one, and the
    /// game does not draw on it.
    pub(super) fn reads_below(&self) -> bool {
        self.two_panels && matches!(self.phase, Phase::Playing { .. }) && !self.ds_seated()
    }

    /// Shows `sheet` and gives the game back. Asked for again, it goes away.
    pub(super) fn open_below(&mut self, sheet: Sheet) {
        let game = self.seated_cart().map(|c| (c.platform, c.stem.clone()));
        let (Some(root), Some(game)) = (self.root.clone(), game) else {
            return self.refuse();
        };
        self.in_game_menu = None;
        let same = self.below.as_ref().is_some_and(|b| b.sheet == sheet);
        let (faces, both) = self.below.as_ref().map_or((None, false), |b| (b.faces, b.both));
        self.shut_below();
        if same {
            return;
        }
        let (tell, coming) = channel();
        let ((platform, stem), canvas) = (game.clone(), self.canvas());
        self.guide_desk.give(Box::new(move || {
            let _ = tell.send(load(&root, platform, &stem, sheet, canvas));
        }));
        self.below = Some(Below {
            game,
            sheet,
            both,
            text: None,
            pictures: None,
            coming: Some(coming),
            faces,
            pressed: None,
            finger: None,
            lifted: false,
        });
        self.below_changed();
    }

    /// Has the place kept, for the next time.
    fn keep_below(&mut self) {
        let (Some(root), Some(below)) = (self.root.clone(), &self.below) else {
            return;
        };
        if let Some((guide, path)) = &below.text {
            let (path, spot) = (path.clone(), guide.spot());
            self.guide_desk.give(Box::new(move || {
                if let Err(e) = slot_store::write_guide_spot(&root, &path, spot) {
                    eprintln!("slot: guide: {}: {e}", path.display());
                }
            }));
        } else if let Some((pictures, _, dir)) = &below.pictures {
            let (dir, page) = (dir.clone(), pictures.page());
            self.guide_desk.give(Box::new(move || {
                if let Err(e) = slot_store::write_booklet_spot(&root, &dir, page) {
                    eprintln!("slot: booklet: {}: {e}", dir.display());
                }
            }));
        }
    }

    pub(super) fn shut_below(&mut self) {
        self.keep_below();
        if self.below.take().is_some() {
            self.below_changed();
        }
    }

    /// The console sleeps or stops: the place is on the card when this returns.
    pub fn rest_below(&mut self) {
        self.keep_below();
        self.guide_desk.finish();
    }

    fn below_changed(&mut self) {
        self.below_stamp += 1;
    }

    /// It goes with its game, and with the second screen.
    pub(super) fn below_tick(&mut self) {
        let Some(below) = &mut self.below else {
            return;
        };
        let loaded = match below.coming.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => None,
            Some(Err(TryRecvError::Disconnected)) => Some(Loaded::Unreadable),
            Some(Ok((loaded, both))) => {
                below.both = both;
                Some(loaded)
            }
        };
        match loaded {
            None => {}
            Some(Loaded::Text(guide, path)) => {
                (below.text, below.coming) = (Some((*guide, path)), None);
                self.below_changed();
            }
            Some(Loaded::Pictures(pictures, pages, dir)) => {
                (below.pictures, below.coming) = (Some((*pictures, pages, dir)), None);
                self.below_changed();
            }
            Some(Loaded::Missing) => {
                self.refuse();
                return self.shut_below();
            }
            Some(Loaded::Unreadable) => {
                self.hud.toast(Toast::GuideClosed, self.now());
                return self.shut_below();
            }
        }
        let seated = matches!(
            self.phase,
            Phase::Playing { .. } | Phase::Polaroids { .. } | Phase::Doze { .. }
        );
        let its = self.below.as_ref().zip(self.seated_cart());
        let its = its.is_some_and(|(b, c)| b.game.0 == c.platform && b.game.1 == c.stem);
        if !(self.two_panels && seated && its) {
            self.shut_below();
        }
    }

    /// Whether it is on the second screen now: a menu takes its place, and gives it back.
    pub(super) fn below_shown(&self) -> bool {
        self.below.is_some() && self.reads_below() && !self.menu_on_bottom()
    }

    /// Changes each time the second screen is to be drawn again. None when a guide is not on it.
    pub fn below_stamp(&self) -> Option<u64> {
        self.below_shown().then_some(self.below_stamp)
    }

    fn pad_state(&self, below: &Below) -> PadState {
        let text = below.text.as_ref().map(|(g, _)| g);
        PadState {
            pictures: below.sheet == Sheet::Pictures,
            both: below.both,
            chapters: text.is_some_and(Guide::has_chapters),
            marked: text.is_some_and(Guide::has_mark),
        }
    }

    pub(super) fn draw_below(&self, out: &mut Vec<Draw>) {
        let Some(below) = &self.below else {
            return;
        };
        let canvas = self.canvas();
        out.push(Draw::Rect { x: 0.0, y: 0.0, w: canvas.w, h: canvas.h, colour: [0.0, 0.0, 0.0, 1.0] });
        if let Some((guide, _)) = &below.text {
            slot_ui::draw_text_below(canvas, guide, out);
        } else if let Some((pictures, ..)) = &below.pictures {
            slot_ui::draw_pictures_below(canvas, pictures, out);
        }
        if let Some(faces) = &below.faces {
            slot_ui::draw_pad(canvas, self.pad_state(below), faces, below.pressed, out);
        }
    }

    /// The finger on the second screen, as [`crate::input::touch`] tells it.
    pub fn touch_below(&mut self, at: Option<(u8, u8)>) {
        let (shown, canvas) = (self.below_shown(), self.canvas());
        let Some(below) = &mut self.below else {
            return;
        };
        let at = at.filter(|_| shown).map(|(x, y)| {
            let on = |v: u8, of: u32, len: f32| (f32::from(v) + 0.5) * len / of as f32;
            (on(x, slot_gfx::DS_SCREEN_W, canvas.w), on(y, slot_gfx::DS_SCREEN_H, canvas.h))
        });
        let Some(now) = at else {
            (below.lifted, below.finger) = (shown, None);
            if below.pressed.take().is_some() {
                self.below_changed();
            }
            return;
        };
        if !below.lifted {
            return;
        }
        match below.finger.replace(now) {
            None => {
                let below = self.below.as_ref();
                let key = below.and_then(|b| {
                    let state = self.pad_state(b);
                    let keys = slot_ui::pad_keys(canvas, state, b.faces.as_ref()?);
                    slot_ui::pad_hit(&keys, now).filter(|key| slot_ui::pad_lit(*key, state))
                });
                if let Some(key) = key {
                    self.press_below(key);
                }
            }
            Some(from) if below.pressed.is_none() => {
                let by = (now.0 - from.0, now.1 - from.1);
                let pictures = below.pictures.as_mut();
                if pictures.is_some_and(|(p, ..)| p.drag(by, canvas)) {
                    self.below_changed();
                }
            }
            Some(_) => {}
        }
    }

    fn press_below(&mut self, key: PadKey) {
        let canvas = self.canvas();
        let Some(below) = &mut self.below else {
            return;
        };
        below.pressed = Some(key);
        match key {
            PadKey::Close => return self.shut_below(),
            PadKey::Other => {
                let other = match below.sheet {
                    Sheet::Text => Sheet::Pictures,
                    Sheet::Pictures => Sheet::Text,
                };
                return self.open_below(other);
            }
            _ => {}
        }
        // The place would be lost to the text that comes.
        if below.coming.is_some() {
            return self.below_changed();
        }
        if let Some((guide, path)) = &mut below.text {
            match key {
                PadKey::Smaller | PadKey::Larger => {
                    let by = if key == PadKey::Larger { 1 } else { -1 };
                    if let Some(lay) = guide.resized(by, canvas) {
                        let (tell, coming) = channel();
                        let (path, both) = (path.clone(), below.both);
                        below.coming = Some(coming);
                        self.guide_desk.give(Box::new(move || {
                            let _ = tell.send((Loaded::Text(Box::new(lay()), path), both));
                        }));
                    }
                }
                PadKey::Mark => guide.toggle_mark(),
                PadKey::Marked => drop(guide.go_to_mark(canvas)),
                PadKey::ChapterBack => drop(guide.chapter(-1, canvas)),
                PadKey::ChapterOn => drop(guide.chapter(1, canvas)),
                PadKey::PageBack => guide.page(-1, canvas),
                PadKey::PageOn => guide.page(1, canvas),
                PadKey::Close | PadKey::Other => {}
            }
        } else if let Some((pictures, ..)) = &mut below.pictures {
            match key {
                PadKey::Smaller => pictures.zoom_by(-1, canvas),
                PadKey::Larger => pictures.zoom_by(1, canvas),
                PadKey::PageBack => pictures.turn(-1),
                PadKey::PageOn => pictures.turn(1),
                _ => {}
            }
        }
        if key == PadKey::Mark {
            self.keep_below();
        }
        self.below_changed();
    }

    /// Whether the words of its keys are still to be drawn.
    pub fn wants_pad_faces(&self) -> bool {
        self.below.as_ref().is_some_and(|b| b.faces.is_none())
    }

    pub fn set_pad_faces(&mut self, faces: PadFaces) {
        if let Some(below) = &mut self.below {
            below.faces = Some(faces);
            self.below_changed();
        }
    }

    /// The guide on the second screen, for the one that draws its page.
    pub(super) fn text_below(&self) -> Option<&Guide> {
        self.below.as_ref()?.text.as_ref().map(|(g, _)| g)
    }

    /// The same, about to be given what it asked for: the screen is to be drawn again.
    pub(super) fn text_below_mut(&mut self) -> Option<&mut Guide> {
        self.below_stamp += 1;
        self.below.as_mut()?.text.as_mut().map(|(g, _)| g)
    }

    pub(super) fn pictures_below(&self) -> Option<(&Booklet, &[PathBuf])> {
        self.below.as_ref()?.pictures.as_ref().map(|(b, pages, _)| (b, &pages[..]))
    }

    pub(super) fn pictures_below_mut(&mut self) -> Option<&mut Booklet> {
        self.below_stamp += 1;
        self.below.as_mut()?.pictures.as_mut().map(|(b, ..)| b)
    }

    /// Whether it is still being read from the card.
    pub fn below_coming(&self) -> bool {
        self.below.as_ref().is_some_and(|b| b.coming.is_some())
    }
}
