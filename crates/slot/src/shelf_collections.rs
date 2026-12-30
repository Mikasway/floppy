//! The player's collections on the shelf: their list, the keyboard that names one, and what the
//! card keeps of them (`slot_store::collections`).

use slot_store::{
    make_collection, make_empty_collection, put_in_collection, read_collections, rename_collection, Collection, NotMade, COLLECTIONS_MAX,
    set_collection_cover, COLLECTION_LETTERS, KID_SHELF_ALL,
};

use super::*;
use crate::collection_shelves::TickListFaces;
use crate::collection_list::{Asked, CollectionList, TickRow, ACTS, HINT, NEW, RENAME, RENAME_HINT};

pub(super) const FULL: &str = "64 collections at most";
impl App {
    /// The open list to tick: the player's collections, or the games for the child.
    pub fn tick_list_view(&self) -> Option<(Vec<TickRow>, usize)> {
        if self.kid_games.is_some() {
            return self.kid_games_view();
        }
        let list = self.collection_list.as_ref()?;
        let named = |label| TickRow { label: slot_ui::i18n::tr(label).into_owned(), count: None, on: None };
        let at = list.at(self.collections.len());
        if list.picking_cover() {
            let files = self.collection_cover_files();
            let selected = list.cover_at(files.len()).unwrap_or_default();
            let cover = self.collections.iter().find(|c| Some(c.name.as_str()) == list.about())
                .and_then(|c| c.cover.as_deref());
            let mut automatic = named("Automatic");
            automatic.on = Some(cover.is_none());
            let rows = files.into_iter().map(|label| {
                let on = cover.is_some_and(|cover| cover.eq_ignore_ascii_case(&label));
                TickRow { label, count: None, on: Some(on) }
            });
            return Some((std::iter::once(automatic).chain(rows).collect(), selected));
        }
        if list.about().is_some() {
            return Some((ACTS.map(named).into(), at));
        }
        let made = self.collections.iter().map(|c| TickRow {
            label: c.name.clone(),
            count: Some(self.collection_shelves.on_card(&c.games)),
            on: Some(list.game.as_ref().is_some_and(|game| c.games.contains(game))),
        });
        Some((made.chain([named(NEW)]).collect(), at))
    }

    pub fn set_tick_list_faces(&mut self, faces: TickListFaces) {
        self.collection_faces = faces;
    }

    pub(super) fn open_collections(&mut self) {
        if let Some(game) = self.selected_game() {
            self.collection_list = Some(CollectionList::open(game));
            self.phase = Phase::QuickMenu { row: QuickRow::Finished };
        }
    }

    pub(super) fn collections_input(&mut self, action: Action) {
        let made = self.collections.len();
        let files = if self.collection_list.as_ref().is_some_and(CollectionList::picking_cover) {
            self.collection_cover_files()
        } else {
            Vec::new()
        };
        let Some(list) = &mut self.collection_list else {
            return;
        };
        match list.input(action, made, files.len()) {
            Asked::Nothing => {}
            Asked::Turn(at) => self.turn_collection(at),
            Asked::About(at) => {
                if let Some(c) = self.collections.get(at) {
                    list.open_about(c.name.clone());
                }
            }
            Asked::Rename(name) => {
                let kb = slot_ui::Keyboard::new(slot_ui::Layout::General, RENAME, Some(RENAME_HINT), &name);
                self.keyboard = Some((kb.limited(COLLECTION_LETTERS), KeyboardFor::Collection));
            }
            Asked::Delete(name) => self.delete_collection(&name),
            Asked::OpenCover(name) => {
                let at = self.collections.iter().find(|c| c.name == name).and_then(|c| c.cover.as_deref())
                    .and_then(|cover| self.collection_cover_files().iter().position(|file| file.eq_ignore_ascii_case(cover)))
                    .map_or(0, |i| i + 1);
                if let Some(list) = &mut self.collection_list {
                    list.set_cover_picker(Some(at));
                }
            }
            Asked::SetCover(name, at) => {
                let Some(root) = &self.root else { return; };
                let cover = at.checked_sub(1).and_then(|i| files.get(i)).map(String::as_str);
                let written = self.held_saves.card_in().and_then(|()| set_collection_cover(root, &name, cover));
                if self.collection_written(written) {
                    if let Some(list) = &mut self.collection_list {
                        list.set_cover_picker(None);
                    }
                }
            }
            Asked::Make if made >= COLLECTIONS_MAX => self.refuse(),
            Asked::Make => self.ask_collection_name(NEW),
            Asked::Close => {
                self.collection_list = None;
                self.phase = Phase::Shelf;
            }
        }
        self.close_wall_page();
    }

