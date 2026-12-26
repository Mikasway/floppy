//! The list of a game's notes, open over its in-game menu or from the shelf's: a row to add one,
//! then the notes, the latest first. The keyboard writes them. What a note says never goes in the log:
//! it may be a password.

use std::io::Result;
use std::path::PathBuf;

use slot_input::{Action, Btn, Millis};
use slot_store::{add_note, change_note, read_notes};
use slot_ui::{Keyboard, Layout, NetFace, NetLine};

pub const ADD: &str = "Add a Note";
pub const TITLE: &str = "Note";
pub const HINT: &str = "START keeps the note";
pub const NOT_SAVED: &str = "Note not saved";
/// The most letters the keyboard writes in a note.
pub const LETTERS: usize = 80;
/// How far L1 and R1 jump in a long list.
const PAGE: usize = 6;

/// The rows [`crate::notes_faces`] drew: those on screen, the first of them being `first`.
#[derive(Default)]
pub struct Rows {
    pub first: usize,
    pub lines: Vec<NetLine>,
}

pub struct Notes {
    path: PathBuf,
    notes: Vec<String>,
    /// 0 is the row that adds one.
    selected: usize,
    focused_since: Millis,
    pub rows: Rows,
}

/// What a press asks of the app.
pub enum Asked {
    Nothing,
    Type(Keyboard),
    /// A row the keyboard cannot take.
    Refuse,
    Close,
}

impl Notes {
    pub fn open(path: PathBuf, now: Millis) -> Result<Notes> {
        let notes = read_notes(&path)?;
        Ok(Notes {
            path,
            notes,
            selected: 0,
            focused_since: now,
            rows: Rows::default(),
        })
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn count(&self) -> usize {
        self.notes.len() + 1
    }

    /// The note picked, none on the row that adds one.
    fn picked(&self) -> Option<(usize, &str)> {
        let at = self.selected.checked_sub(1)?;
        self.notes.get(at).map(|note| (at, note.as_str()))
    }

    /// Whether A opens the picked row. A longer line, from a computer, would not fit the keyboard:
    /// it is only read here.
    pub fn opens(&self) -> bool {
        self.picked()
            .is_none_or(|(_, note)| note.chars().count() <= LETTERS)
    }

    pub fn input(&mut self, action: Action, now: Millis) -> Asked {
        let (at, count) = (self.selected, self.count());
        let to = match action {
            Action::GbaDown(Btn::Up) => (at + count - 1) % count,
            Action::GbaDown(Btn::Down) => (at + 1) % count,
            Action::GbaDown(Btn::L1) => at.saturating_sub(PAGE),
            Action::GbaDown(Btn::R1) => (at + PAGE).min(count - 1),
            Action::GbaDown(Btn::B) => return Asked::Close,
            Action::GbaDown(Btn::A) if !self.opens() => return Asked::Refuse,
            Action::GbaDown(Btn::A) => {
                let text = self.picked().map_or("", |(_, note)| note);
                let kb = Keyboard::new(Layout::General, TITLE, Some(HINT), text);
                return Asked::Type(kb.limited(LETTERS));
            }
            _ => return Asked::Nothing,
        };
        self.pick(to, now);
        Asked::Nothing
    }

    fn pick(&mut self, to: usize, now: Millis) {
        if to != self.selected {
            self.selected = to;
            self.focused_since = now;
        }
    }

    /// START at the keyboard: the note is added, changed, or taken away when nothing is left.
    pub fn keep(&mut self, typed: &str, now: Millis) -> Result<()> {
        match self.picked() {
            Some((at, old)) => change_note(&self.path, at, old, typed)?,
            None => add_note(&self.path, typed)?,
        }
        let before = self.notes.len();
        // The note is on the card: a list that cannot be read again is no reason to say it is not.
        self.notes = read_notes(&self.path).unwrap_or_default();
        let to = match self.selected {
            0 if self.notes.len() > before => 1,
            at => at.min(self.notes.len()),
        };
        self.pick(to, now);
        self.focused_since = now;
        Ok(())
    }

    /// The console stops with the keyboard open: what is typed is kept. Nothing typed takes no
    /// note away, only START does.
    pub fn rest(&mut self, typed: &str, now: Millis) -> Result<()> {
        match typed.trim().is_empty() {
            true => Ok(()),
            false => self.keep(typed, now),
        }
    }

    pub fn failed(&self, why: &std::io::Error) {
        eprintln!("slot: notes: {}: {why}", self.path.display());
    }

    pub fn draw(
        &self,
        canvas: slot_ui::Canvas,
        pointer: Option<NetFace>,
        ground: Option<slot_ui::MenuGround>,
        now: Millis,
        out: &mut Vec<slot_ui::Draw>,
    ) {
        let list = slot_ui::NetworkList {
            lines: &self.rows.lines,
            icons: None,
            selected: self.selected,
            message: None,
            pointer,
            ground,
            canvas,
        };
        let focused = now.saturating_sub(self.focused_since);
        list.draw_part_with_scrolling_label(self.rows.first, self.count(), focused, out);
    }
}
