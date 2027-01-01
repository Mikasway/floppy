//! Checking the card's games from the menu: the thread that reads, what the page shows and the
//! row chosen. Nothing is kept: leaving the page forgets what it found, and stops the reading.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use slot_store::{clean_label, Blocker, CardCheck, CardReport, Fault, Problem};
use slot_ui::i18n::tr;
use slot_ui::{
    Canvas, Draw, Hud, LaunchNotice, MenuGround, Millis, NetFace, NetLine, NetworkList, TexId,
    MOUTH_H,
};

use crate::check_games_repair::{Mending, View};
use crate::search::{Row, Step};

/// The rows the list shows at most; the count over it stays the true one.
const MAX_ROWS: usize = 200;
/// How often the count of the games done is drawn again.
const COUNT_MS: Millis = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Running,
    /// A few words and nothing to choose: all is well, no game, or a card that does not read.
    Said,
    List,
    Detail,
    /// The rows of a repair: its lines, then its question.
    Repair,
}

impl Page {
    /// Whether it is rows to choose from.
    pub fn lists(self) -> bool {
        matches!(self, Page::List | Page::Repair)
    }
}

/// How many games are done, and of how many.
#[derive(Default)]
struct Count([AtomicUsize; 2]);

struct Run {
    stop: Arc<AtomicBool>,
    count: Arc<Count>,
    end: Receiver<CardCheck>,
    /// The count on screen, and when it may change again.
    shown: (usize, usize),
    next: Millis,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

struct List {
    report: CardReport,
    selected: usize,
    detail: bool,
    /// The repair of the chosen file's sheet, when its detail is open and it can be mended.
    mending: Option<Mending>,
}

enum State {
    Running(Run),
    Listed(List),
    Unreadable,
}

/// The pictures of the page, made by [`crate::check_games_faces::CheckSync`].
#[derive(Default)]
pub struct Faces {
    /// The lines of [`CheckGames::words`].
    pub words: Vec<NetFace>,
    /// The rows on screen, the first of them being the list's `first`, of `count` in all.
    pub lines: Vec<NetLine>,
    pub first: usize,
    pub count: usize,
    pub notice: Option<TexId>,
    /// The way out and what A does, dark then light.
    pub legends: Option<[[(TexId, u32); 2]; 2]>,
}

#[derive(Default)]
pub struct CheckGames {
    state: Option<State>,
    faces: Faces,
}

/// The file to put back, as its row names it.
fn file_of(blocker: &Blocker) -> &str {
    match blocker {
        Blocker::Bios { any_of, .. } => any_of[0],
        Blocker::CueFile { file, .. }
        | Blocker::PortFile { file, .. }
        | Blocker::Unreadable { file, .. }
        | Blocker::M3uDisc { disc: file, .. } => file,
    }
}

fn folder_of(blocker: &Blocker) -> &str {
    match blocker {
        Blocker::Bios { folder, .. }
        | Blocker::CueFile { folder, .. }
        | Blocker::PortFile { folder, .. }
        | Blocker::Unreadable { folder, .. }
        | Blocker::M3uDisc { folder, .. } => folder,
    }
}

/// The file, and under it what is wrong, for which game, on which console. The words are put in
/// the player's language here: a row's face takes them for names.
fn row(problem: &Problem) -> Row {
    let file = file_of(&problem.blocker);
    let fault = match problem.fault {
        _ if problem.starts => "Incomplete",
        Fault::Missing => "Missing",
        Fault::Unreadable => "Unreadable",
        Fault::Empty => "Empty",
    };
    let mut said = vec![tr(fault).into_owned()];
    match &problem.games[..] {
        _ if problem.count > 1 => said.push(tr(&format!("{} games", problem.count)).into_owned()),
        // The file is the game, or named like it.
        [game, ..] if file.rsplit_once('.').is_none_or(|(stem, _)| stem != game) => {
            said.push(clean_label(game));
        }
        _ => {}
    }
    said.push(problem.platform.name().to_string());
    Row {
        title: file.to_string(),
        place: said.join(" \u{b7} "),
    }
}

/// `n` of them: "1 problem", "8 problems".
fn some(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {many}"),
    }
}

