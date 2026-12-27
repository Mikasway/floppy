//! The sheet of the buttons over the game's menu: the lines of [`crate::buttons_here`] in words,
//! a pair that turns one thing up and down on one row, and the pages they take.

use slot_gfx::TexId;
use slot_input::{Action, Btn, Mod};
use slot_ui::{button_sheet_faces, title_face, NetFace, SheetRow};

use crate::app::App;
use crate::buttons_here::{Does, How, Line};
use crate::search_faces::Pictures;

pub const TITLE: &str = "Buttons";

/// A row of the sheet: the lines it stands for, and what it says of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub lines: Vec<Line>,
    pub does: &'static str,
}

/// Two that go together, and what they change.
const PAIRS: [(Action, Action, &str); 5] = [
    (Action::BrightnessDown, Action::BrightnessUp, "Brightness"),
    (Action::BlueLightDown, Action::BlueLightUp, "Blue Light"),
    (Action::PalettePrev, Action::PaletteNext, "Palette"),
    (Action::ShaderPrev, Action::ShaderNext, "Shader"),
    (Action::SunlightDown, Action::SunlightUp, "Sunlight"),
];

pub fn rows(lines: &[Line], home_console: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let pair = lines.get(at + 1).and_then(|next| together(line, next).map(|does| (next, does)));
        if let Some((next, does)) = pair {
            rows.push(Row { lines: vec![*line, *next], does });
            at += 2;
            continue;
        }
        if let Some(does) = words(line.does, home_console) {
            rows.push(Row { lines: vec![*line], does });
        }
        at += 1;
    }
    rows
}

/// What the two change, when they share all but the button.
fn together(a: &Line, b: &Line) -> Option<&'static str> {
    let same = a.press.how == b.press.how && a.press.chord.modifier == b.press.chord.modifier;
    PAIRS
        .iter()
        .find(|(down, up, _)| same && a.does == Does::Action(*down) && b.does == Does::Action(*up))
        .map(|(_, _, does)| *does)
}

/// None for what the shelf alone has.
fn words(does: Does, home_console: bool) -> Option<&'static str> {
    Some(match does {
        Does::LockFastForward | Does::Action(Action::FfToggle) => "Fast Forward Lock",
        Does::Stretch => "Stretch",
        Does::ActualSize => "Actual Size",
        Does::Action(action) => match action {
            Action::SaveState => "Save",
            Action::LoadState => "Load",
            Action::Reset => "Reset Game",
            Action::RewindStart => "Rewind",
            Action::FfStart => "Fast Forward",
            Action::Screenshot => "Screenshot",
            Action::Guide => "Guide",
            Action::BrightnessDown => "Brightness Down",
            Action::BrightnessUp => "Brightness Up",
            Action::BlueLightDown => "Blue Light Down",
            Action::BlueLightUp => "Blue Light Up",
            // On a home console it changes the shape of the picture.
            Action::ColourCorrectionToggle if home_console => "Scale",
            Action::ColourCorrectionToggle => "Color Correction",
            Action::PalettePrev => "Palette Back",
            Action::PaletteNext => "Palette Next",
            Action::ShaderPrev => "Shader Back",
            Action::ShaderNext => "Shader Next",
            Action::SunlightDown => "Sunlight Down",
            Action::SunlightUp => "Sunlight Up",
            Action::RepairCard => "Repair",
            Action::QuickMenu => "Menu",
            Action::Polaroids => "States",
            Action::Eject => "Eject",
            Action::GameMenu => "Link",
            _ => return None,
        },
        _ => return None,
    })
}

/// Its picture. The two of a pair go as they stand on the console: up then down, left then right.
fn drawn(row: &Row) -> SheetRow<'static> {
    let press = row.lines[0].press;
    let mut keys: Vec<Btn> = row.lines.iter().map(|l| l.press.chord.button).collect();
    keys.sort_by_key(|b| *b as u8);
    SheetRow {
        first: press.chord.modifier.map(|m| match m {
            Mod::Select => "SELECT",
            Mod::Menu => "MENU",
            Mod::Button(b) => name(b),
        }),
        keys: keys.into_iter().map(name).collect(),
        how: match press.how {
            How::Tap => None,
            How::Hold => Some("Held"),
            How::Twice => Some("Twice"),
        },
        does: row.does,
    }
}

fn name(button: Btn) -> &'static str {
    match button {
        Btn::Up => "UP",
        Btn::Down => "DOWN",
        Btn::Left => "LEFT",
        Btn::Right => "RIGHT",
        Btn::A => "A",
        Btn::B => "B",
        Btn::X => "X",
        Btn::Y => "Y",
        Btn::L1 => "L1",
        Btn::R1 => "R1",
        Btn::L2 => "L2",
        Btn::R2 => "R2",
        Btn::Start => "START",
        Btn::Select => "SELECT",
        Btn::Menu => "MENU",
        Btn::VolUp | Btn::VolDown | Btn::Power | Btn::Lid => unreachable!("nothing is set to them"),
    }
}

#[derive(Copy, Clone)]
pub struct SheetFaces {
    pub title: TexId,
    pub page: NetFace,
}

#[derive(Default)]
pub struct SheetSync {
    shown: Option<(Vec<Row>, (u32, u32), usize)>,
    pool: [Option<TexId>; 2],
}

impl SheetSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let Some(page) = app.button_sheet() else {
            self.shown = None;
            return;
        };
        let canvas = app.canvas();
        let now = (app.button_rows(), (canvas.w as u32, canvas.h as u32), page);
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        let drawn: Vec<_> = now.0.iter().map(drawn).collect();
        let pages = button_sheet_faces(&drawn, canvas);
        let word = slot_ui::i18n::tr(TITLE);
        let title = match pages.len() {
            0 | 1 => word.into_owned(),
            n => format!("{word} {}/{n}", page + 1),
        };
        let mut put = |at: usize, face: &slot_ui::UndoFace| {
            let id = pictures.put(self.pool[at], face);
            self.pool[at] = Some(id);
            (id, face.w, face.h)
        };
        if let Some(face) = pages.get(page) {
            let (title, ..) = put(0, &title_face(&title));
            app.set_button_sheet_faces(SheetFaces { title, page: put(1, face) });
        }
        self.shown = Some(now);
    }
}
