//! The faces of RetroAchievements: the shelf's trophy plate, the unlock popup and the sheet.
//! A sheet can list two hundred achievements: only the rows on screen get their badge and
//! words drawn, the others stand in with the first row's until scrolled to.

use std::collections::HashMap;
use std::path::Path;

use slot_gfx::{Compositor, TexId};
use slot_ui::{
    achievement_badge_face, net_window, quick_description_face, quick_list_label_cuts,
    quick_list_label_face, quick_value_face, sheet_header_face, sheet_mark_face, trophy_badge_face, trophy_plate_face, unlock_popup_face,
    SheetLine, TrophyLook, UndoFace, BADGE_PX, POPUP_BADGE_PX,
};

use crate::achievements::{Face, Plate, Popup};
use crate::app::App;

/// Characters on a line of the sheet's description.
const DESCRIPTION_CHARS: usize = 52;

#[derive(Default)]
pub struct AchievementSync {
    /// Each with the bar it was drawn for, light or not.
    plate: Option<((Plate, bool), Face)>,
    popup: Option<((u64, bool), Face)>,
    sheet: Option<SheetSync>,
    spare: Vec<TexId>,
}

struct SheetSync {
    rows: HashMap<usize, SheetLine>,
    header: Face,
    marks: [Face; 2],
    description: Option<(usize, Face)>,
    shown: Option<(usize, usize)>,
}

impl SheetSync {
    fn textures(self) -> impl Iterator<Item = TexId> {
        let rows = self.rows.into_values().flat_map(line_textures);
        let rest = [self.header.0, self.marks[0].0, self.marks[1].0];
        rows.chain(rest).chain(self.description.map(|(_, f)| f.0))
    }
}

fn line_textures(line: SheetLine) -> impl Iterator<Item = TexId> {
    let words = [
        line.title[0].0,
        line.title[1].0,
        line.points[0].0,
        line.points[1].0,
    ];
    line.badge.map(|b| b.0).into_iter().chain(words)
}

/// Uploads `face` into a spare texture, or a new one. Every face here is pixel art or text drawn
/// at its size, so nearest filtering keeps them crisp.
fn upload(compositor: &mut Compositor, spare: &mut Vec<TexId>, face: &UndoFace) -> Face {
    let blank = [0u8; 4];
    let (w, h, rgba) = match face.w == 0 || face.h == 0 {
        true => (1, 1, &blank[..]),
        false => (face.w, face.h, &face.rgba[..]),
    };
    let id = match spare.pop() {
        Some(id) => {
            compositor.update_texture(id, w, h, rgba);
            id
        }
        None => compositor.create_texture_nearest(w, h, rgba),
    };
    (id, w, h)
}

/// The server's badge, `size` pixels square.
fn own_badge(path: Option<&Path>, locked: bool, size: u32) -> Option<UndoFace> {
    let img = path.and_then(slot_achievements::load_badge)?;
    Some(achievement_badge_face(&img.rgba, img.width, img.height, locked, size))
}

fn badge(path: Option<&Path>, locked: bool, look: TrophyLook) -> UndoFace {
    own_badge(path, locked, BADGE_PX).unwrap_or_else(|| trophy_badge_face(look))
}

fn popup_face(popup: &Popup, max_w: u32, light: bool) -> UndoFace {
    let badge = own_badge(popup.badge.as_deref(), false, POPUP_BADGE_PX);
    let words = [popup.title.as_str(), popup.detail.as_str()];
    unlock_popup_face(badge.as_ref(), words, popup.points.as_deref(), max_w, light)
}