impl CheckGames {
    /// Has `job` done by a thread of its own, in place of the one there was.
    pub fn start(
        &mut self,
        job: impl FnOnce(&AtomicBool, &mut dyn FnMut(usize, usize)) -> CardCheck + Send + 'static,
    ) {
        let (stop, count) = (Arc::new(AtomicBool::new(false)), Arc::new(Count::default()));
        let (tell, end) = channel();
        let (heard, counted) = (stop.clone(), count.clone());
        let work = move || {
            let began = Instant::now();
            let found = job(&heard, &mut |done, total| {
                counted.0[1].store(total, Relaxed);
                counted.0[0].store(done, Relaxed);
            });
            let ms = began.elapsed().as_secs_f32() * 1_000.0;
            match &found {
                CardCheck::Done(report) => eprintln!(
                    "slot: check: {} games in {ms:.0} ms, {} problems, capped {}",
                    report.games,
                    report.problems.len(),
                    report.capped
                ),
                CardCheck::Stopped => eprintln!("slot: check: stopped after {ms:.0} ms"),
                CardCheck::Unreadable => {
                    eprintln!("slot: check: the card is lost after {ms:.0} ms")
                }
            }
            let _ = tell.send(found);
        };
        self.state = match std::thread::Builder::new().name("check".into()).spawn(work) {
            Ok(_) => Some(State::Running(Run {
                stop,
                count,
                end,
                shown: (0, 0),
                next: 0,
            })),
            Err(e) => {
                eprintln!("slot: check: no thread: {e}");
                Some(State::Unreadable)
            }
        };
    }