    pub(super) fn ask_collection_name(&mut self, title: &'static str) {
        let kb = slot_ui::Keyboard::new(slot_ui::Layout::General, title, Some(HINT), "");
        self.keyboard = Some((kb.limited(COLLECTION_LETTERS), KeyboardFor::Collection));
    }

    /// Puts the game in this collection, or takes it out. The card refusing, nothing changes.
    fn turn_collection(&mut self, at: usize) {
        let (Some(list), Some(had), Some(root)) = (&self.collection_list, self.collections.get(at), &self.root) else {
            return;
        };
        let Some(game) = &list.game else {
            return;
        };
        let inside = had.games.contains(game);
        let put = (self.held_saves.card_in())
            .and_then(|()| put_in_collection(root, &had.name, game.platform, &game.stem, !inside));
        if self.collection_written(put) {
            self.install_collections();
        }
    }

    /// A collection as the card has it now, or why it was refused: whether it was taken.
    pub(super) fn collection_written(&mut self, put: std::io::Result<Collection>) -> bool {
        // Past its bound, the file is at fault and not the card.
        if !matches!(&put, Err(e) if e.kind() == std::io::ErrorKind::InvalidData) {
            self.card_writes.wrote("collections", &put);
        }
        match put {
            Ok(now) => {
                if let Some(had) = self.collections.iter_mut().find(|c| c.name == now.name) {
                    *had = now;
                }
                true
            }
            Err(e) => {
                eprintln!("slot: collections: {e}");
                self.hud.toast(Toast::CardUnwritable, self.now());
                false
            }
        }
    }

    /// Its file goes to the backups; its games stay. The card refusing, nothing changes.
    fn delete_collection(&mut self, name: &str) {
        let Some(root) = &self.root else {
            return;
        };
        let keep = |path: &str| crate::save_backup::keep_and_check(root, crate::save_backup::COLLECTIONS, path);
        let gone = (self.held_saves.card_in()).and_then(|()| slot_store::delete_collection(root, name, keep));
        self.card_writes.wrote("collections", &gone);
        if let Some(list) = &mut self.collection_list {
            list.pick(0);
        }
        if let Err(e) = gone {
            eprintln!("slot: collections: {e}");
            return self.hud.toast(Toast::CardUnwritable, self.now());
        }
        self.collections = read_collections(root);
        self.collection_named(name, None);
        self.install_collections();
        self.note_shelf();
    }

    /// What was kept under the name of a collection goes to its new one, or away with it.
    fn collection_named(&mut self, name: &str, to: Option<&str>) {
        self.follow_collection(name, to);
        self.persist();
    }

    /// What the page renamed or deleted, once it is closed.
    pub(super) fn follow_page_collections(&mut self) {
        let Some(root) = self.root.clone().filter(|_| self.server.is_none()) else {
            return;
        };
        let named = crate::server::collections_named(&root);
        if named.is_empty() {
            return;
        }
        for (name, to) in named {
            self.follow_collection(&name, to.as_deref());
        }
        self.collections = read_collections(&root);
    }

    fn follow_collection(&mut self, name: &str, to: Option<&str>) {
        if to == Some(name) {
            return;
        }
        let (old, new) = (collection_key(name), to.map(collection_key));
        for key in [&mut self.state.shelf, &mut self.state.collection] {
            if key.as_ref() == Some(&old) {
                *key = new.clone();
            }
        }
        let view = self.state.shelf_views.get(&old);
        self.state.shelf_views.set(&old, slot_store::ShelfView::default());
        if let Some(new) = &new {
            self.state.shelf_views.set(new, view);
        }
        if self.state.kid_shelf == old {
            // Deleted, it stays the child's: nothing else opens until a parent picks another.
            let gone = if self.state.kid_mode == slot_store::KidMode::Off { KID_SHELF_ALL } else { &old };
            self.state.kid_shelf = new.clone().unwrap_or_else(|| gone.into());
        }
        if self.visibility.shelf_hidden(&old) {
            let mut updated = self.visibility.clone();
            updated.set_shelf(&old, false);
            if let Some(new) = &new {
                updated.set_shelf(new, true);
            }
            self.save_visibility(updated);
        }
        if let Some(to) = to {
            self.collection_shelves.rename(name, to);
        }
    }

