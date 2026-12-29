//! The pictures of the wall of collections: only for the tiles in sight. A picture that is no longer
//! shown is drawn over by the next one. The covers are read by a thread of their own.

use std::collections::HashMap;
use std::hash::Hash;

use slot_gfx::TexId;
use slot_ui::i18n::lang;
use slot_ui::{wall_front_face, wall_ground_face, UndoFace, WallFront};

use crate::app::collection_wall::WallFaces;
use crate::app::App;
use crate::search_faces::Pictures;
use crate::wallpaper::WallpaperLoader;

type Cover = (String, (u32, u32));

#[derive(Default)]
pub struct WallSync {
    grounds: HashMap<(usize, (u32, u32)), TexId>,
    fronts: HashMap<WallFront, TexId>,
    covers: HashMap<Cover, TexId>,
    /// Asked for, whether it came or not: a picture that does not read is asked for once.
    asked: Vec<Cover>,
    loader: Option<WallpaperLoader>,
    spare: Vec<TexId>,
    look: Option<slot_ui::i18n::Lang>,
}

/// Lets go of the pictures that are not among `wanted`.
fn keep<K: Eq + Hash>(faces: &mut HashMap<K, TexId>, spare: &mut Vec<TexId>, wanted: &[K]) {
    faces.retain(|key, tex| {
        let kept = wanted.contains(key);
        if !kept {
            spare.push(*tex);
        }
        kept
    });
}

impl WallSync {
    pub fn sync(&mut self, app: &mut App, pictures: &mut impl Pictures) {
        let Some(wall) = app.wall_view() else {
            if self.look.take().is_some() {
                self.release();
                app.set_wall_faces(Vec::new());
            }
            return;
        };
        self.look = Some(lang());
        let fronts: Vec<WallFront> = wall.tiles.iter().map(|t| t.front()).collect();
        let grounds: Vec<_> = wall.tiles.iter().map(|t| (t.tint, t.size)).collect();
        let covers: Vec<Cover> =
            wall.tiles.iter().filter_map(|t| t.cover.clone().map(|name| (name, t.picture))).collect();
        keep(&mut self.fronts, &mut self.spare, &fronts);
        keep(&mut self.grounds, &mut self.spare, &grounds);
        keep(&mut self.covers, &mut self.spare, &covers);
        self.asked.retain(|key| covers.contains(key));
        self.read_covers(app, &covers, pictures);
        let faces = wall.tiles.iter().zip(fronts).zip(grounds).map(|((tile, front), ground)| WallFaces {
            at: tile.at,
            ground: Some(*self.grounds.entry(ground).or_insert_with_key(|&(tint, (w, h))| {
                pictures.put(self.spare.pop(), &wall_ground_face(tint, w, h))
            })),
            front: Some(*self.fronts.entry(front).or_insert_with_key(|f| {
                pictures.put(self.spare.pop(), &wall_front_face(f))
            })),
            cover: tile.cover.clone().and_then(|name| self.covers.get(&(name, tile.picture)).copied()),
        });
        let faces = faces.collect();
        app.set_wall_faces(faces);
    }

    fn read_covers(&mut self, app: &App, wanted: &[Cover], pictures: &mut impl Pictures) {
        let Some(root) = app.root().filter(|_| !wanted.is_empty()) else {
            return;
        };
        let loader = self.loader.get_or_insert_with(WallpaperLoader::spawn);
        for key in wanted {
            if !self.asked.contains(key) {
                self.asked.push(key.clone());
                loader.request(root, &key.0, key.1);
            }
        }
        while let Some(done) = loader.take() {
            let key = (done.name, done.size);
            if wanted.contains(&key) && !self.covers.contains_key(&key) {
                let (w, h) = done.size;
                let face = UndoFace { rgba: done.rgba, w, h };
                self.covers.insert(key, pictures.put(self.spare.pop(), &face));
            }
        }
    }

    /// How many pictures it holds, those to draw over with them.
    pub fn held(&self) -> usize {
        self.fronts.len() + self.grounds.len() + self.covers.len() + self.spare.len()
    }

    /// Every cover asked for came.
    pub fn covers_in(&self) -> bool {
        self.asked.len() == self.covers.len()
    }

    fn release(&mut self) {
        keep(&mut self.fronts, &mut self.spare, &[]);
        keep(&mut self.grounds, &mut self.spare, &[]);
        keep(&mut self.covers, &mut self.spare, &[]);
        self.asked.clear();
        self.loader = None;
    }
}