    /// Takes the count of the games done, and the end when it is there.
    pub fn poll(&mut self, now: Millis) {
        let Some(State::Running(run)) = &mut self.state else {
            return;
        };
        if now >= run.next {
            let [done, total] = [0, 1].map(|at| run.count.0[at].load(Relaxed));
            run.shown = (done, total);
            run.next = now + COUNT_MS;
        }
        self.state = match run.end.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(CardCheck::Done(report)) => Some(State::Listed(List {
                report,
                selected: 0,
                detail: false,
                mending: None,
            })),
            Ok(CardCheck::Stopped) => None,
            Ok(CardCheck::Unreadable) => Some(State::Unreadable),
            Err(TryRecvError::Disconnected) => {
                eprintln!("slot: check: the thread is gone");
                Some(State::Unreadable)
            }
        };
    }

    /// Stops the reading and forgets what was found.
    pub fn close(&mut self) {
        self.state = None;
    }

    pub fn page(&self) -> Option<Page> {
        Some(match self.state.as_ref()? {
            State::Running(_) => Page::Running,
            State::Unreadable => Page::Said,
            State::Listed(list) if list.report.problems.is_empty() => Page::Said,
            State::Listed(list) if list.detail => match list.mending.as_ref().map(Mending::view) {
                None | Some(View::Told) => Page::Detail,
                Some(View::Rows) => Page::Repair,
                Some(View::Ended) => Page::Said,
            },
            State::Listed(_) => Page::List,
        })
    }

    fn list(&self) -> Option<&List> {
        match &self.state {
            Some(State::Listed(list)) if !list.report.problems.is_empty() => Some(list),
            _ => None,
        }
    }

    fn mending(&self) -> Option<&Mending> {
        self.list()?.mending.as_ref()
    }

    /// How many rows the list has, and the one chosen.
    pub fn place(&self) -> Option<(usize, usize)> {
        let list = self.list()?;
        if let Some(place) = self.mending().and_then(Mending::place) {
            return Some(place);
        }
        Some((list.report.problems.len().min(MAX_ROWS), list.selected))
    }

    pub fn rows(&self, start: usize, len: usize) -> Vec<Row> {
        if let Some(mending) = self.mending().filter(|m| m.view() == View::Rows) {
            return mending.rows().into_iter().skip(start).take(len).collect();
        }
        let problems = self.list().map_or(&[][..], |l| &l.report.problems);
        problems
            .iter()
            .take(MAX_ROWS)
            .skip(start)
            .take(len)
            .map(row)
            .collect()
    }

    /// The page's lines but for the list's rows, in English: the first is its title.
    pub fn words(&self) -> Vec<String> {
        match &self.state {
            None => Vec::new(),
            Some(State::Running(run)) => {
                let (done, total) = run.shown;
                // The card's folders are still being listed.
                let count = (total > 0).then(|| format!("{done} of {total}"));
                ["Checking Games".to_string()]
                    .into_iter()
                    .chain(count)
                    .collect()
            }
            Some(State::Unreadable) => vec![
                "Can't read the card".into(),
                "The check has stopped".into(),
                "Power off and reseat the card".into(),
            ],
            Some(State::Listed(List { report, detail, mending, .. })) => {
                let games = some(report.games, "game checked", "games checked");
                match report.problems.len() {
                    0 if report.capped => vec![games, "Too many files to check them all".into()],
                    0 if report.games == 0 => vec!["No games on the card".into()],
                    0 => vec!["Nothing is missing".into(), games],
                    _ if *detail => mending.as_ref().map_or(Vec::new(), Mending::words),
                    n => vec![some(n, "problem", "problems")],
                }
            }
        }
    }

    /// What is said of the chosen file while its detail is open: the words of a launch. An empty
    /// file is there, so it is one to copy again.
    pub fn notice(&self) -> Option<LaunchNotice> {
        let list = self.list().filter(|l| l.detail)?;
        if let Some(mending) = &list.mending {
            return (mending.view() == View::Told).then(|| mending.notice());
        }
        let problem = &list.report.problems[list.selected];
        let blocker = match problem.fault {
            Fault::Empty => Blocker::Unreadable {
                file: file_of(&problem.blocker).into(),
                folder: folder_of(&problem.blocker).into(),
            },
            _ => problem.blocker.clone(),
        };
        LaunchNotice::of(&[blocker])
    }

    pub fn step(&mut self, step: Step) {
        let Some((count, _)) = self.place() else {
            return;
        };
        if let Some(State::Listed(list)) = self.state.as_mut() {
            if let Some(mending) = &mut list.mending {
                mending.step(step);
            } else if !list.detail {
                list.selected = step.from(list.selected, count);
            }
        }
    }

    /// A: the detail of the chosen file, then the repair of the sheet that names it. The sheet is
    /// read as the detail opens, and only written once the player chose to.
    pub fn open(&mut self, root: Option<&Path>) {
        if self.place().is_none() {
            return;
        }
        let Some(State::Listed(list)) = &mut self.state else {
            return;
        };
        match (&mut list.mending, root) {
            (Some(mending), Some(root)) => mending.next(root),
            _ if list.detail => {}
            (_, root) => {
                let problem = &list.report.problems[list.selected];
                list.detail = true;
                list.mending = root
                    .filter(|_| problem.fault == Fault::Missing)
                    .and_then(|root| Mending::of(root, &problem.blocker));
            }
        }
    }

    /// B: one page back, else out of the page. True after a repair: what was found is out of date,
    /// and the card is to be read again.
    pub fn back(&mut self) -> bool {
        match &mut self.state {
            Some(State::Listed(list)) if list.detail => {
                let ended = list.mending.as_ref().is_some_and(|m| m.view() == View::Ended);
                if !list.mending.as_mut().is_some_and(Mending::back) {
                    (list.detail, list.mending) = (false, None);
                }
                ended
            }
            _ => {
                self.close();
                false
            }
        }
    }

    /// What B and A do on the page, in English; no word where A does nothing.
    pub fn legend_words(&self) -> [&'static str; 2] {
        let mending = self.mending().map_or("", Mending::legend);
        match self.page() {
            Some(Page::Running) => ["Stop", ""],
            Some(Page::List) => ["Back", "Details"],
            _ => ["Back", mending],
        }
    }

    pub fn set_faces(&mut self, faces: Faces) {
        self.faces = faces;
    }

    pub fn faces(&self) -> &Faces {
        &self.faces
    }

    /// The way out and what A does: the second only shows where A does something.
    pub fn legends(&self, light: bool) -> Option<[(TexId, u32); 2]> {
        self.faces.legends.map(|l| l[light as usize])
    }

    pub fn draw(
        &self,
        canvas: Canvas,
        pointer: Option<NetFace>,
        ground: Option<MenuGround>,
        out: &mut Vec<Draw>,
    ) {
        let from = out.len();
        slot_ui::draw_menu_ground(canvas, ground, out);
        // The lines under the title, from its top and from the first of them.
        const TITLE_H: f32 = 40.0;
        const LINE: f32 = 34.0;
        let room = canvas.h - MOUTH_H;
        match self.page() {
            Some(Page::Running) => self.draw_running(canvas, out),
            Some(Page::Said) => {
                let under = self.faces.words.len().saturating_sub(1) as f32;
                let top = ((room - TITLE_H - LINE * under) / 2.0).round();
                self.draw_words(0, canvas, top, out);
                for at in 1..self.faces.words.len() {
                    self.draw_words(at, canvas, top + 46.0 + LINE * (at - 1) as f32, out);
                }
            }
            Some(Page::List | Page::Repair) => {
                let Some((count, selected)) = self.place().filter(|p| p.0 == self.faces.count)
                else {
                    return;
                };
                out.truncate(from);
                NetworkList {
                    lines: &self.faces.lines,
                    icons: None,
                    selected,
                    message: None,
                    pointer,
                    ground,
                    canvas,
                }
                .draw_part(self.faces.first, count, out);
                // Between the battery and the clock, on their line.
                self.draw_words(0, canvas, 6.0, out);
            }
            Some(Page::Detail) => {
                let Some(notice) = self.faces.notice else {
                    return;
                };
                // The launch's own notice, its time held still: only B puts it away.
                let mut hud = Hud::new();
                hud.set_notice_face(notice);
                hud.notify(0);
                hud.draw(canvas, 0, out);
            }
            None => {}
        }
    }

    fn draw_words(&self, at: usize, canvas: Canvas, y: f32, out: &mut Vec<Draw>) {
        if let Some(&(tex, w, h)) = self.faces.words.get(at) {
            let (w, h) = (w as f32, h as f32);
            out.push(Draw::Tex {
                x: canvas.centred(w).floor(),
                y,
                w,
                h,
                tex,
                alpha: 1.0,
            });
        }
    }

    /// The bar of the pictures being fetched, with the games done under it.
    fn draw_running(&self, canvas: Canvas, out: &mut Vec<Draw>) {
        const BAR_W: f32 = 420.0;
        const BAR_H: f32 = 14.0;
        const LINE_H: f32 = 40.0;
        const GAP: f32 = 18.0;
        let Some(State::Running(run)) = &self.state else {
            return;
        };
        let room = canvas.h - MOUTH_H;
        let top = ((room - (2.0 * LINE_H + BAR_H + 2.0 * GAP)) / 2.0).floor();
        let (x, y) = (canvas.centred(BAR_W).floor(), top + LINE_H + GAP);
        self.draw_words(0, canvas, top, out);
        let mut bar = |w: f32, alpha: f32| {
            out.push(Draw::Rect {
                x,
                y,
                w,
                h: BAR_H,
                colour: [1.0, 1.0, 1.0, alpha],
            });
        };
        bar(BAR_W, 0.2);
        let (done, total) = run.shown;
        if done > 0 {
            bar(
                (BAR_W * done.min(total) as f32 / total.max(1) as f32).round(),
                1.0,
            );
        }
        self.draw_words(1, canvas, y + BAR_H + GAP, out);
    }
}