/// A description in up to two lines of about `width` characters, cut short with an ellipsis.
fn description_lines(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let full = lines.len() == 2;
        let line = lines.last_mut().expect("a line");
        let fits = line.is_empty() || line.chars().count() + 1 + word.chars().count() <= width;
        if fits {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        } else if full {
            line.push_str("...");
            return lines;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

impl AchievementSync {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        self.sync_plate(app, compositor);
        self.sync_popup(app, compositor);
        self.sync_sheet(app, compositor);
    }

    fn sync_plate(&mut self, app: &mut App, compositor: &mut Compositor) {
        let light = app.light();
        let Some(plate) = app.achievements().plate() else {
            return;
        };
        if self
            .plate
            .as_ref()
            .is_some_and(|(shown, _)| *shown == (plate, light))
        {
            return;
        }
        if let Some((_, face)) = self.plate.take() {
            self.spare.push(face.0);
        }
        let face = trophy_plate_face(plate.unlocked, plate.total, plate.sparkle, light);
        let face = upload(compositor, &mut self.spare, &face);
        self.plate = Some(((plate, light), face));
        app.achievements_mut().set_plate_face(Some(face));
    }

    fn sync_popup(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(popup) = app.achievements().popup().cloned() else {
            return;
        };
        let key = (popup.id, app.light());
        if self.popup.as_ref().is_some_and(|(shown, _)| *shown == key) {
            return;
        }
        if let Some((_, face)) = self.popup.take() {
            self.spare.push(face.0);
        }
        let max_w = (app.canvas().w as u32).saturating_sub(40);
        let face = upload(compositor, &mut self.spare, &popup_face(&popup, max_w, key.1));
        self.popup = Some((key, face));
        app.achievements_mut().set_popup_face(Some(face));
    }

    fn sync_sheet(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(view) = app.achievements().sheet() else {
            if let Some(old) = self.sheet.take() {
                self.spare.extend(old.textures());
                app.achievements_mut().sheet_faces = Default::default();
            }
            return;
        };
        if view.sheet.items.is_empty() {
            return;
        }
        let items = view.sheet.items.clone();
        let selected = view.selected.min(items.len() - 1);
        let progress = view.sheet.progress();
        let spare = &mut self.spare;
        let sheet = self.sheet.get_or_insert_with(|| {
            let word = slot_ui::i18n::tr("Achievements").to_uppercase();
            let header = sheet_header_face(&word, progress.unlocked, progress.total);
            SheetSync {
                rows: HashMap::new(),
                header: upload(compositor, spare, &header),
                marks: [false, true].map(|on| upload(compositor, spare, &sheet_mark_face(on))),
                description: None,
                shown: None,
            }
        });
        let (start, len) = net_window(app.canvas(), items.len(), selected);
        if sheet.shown == Some((start, selected)) {
            return;
        }
        let window = start..start + len;
        let stale: Vec<usize> = sheet
            .rows
            .keys()
            .copied()
            .filter(|at| !window.contains(at))
            .collect();
        for at in stale {
            if let Some(line) = sheet.rows.remove(&at) {
                spare.extend(line_textures(line));
            }
        }
        for at in window {
            if sheet.rows.contains_key(&at) {
                continue;
            }
            let item = &items[at];
            let look = if item.unlocked {
                TrophyLook::Gold
            } else {
                TrophyLook::Outline
            };
            let face = badge(item.badge.as_deref(), !item.unlocked, look);
            let badge = Some(upload(compositor, spare, &face));
            let title = [false, true]
                .map(|lit| upload(compositor, spare, &quick_list_label_face(&item.title, lit)));
            let points = item.points.to_string();
            let points =
                [false, true].map(|lit| upload(compositor, spare, &quick_value_face(&points, lit)));
            sheet.rows.insert(
                at,
                SheetLine {
                    badge,
                    title,
                    cuts: quick_list_label_cuts(&item.title),
                    points,
                    unlocked: item.unlocked,
                },
            );
        }
        if sheet
            .description
            .as_ref()
            .is_none_or(|(row, _)| *row != selected)
        {
            if let Some((_, face)) = sheet.description.take() {
                spare.push(face.0);
            }
            let lines = description_lines(&items[selected].description, DESCRIPTION_CHARS);
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let face = quick_description_face(&lines);
            sheet.description = (face.w > 0).then(|| (selected, upload(compositor, spare, &face)));
        }
        let stand_in = &sheet.rows[&start];
        let lines = (0..items.len())
            .map(|at| sheet.rows.get(&at).unwrap_or(stand_in).clone())
            .collect();
        sheet.shown = Some((start, selected));
        let faces = &mut app.achievements_mut().sheet_faces;
        faces.header = Some(sheet.header);
        faces.marks = Some(sheet.marks);
        faces.lines = lines;
        faces.description = sheet.description.map(|(_, face)| face);
    }
}

#[cfg(test)]
mod tests {
    use super::description_lines;

    #[test]
    fn a_description_wraps_to_two_lines_at_most() {
        assert_eq!(
            description_lines("Beat the first boss", 52),
            ["Beat the first boss"]
        );
        assert_eq!(description_lines("one two three", 7), ["one two", "three"]);
        let lines = description_lines(&"word ".repeat(40), 20);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with("..."));
    }
}