    /// START on a name. One that cannot be stays at the keyboard, which says why.
    pub(super) fn collection_typed(&mut self, text: &str) {
        let (Some(list), Some(root)) = (&self.collection_list, &self.root) else {
            self.keyboard = None;
            return;
        };
        let name = text.trim();
        let renamed = list.about().map(str::to_string);
        let made = (self.held_saves.card_in().map_err(NotMade::Card)).and_then(|()| match &renamed {
            Some(old) => rename_collection(root, old, name),
            None => match &list.game {
                Some(game) => make_collection(root, name, game.platform, &game.stem),
                None => make_empty_collection(root, name),
            },
        });
        let from_the_wall = list.game.is_none();
        let why = match made {
            Ok(()) => {
                self.card_writes.wrote("collections", &std::io::Result::Ok(()));
                self.collections = read_collections(root);
                let at = self.collections.iter().position(|c| c.name == name);
                if let (Some(list), Some(at)) = (&mut self.collection_list, at) {
                    list.pick(at);
                }
                self.keyboard = None;
                if let Some(old) = renamed {
                    self.collection_named(&old, Some(name));
                }
                self.install_collections();
                if from_the_wall {
                    self.pick_made(name);
                }
                return self.close_wall_page();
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
        // The keyboard was left without a name.
        self.close_wall_page();
    }

    pub(super) fn draw_collections(&self, ground: Option<slot_ui::MenuGround>, out: &mut Vec<Draw>) {
        let faces = &self.collection_faces;
        let (Some(list), Some(boxes)) = (&self.collection_list, faces.boxes) else {
            return slot_ui::draw_menu_ground(self.canvas(), ground, out);
        };
        let selected = list.cover_at(faces.lines.len().saturating_sub(1))
            .unwrap_or_else(|| list.at(self.collections.len()));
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
        if list.about().is_some() {
            return slot_ui::draw_shelf_header(self.canvas(), self.shelf_header, 1.0, out);
        }
        if let Some(legend) = self.collection_options.filter(|_| selected < self.collections.len()) {
            self.draw_legend_over_the_bar(legend, out);
        }
    }

    /// What the corners take from each side of a collection's page.
    pub(crate) fn collection_page_corners(&self) -> Option<f32> {
        let open = self.collection_list.as_ref().is_some_and(|l| l.about().is_some());
        open.then(|| slot_ui::corners_room(self.shelf_clock))
    }

    pub fn asks_to_delete_collection(&self) -> bool {
        self.collection_list.as_ref().is_some_and(|l| l.asks())
    }

    pub fn set_collection_options(&mut self, faces: (TexId, u32)) {
        self.collection_options = Some(faces);
    }

    pub fn set_delete_collection_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.delete_collection_faces = faces;
    }

    pub(super) fn draw_delete_collection(&self, out: &mut Vec<Draw>) {
        self.draw_prompt(&self.delete_collection_faces, out);
        slot_ui::draw_shelf_header(self.canvas(), self.shelf_header, 1.0, out);
    }

    pub(super) fn draw_collection_legends(&self, back: (TexId, u32), y: f32, out: &mut Vec<Draw>) {
        let Some(list) = &self.collection_list else {
            return;
        };
        let light = self.light() as usize;
        let (about, on_new) = (list.about().is_some(), list.at(self.collections.len()) == self.collections.len());
        self.draw_side_legend(back, false, y, out);
        let act = match (about, on_new) {
            (true, _) => self.clock_legends.map(|c| c[light][0]),
            (_, true) => self.collection_faces.create.map(|c| c[light]),
            _ => self.collection_faces.legends.map(|l| l[light][1]),
        };
        if let Some(act) = act {
            self.draw_side_legend(act, true, y, out);
        }
    }
}
