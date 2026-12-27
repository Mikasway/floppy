//! The short list that gives a game its status, open over the shelf (X held) or over the in-game
//! menu (Game Status). The box ticked is the status the game has.

use slot_input::{Action, Btn};
use slot_store::{GameStatus, Platform};
use slot_ui::{Canvas, CheckLine, CheckList, Draw, MenuGround, NetFace, QuickMenuFaces, QuickValue, Toast};

/// What a game can be marked as. Finished is a list of its own on the card.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    Status(GameStatus),
    Finished,
}

impl Mark {
    pub const ALL: [Mark; 5] = [
        Mark::None,
        Mark::Status(GameStatus::ToTry),
        Mark::Status(GameStatus::Playing),
        Mark::Status(GameStatus::OnHold),
        Mark::Finished,
    ];

    /// The line of `Config/status.txt`, none for what that file does not say.
    pub fn status(self) -> Option<GameStatus> {
        match self {
            Mark::Status(status) => Some(status),
            Mark::None | Mark::Finished => None,
        }
    }

    pub fn value(self) -> QuickValue {
        match self {
            Mark::None => QuickValue::NoStatus,
            Mark::Status(GameStatus::ToTry) => QuickValue::ToTry,
            Mark::Status(GameStatus::Playing) => QuickValue::Playing,
            Mark::Status(GameStatus::OnHold) => QuickValue::OnHold,
            Mark::Finished => QuickValue::Finished,
        }
    }

    /// Said on the shelf once the game is marked.
    pub fn toast(self) -> Toast {
        match self {
            Mark::None => Toast::NoStatus,
            Mark::Status(GameStatus::ToTry) => Toast::ToTry,
            Mark::Status(GameStatus::Playing) => Toast::Playing,
            Mark::Status(GameStatus::OnHold) => Toast::OnHold,
            Mark::Finished => Toast::Finished,
        }
    }
}

pub struct StatusList {
    pub platform: Platform,
    pub stem: String,
    has: Mark,
    at: usize,
}

/// What a press asks of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    Give(Mark),
    Close,
}

impl StatusList {
    /// On the status the game has; on Finished when it has none, the one marked most.
    pub fn open(platform: Platform, stem: String, has: Mark) -> StatusList {
        let on = if has == Mark::None { Mark::Finished } else { has };
        let at = Mark::ALL.iter().position(|m| *m == on).unwrap_or(0);
        StatusList { platform, stem, has, at }
    }

    pub fn has(&self) -> Mark {
        self.has
    }

    pub fn picked(&self) -> Mark {
        Mark::ALL[self.at]
    }

    pub fn input(&mut self, action: Action) -> Asked {
        let count = Mark::ALL.len();
        self.at = match action {
            Action::GbaDown(Btn::Up) => (self.at + count - 1) % count,
            Action::GbaDown(Btn::Down) => (self.at + 1) % count,
            Action::GbaDown(Btn::A) => return Asked::Give(self.picked()),
            Action::GbaDown(Btn::B) => return Asked::Close,
            _ => return Asked::Nothing,
        };
        Asked::Nothing
    }

    /// `boxes`: off then on, each dim then lit.
    pub fn draw(
        &self,
        canvas: Canvas,
        faces: Option<&QuickMenuFaces>,
        boxes: Option<[[NetFace; 2]; 2]>,
        ground: Option<MenuGround>,
        out: &mut Vec<Draw>,
    ) {
        let (Some(faces), Some(boxes)) = (faces, boxes) else {
            return slot_ui::draw_menu_ground(canvas, ground, out);
        };
        let line = |mark: Mark| {
            Some(CheckLine {
                label: *faces.values.get(mark.value().index())?,
                cuts: Default::default(),
                count: None,
                on: Some(mark == self.has),
            })
        };
        let lines: Vec<CheckLine> = Mark::ALL.into_iter().filter_map(line).collect();
        CheckList { lines: &lines, boxes, selected: self.at, pointer: Some(faces.name_pointer), ground, canvas }
            .draw(out);
    }
}
