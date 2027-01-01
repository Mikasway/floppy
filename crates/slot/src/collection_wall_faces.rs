//! The pictures of the wall of collections: only for the tiles in sight. A picture that is no longer
//! shown is drawn over by the next one. The covers and the games come each from a thread of their own.

use std::collections::HashMap;
use std::hash::Hash;

use slot_gfx::TexId;
use slot_ui::i18n::lang;
use slot_ui::{
    crate_back_face, crate_floor_face, crate_front_face, crate_halo_face, UndoFace, WallFront, WallHalo, CRATE_GAMES,
};

use crate::app::collection_wall::{WallFaces, WallTileView};
use crate::app::App;
use crate::crate_sprites::{CrateSprite, CrateSprites};
use crate::search_faces::Pictures;
use crate::wallpaper::WallpaperLoader;

#[derive(Default)]
pub struct WallSync {
    /// The floor, kept once made, and the screen it is for.
    floor: Option<((u32, u32), TexId)>,
    backs: HashMap<(usize, u32), TexId>,
    fronts: HashMap<WallFront, TexId>,
    halos: HashMap<WallHalo, TexId>,
    covers: HashMap<String, TexId>,
    sizes: HashMap<String, (u32, u32)>,
    /// The games drawn, and those of the crates in sight.
    games: Vec<(CrateSprite, TexId)>,
    wanted: Vec<CrateSprite>,
    sprites: Option<CrateSprites>,
    /// The posters and the games the app was given: the gold line goes round them.
    shown: Vec<(usize, TexId)>,
    /// Asked for, whether it came or not: a picture that does not read is asked for once.
    asked: Vec<String>,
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
                app.set_wall_faces(Vec::new(), None);
            }
            return;
        };
        self.look = Some(lang());
        let fronts: Vec<WallFront> = wall.tiles.iter().map(|t| t.front()).collect();
        let backs: Vec<_> = wall.tiles.iter().map(|t| (t.tint, t.w)).collect();
        let halos: Vec<WallHalo> = wall.tiles.iter().filter_map(|t| t.halo.clone()).collect();
        let covers: Vec<String> = wall.tiles.iter().filter_map(|t| t.cover.clone()).collect();
        keep(&mut self.fronts, &mut self.spare, &fronts);
        keep(&mut self.backs, &mut self.spare, &backs);
        keep(&mut self.halos, &mut self.spare, &halos);
        keep(&mut self.covers, &mut self.spare, &covers);
        self.sizes.retain(|name, _| covers.contains(name));
        if self.floor.is_none_or(|(canvas, _)| canvas != wall.canvas) {
            let face = crate_floor_face(wall.canvas.0, wall.canvas.1);
            self.floor = Some((wall.canvas, pictures.put(self.floor.map(|f| f.1), &face)));
        }
        self.asked.retain(|key| covers.contains(key));
        self.read_covers(app, &covers, pictures);
        self.draw_games(app, &wall.tiles, pictures);
        let faces = wall.tiles.iter().zip(fronts).zip(backs).map(|((tile, front), back)| WallFaces {
            at: tile.at,
            back: Some(*self.backs.entry(back).or_insert_with_key(|&(tint, w)| {
                pictures.put(self.spare.pop(), &crate_back_face(tint, w))
            })),
            front: Some(*self.fronts.entry(front).or_insert_with_key(|f| {
                pictures.put(self.spare.pop(), &crate_front_face(f))
            })),
            halo: tile.halo.clone().map(|halo| {
                *self.halos.entry(halo).or_insert_with_key(|h| pictures.put(self.spare.pop(), &crate_halo_face(h)))
            }),
            cover: tile.cover.as_ref().and_then(|name| Some((*self.covers.get(name)?, *self.sizes.get(name)?))),
            games: self.games_of(app, tile),
        });
        let faces: Vec<WallFaces> = faces.collect();
        let shown: Vec<(usize, TexId)> = faces
            .iter()
            .flat_map(|f| f.games.iter().flatten().map(|g| g.1).chain(f.cover.map(|c| c.0)).map(|tex| (f.at, tex)))
            .collect();
        app.set_wall_faces(faces, self.floor.map(|f| f.1));
        // What has just come is in the gold line at once, not a frame later.
        if self.shown != shown {
            self.shown = shown;
            self.sync(app, pictures);
        }
    }

    fn read_covers(&mut self, app: &App, wanted: &[String], pictures: &mut impl Pictures) {
        let Some(root) = app.root().filter(|_| !wanted.is_empty()) else {
            return;
        };
        let loader = self.loader.get_or_insert_with(WallpaperLoader::spawn);
        for key in wanted {
            if !self.asked.contains(key) {
                self.asked.push(key.clone());
                loader.request_poster(root, key);
            }
        }
        while let Some(done) = loader.take() {
            let key = done.name;
            if wanted.contains(&key) && !self.covers.contains_key(&key) {
                let (w, h) = done.size;
                let face = UndoFace { rgba: done.rgba, w, h };
                self.sizes.insert(key.clone(), (w, h));
                self.covers.insert(key, pictures.put(self.spare.pop(), &face));
            }
        }
    }

    /// Asks for the games in sight that are not drawn, and lets go of the others.
    fn draw_games(&mut self, app: &App, tiles: &[WallTileView], pictures: &mut impl Pictures) {
        let in_sight = || tiles.iter().flat_map(|t| t.games.iter().filter_map(|g| Some((app.face_cart(t.shelf?, g.index)?, g))));
        let known = in_sight().count() == self.wanted.len()
            && in_sight().zip(&self.wanted).all(|((cart, game), s)| s.is(cart, game));
        if !known {
            self.wanted = in_sight().map(|(cart, game)| CrateSprite::new(cart, game)).collect();
            let (wanted, spare) = (&self.wanted, &mut self.spare);
            self.games.retain(|(sprite, tex)| {
                let kept = wanted.contains(sprite);
                if !kept {
                    spare.push(*tex);
                }
                kept
            });
            let mut left: Vec<CrateSprite> = Vec::new();
            for sprite in wanted {
                if !left.contains(sprite) && !self.games.iter().any(|(had, _)| had == sprite) {
                    left.push(sprite.clone());
                }
            }
            if let Some(root) = app.root() {
                self.sprites.get_or_insert_with(CrateSprites::spawn).ask(root.to_path_buf(), left);
            }
        }
        while let Some((sprite, face)) = self.sprites.as_ref().and_then(CrateSprites::take) {
            if self.wanted.contains(&sprite) && !self.games.iter().any(|(had, _)| *had == sprite) {
                self.games.push((sprite, pictures.put(self.spare.pop(), &face)));
            }
        }
    }

    /// The games of a crate that are drawn.
    fn games_of(&self, app: &App, tile: &WallTileView) -> [Option<(usize, TexId)>; CRATE_GAMES] {
        std::array::from_fn(|n| {
            let game = tile.games.get(n)?;
            let cart = app.face_cart(tile.shelf?, game.index)?;
            Some((game.index, self.games.iter().find(|(s, _)| s.is(cart, game))?.1))
        })
    }

    /// How many pictures it holds, those to draw over with them.
    pub fn held(&self) -> usize {
        self.fronts.len() + self.backs.len() + self.halos.len() + self.covers.len() + self.games.len() + self.spare.len() + usize::from(self.floor.is_some())
    }

    /// Every cover and every game asked for came.
    pub fn all_in(&self) -> bool {
        self.asked.len() == self.covers.len() && self.wanted.iter().all(|w| self.games.iter().any(|(s, _)| s == w))
    }

    fn release(&mut self) {
        keep(&mut self.fronts, &mut self.spare, &[]);
        keep(&mut self.backs, &mut self.spare, &[]);
        keep(&mut self.halos, &mut self.spare, &[]);
        keep(&mut self.covers, &mut self.spare, &[]);
        self.spare.extend(self.games.drain(..).map(|(_, tex)| tex));
        self.wanted.clear();
        self.asked.clear();
        self.shown.clear();
        self.loader = None;
        self.sprites = None;
    }
}
