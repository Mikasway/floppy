//! The faces of the check of the games: its words, and the rows of its list that are on screen.

use std::collections::HashMap;

use slot_gfx::TexId;
use slot_ui::i18n::{lang, Lang};
use slot_ui::{
    footer_ink, launch_notice_face, menu_detail_face, menu_face, net_window, prompt_legends,
    result_room, result_row_face, LabelCuts, LaunchNotice, NetFace, NetLine, UndoFace,
};

use crate::app::App;
use crate::check_games::{Faces, Page};
use crate::search::Row;
use crate::search_faces::{reuse, turnover, Pictures};

/// All that is on the page: its faces are made again when it changes.
#[derive(PartialEq)]
struct Shown {
    pixel: bool,
    lang: Lang,
    width: u32,
    page: Page,
    words: Vec<String>,
    rows: Vec<Row>,
    first: usize,
    count: usize,
    notice: Option<LaunchNotice>,
}

impl Shown {
    /// Whether the faces made for `other` still say the same words the same way.
    fn alike(&self, other: &Shown) -> bool {
        (self.pixel, self.lang, self.width) == (other.pixel, other.lang, other.width)
    }
}

#[derive(Default)]
pub struct CheckSync {
    rows: HashMap<Row, [NetFace; 2]>,
    words: Vec<NetFace>,
    notice: Option<TexId>,
    legends: Option<[[(TexId, u32); 2]; 2]>,
    spare: Vec<TexId>,
    shown: Option<Shown>,
}

impl CheckSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let check = app.check_games();
        let Some(page) = check.page() else {
            if self.shown.take().is_some() {
                self.release_rows();
                app.set_check_faces(Faces::default());
            }
            return;
        };
        let canvas = app.canvas();
        let (count, selected) = check
            .place()
            .filter(|_| page == Page::List)
            .unwrap_or((0, 0));
        let (first, len) = net_window(canvas, count, selected);
        let now = Shown {
            pixel: slot_ui::text::pixel(),
            lang: lang(),
            width: canvas.w as u32,
            page,
            words: check.words(),
            rows: check.rows(first, len),
            first,
            count,
            notice: check.notice(),
        };
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        let legend_words = check.legend_words();
        let before = self.shown.take();
        let alike = before.as_ref().is_some_and(|b| b.alike(&now));
        if !alike {
            self.release_rows();
        }
        if !alike || before.as_ref().is_none_or(|b| b.page != now.page) {
            let old = self.legends.take().into_iter().flatten().flatten();
            self.spare.extend(old.map(|l| l.0));
            let [no, yes] = legend_words;
            self.legends = Some([false, true].map(|light| {
                prompt_legends(footer_ink(light), no, yes).map(|face| {
                    let (id, w, _) = reuse(pictures, &mut self.spare, &face);
                    (id, w)
                })
            }));
        }
        if !alike
            || before
                .as_ref()
                .is_none_or(|b| (b.page, &b.words) != (page, &now.words))
        {
            self.spare.extend(self.words.drain(..).map(|w| w.0));
            for (at, line) in now.words.iter().enumerate() {
                let face = match (page, at) {
                    (Page::Running | Page::Said, 0) => menu_face(line),
                    _ => menu_detail_face(line),
                };
                self.words.push(reuse(pictures, &mut self.spare, &face));
            }
        }
        // A page without rows keeps the list's: B comes back to them.
        if page == Page::List {
            let (gone, fresh) = turnover(self.rows.keys(), &now.rows);
            for row in &gone {
                let pair = self.rows.remove(row);
                self.spare.extend(pair.into_iter().flatten().map(|f| f.0));
            }
            let room = result_room(canvas);
            for row in fresh {
                let pair = [false, true].map(|lit| {
                    let face = result_row_face(&row.title, &row.place, room, lit);
                    reuse(pictures, &mut self.spare, &face)
                });
                self.rows.insert(row.clone(), pair);
            }
        }
        if let Some(notice) = &now.notice {
            let face = launch_notice_face(notice);
            let face = UndoFace {
                rgba: face.rgba,
                w: face.w,
                h: face.h,
            };
            self.notice = Some(pictures.put(self.notice, &face));
        }
        let line = |row: &Row| NetLine {
            label: self.rows[row],
            cuts: LabelCuts::default(),
            value: None,
            lock: false,
            bars: None,
        };
        app.set_check_faces(Faces {
            words: self.words.clone(),
            lines: now.rows.iter().map(line).collect(),
            first,
            count,
            notice: self.notice.filter(|_| now.notice.is_some()),
            legends: self.legends,
        });
        self.shown = Some(now);
    }

    fn release_rows(&mut self) {
        self.spare
            .extend(self.rows.drain().flat_map(|(_, pair)| pair.map(|f| f.0)));
    }
}
