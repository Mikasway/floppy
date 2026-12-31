//! Draws the games of the crates in a thread of its own, the last list asked for first: a wall that
//! goes by fast leaves nothing behind to draw.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use slot_store::Cart;
use slot_ui::{crate_sprite, CrateGame, GameShape, UndoFace};

/// A game as a crate shows it, and how big.
#[derive(Clone, Debug, PartialEq)]
pub struct CrateSprite {
    cart: Cart,
    shape: GameShape,
    size: (i32, i32),
}

impl CrateSprite {
    pub fn new(cart: &Cart, game: &CrateGame) -> CrateSprite {
        CrateSprite { cart: cart.clone(), shape: game.shape, size: (game.rect[2], game.rect[3]) }
    }

    /// Whether it is this game, where it stands now.
    pub fn is(&self, cart: &Cart, game: &CrateGame) -> bool {
        self.shape == game.shape && self.size == (game.rect[2], game.rect[3]) && self.cart == *cart
    }
}

pub struct CrateSprites {
    asked: Sender<(PathBuf, Vec<CrateSprite>)>,
    drawn: Receiver<(CrateSprite, UndoFace)>,
}

impl CrateSprites {
    pub fn spawn() -> CrateSprites {
        let (asked, inbox) = mpsc::channel::<(PathBuf, Vec<CrateSprite>)>();
        let (outbox, drawn) = mpsc::channel();
        let spawned = thread::Builder::new().name("slot-crates".into()).spawn(move || {
            while let Ok((mut root, mut list)) = inbox.recv() {
                list.reverse();
                while let Some(sprite) = list.pop() {
                    let (face, inside) = crate::cart_build::build(&root, &sprite.cart, false);
                    let made = crate_sprite(&sprite.shape, &face, inside.as_ref(), sprite.size);
                    if outbox.send((sprite, made)).is_err() {
                        return;
                    }
                    if let Some(newer) = inbox.try_iter().last() {
                        (root, list) = newer;
                        list.reverse();
                    }
                }
            }
        });
        if let Err(e) = spawned {
            eprintln!("slot: crates: worker thread failed to start: {e}");
        }
        CrateSprites { asked, drawn }
    }

    /// In place of what was asked for before and is not drawn yet.
    pub fn ask(&self, root: PathBuf, list: Vec<CrateSprite>) {
        let _ = self.asked.send((root, list));
    }

    pub fn take(&self) -> Option<(CrateSprite, UndoFace)> {
        self.drawn.try_recv().ok()
    }
}
