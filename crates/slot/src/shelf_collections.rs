//! The player's collections on the shelf: their list, the keyboard that names one, and what the
//! card keeps of them (`slot_store::collections`).

use slot_store::{make_collection, put_in_collection, read_collections, NotMade, COLLECTIONS_MAX, COLLECTION_LETTERS};

use super::*;
use crate::auto_collections::AutoListFaces;
use crate::collection_list::{Asked, CollectionList, TickRow, HINT, NEW};

const FULL: &str = "64 collections at most";

impl App {
    /// The open list to tick: the player's collections, or Auto Collections.
    pub fn tick_list_view(&self) -> Option<(Vec<TickRow>, usize)> {
        if let Some(list) = &self.collection_list {
            let game = Recent { platform: list.platform, stem: list.stem.clone() };
            let made = self.collections.iter().map(|c| TickRow {
                label: c.name.clone(),
                count: Some(self.auto.on_card(&c.games)),
                on: Some(c.games.contains(&game)),
            });
            let new = TickRow { label: slot_ui::i18n::tr(NEW).into_owned(), count: None, on: None };
            return Some((made.chain([new]).collect(), list.at(self.collections.len())));
        }
        let (rows, at) = self.auto_list_view()?;
        let row = |r: crate::auto_collections::ListRow| TickRow {
            label: r.label.into(),
            count: Some(r.count),
            on: Some(r.on),
        };
        Some((rows.into_iter().map(row).collect(), at))
    }

    pub fn set_tick_list_faces(&mut self, faces: AutoListFaces) {
        match self.collection_list {
            Some(_) => self.collection_faces = faces,
            None => {
                self.collection_faces = AutoListFaces::default();
                self.auto.set_faces(faces);
            }
        }
    }

    pub(super) fn open_collections(&mut self) {
        if let Some(cart) = self.shelf().carts.get(self.shelf().index) {
            self.collection_list = Some(CollectionList::open(cart.platform, cart.stem.clone()));
            self.phase = Phase::QuickMenu { row: QuickRow::Finished };
        }
    }

    pub(super) fn collections_input(&mut self, action: Action) {
        let made = self.collections.len();
        let Some(list) = &mut self.collection_list else {
            return;
        };
        match list.input(action, made) {
            Asked::Nothing => {}
            Asked::Turn(at) => self.turn_collection(at),
            Asked::Make if made >= COLLECTIONS_MAX => self.refuse(),
            Asked::Make => {
                let kb = slot_ui::Keyboard::new(slot_ui::Layout::General, NEW, Some(HINT), "");
                self.keyboard = Some((kb.limited(COLLECTION_LETTERS), KeyboardFor::Collection));
            }
            Asked::Close => {
                self.collection_list = None;
                self.phase = Phase::Shelf;
            }
        }
    }

    /// Puts the game in this collection, or takes it out. The card refusing, nothing changes.
    fn turn_collection(&mut self, at: usize) {
        let (Some(list), Some(had), Some(root)) = (&self.collection_list, self.collections.get(at), &self.root) else {
            return;
        };
        let inside = had.games.iter().any(|g| g.platform == list.platform && g.stem == list.stem);
        let put = (self.held_saves.card_in())
            .and_then(|()| put_in_collection(root, &had.name, list.platform, &list.stem, !inside));
        // Past its bound, the file is at fault and not the card.
        if !matches!(&put, Err(e) if e.kind() == std::io::ErrorKind::InvalidData) {
            self.card_writes.wrote("collections", &put);
        }
        match put {
            Ok(now) => {
                self.collections[at] = now;
                self.install_auto();
            }
            Err(e) => {
                eprintln!("slot: collections: {e}");
                self.hud.toast(Toast::CardUnwritable, self.now());
            }
        }
    }

    /// START on a name. One that cannot be stays at the keyboard, which says why.
    pub(super) fn collection_typed(&mut self, text: &str) {
        let (Some(list), Some(root)) = (&self.collection_list, &self.root) else {
            self.keyboard = None;
            return;
        };
        let name = text.trim();
        let made = (self.held_saves.card_in().map_err(NotMade::Card))
            .and_then(|()| make_collection(root, name, list.platform, &list.stem));
        let why = match made {
            Ok(()) => {
                self.card_writes.wrote("collections", &std::io::Result::Ok(()));
                self.collections = read_collections(root);
                let at = self.collections.iter().position(|c| c.name == name);
                if let (Some(list), Some(at)) = (&mut self.collection_list, at) {
                    list.pick(at);
                }
                self.keyboard = None;
                return self.install_auto();
            }
            Err(NotMade::Name) => "Name not allowed",
            Err(NotMade::Taken) => "Name already taken",
            Err(NotMade::Full) => FULL,
            Err(NotMade::Card(e)) => {
                eprintln!("slot: collections: {e}");
                self.card_writes.wrote("collections", &std::io::Result::<()>::Err(e));
                "Collection not saved"
            }
        };
        if let Some((kb, _)) = &mut self.keyboard {
            kb.refuse_for_now(why);
        }
    }

    /// The list goes with its place over the shelf, whatever took it away.
    pub(super) fn collections_tick(&mut self) {
        let over = matches!(self.phase, Phase::QuickMenu { row: QuickRow::Finished });
        if self.collection_list.is_some() && !over {
            self.collection_list = None;
            if matches!(self.keyboard, Some((_, KeyboardFor::Collection))) {
                self.keyboard = None;
            }
        }
    }

    pub(super) fn draw_collections(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let faces = &self.collection_faces;
        let (Some(list), Some(boxes)) = (&self.collection_list, faces.boxes) else {
            return slot_ui::draw_menu_ground(self.canvas(), ground, out);
        };
        let selected = list.at(self.collections.len());
        if selected >= faces.lines.len() {
            return slot_ui::draw_menu_ground(self.canvas(), ground, out);
        }
        slot_ui::CheckList {
            lines: &faces.lines,
            boxes,
            selected,
            pointer: self.quick_menu_faces.as_ref().map(|q| q.name_pointer),
            ground,
            canvas: self.canvas(),
        }
        .draw(out);
    }

    pub(super) fn draw_collection_legends(&self, back: (TexId, u32), y: f32, out: &mut Vec<Draw>) {
        self.draw_side_legend(back, false, y, out);
        let light = self.light() as usize;
        let on_new = self.collection_list.as_ref().is_some_and(|l| l.at(self.collections.len()) == self.collections.len());
        let act = match on_new {
            true => self.collection_faces.create.map(|c| c[light]),
            false => self.collection_faces.legends.map(|l| l[light][1]),
        };
        if let Some(act) = act {
            self.draw_side_legend(act, true, y, out);
        }
    }
}
