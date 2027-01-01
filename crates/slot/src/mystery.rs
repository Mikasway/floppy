//! The mystery box: a game never started, drawn on the shelves the player can reach. After five
//! minutes of it, a question: keep it, or go on to the next. The game waits behind the question,
//! and only an answer ends it, by the usual way out.

use std::collections::HashSet;
use std::path::Path;

use slot_gfx::{Draw, TexId};
use slot_input::{Action, Btn, Millis};
use slot_store::{Cart, Core, Platform, Recent};
use slot_ui::{message_detail_face, message_title_face, prompt_legends, UndoFace};

use super::{App, Mark, Phase};
use crate::core_file::CoreFile;
use crate::own_saves::{kept, Writer};
use crate::prompt_faces::prompt_faces;

/// How long a game is tried, as the play log counts it: menus and sleep left out.
pub const TRY_SECS: u64 = 5 * 60;

/// The question comes in the middle of play: what is pressed before it can be read is no answer.
pub const DEAF_MS: Millis = 1000;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) enum Mystery {
    #[default]
    Closed,
    /// This game is being tried.
    Trying(Recent),
    /// The question is up over the game, since then.
    Asking(Millis),
    /// The player wants another one, once this one is out.
    Next,
    /// Nothing is left to draw, and the screen says so.
    Empty,
}

pub type Face = (TexId, u32, u32);

/// The question's faces, then those of the screen that says nothing is left.
pub fn mystery_faces() -> [Vec<UndoFace>; 2] {
    let ask = vec![
        message_title_face("Keep this game?"),
        message_detail_face("You have played for 5 minutes."),
        message_detail_face("Your progress is saved either way."),
    ];
    let empty = vec![
        message_title_face("No new game to start"),
        message_detail_face("Only games never started count."),
        message_detail_face("PSP games and ports are left out."),
    ];
    [
        prompt_faces(ask, |ink| prompt_legends(ink, "Next", "Keep")),
        prompt_faces(empty, |ink| prompt_legends(ink, "Back", "Keep")),
    ]
}

/// A save or a state on the card: started before the play log, or on another console.
fn left_a_trace(root: &Path, cart: &Cart, gb_core: Core) -> bool {
    let dir = cart.platform.dir_name();
    let saves = crate::root::saves_dir(root).join(dir);
    let save = ["sav", "srm"].iter().any(|end| saves.join(format!("{}.{end}", cart.stem)).exists());
    let own = Writer::of(root, cart, gb_core).is_some_and(|w| !kept(root, w, &cart.stem).is_empty());
    let by_core = CoreFile::ALL
        .iter()
        .any(|f| f.platform() == cart.platform && root.join(f.name(&cart.stem)).exists());
    let cores = std::fs::read_dir(root.join("States").join(dir));
    save || own || by_core || cores.is_ok_and(|c| c.flatten().any(|core| core.path().join(&cart.stem).exists()))
}

impl App {
    /// Draws a game and starts it, or says that there is none.
    pub(super) fn open_mystery(&mut self) {
        // Kid Mode just turned on locks as the menu closes: before the draw, or it would take a
        // game the child cannot reach.
        if self.kid_lock_on_close {
            self.phase = Phase::Shelf;
            self.lock_kid_on_close();
        }
        match self.draw_mystery() {
            None => self.mystery = Mystery::Empty,
            Some(game) => {
                self.show_found(game.platform, &game.stem);
                self.press_play(!self.state.resume_insert);
                // One that says why it does not start stays in front, on the shelf.
                self.mystery = match self.phase {
                    Phase::Inserting { .. } => Mystery::Trying(game),
                    _ => Mystery::Closed,
                };
            }
        }
    }

    fn draw_mystery(&self) -> Option<Recent> {
        let root = self.root.as_ref()?;
        let log = self.habits.log();
        let played: HashSet<&Recent> = log.games().iter().map(|p| &p.game).collect();
        let mut seen = HashSet::new();
        let mut carts: Vec<&Cart> = Vec::new();
        for cart in self.wall().into_iter().flat_map(|at| &self.shelves[at].1.carts) {
            let game = Recent { platform: cart.platform, stem: cart.stem.clone() };
            // slot is off while a PSP game or a port runs: it could not ask. A gift is unwrapped
            // by hand, and any status but To Try says the game is known.
            let fit = !matches!(cart.platform, Platform::Psp | Platform::Port | Platform::Gbav)
                && !played.contains(&game)
                && !self.gifts.holds(cart.platform, &cart.stem)
                && matches!(
                    self.mark_of(cart.platform, &cart.stem),
                    Mark::None | Mark::Status(slot_store::GameStatus::ToTry)
                );
            if fit && seen.insert(game) {
                carts.push(cart);
            }
        }
        // ponytail: every game turned down costs a few lookups on the card, on the picture's thread;
        // move it to a thread if a big card is slow to answer.
        let drawn = crate::shelf_draw::draw(
            (0..carts.len()).collect(),
            usize::MAX,
            u64::from_le_bytes(crate::sync::proto::random()),
            |i| {
                let cart = carts[i];
                cart.rom.exists() && !left_a_trace(root, cart, self.gb_core()) && self.cart_blocked(cart).is_none()
            },
        )?;
        Some(Recent { platform: carts[drawn].platform, stem: carts[drawn].stem.clone() })
    }

    /// After the play log took the frame in.
    pub(super) fn step_mystery(&mut self) {
        match &self.mystery {
            Mystery::Closed | Mystery::Empty => {}
            Mystery::Trying(game) => {
                let seated = self.seated_cart();
                let same = seated.is_some_and(|c| c.platform == game.platform && c.stem == game.stem);
                if !same || matches!(self.phase, Phase::Ejecting { .. }) {
                    self.mystery = Mystery::Closed;
                } else if matches!(self.phase, Phase::Playing { .. })
                    && !self.held()
                    && !self.link_active()
                    && self.starting.is_none()
                    && self.tried_secs(game) >= TRY_SECS
                {
                    self.mystery = Mystery::Asking(self.now());
                }
            }
            Mystery::Asking(_) => {
                if !matches!(self.phase, Phase::Playing { .. } | Phase::Doze { .. }) {
                    self.mystery = Mystery::Closed;
                }
            }
            Mystery::Next => match self.phase {
                Phase::Ejecting { .. } => {}
                Phase::Shelf if self.idle_on_shelf() && !self.shutting_down() => self.open_mystery(),
                _ => self.mystery = Mystery::Closed,
            },
        }
    }

    fn tried_secs(&self, game: &Recent) -> u64 {
        let log = self.habits.of(game.platform, &game.stem);
        log.games().first().map_or(0, |p| p.secs)
    }

    /// One of its two screens is up. Asleep, the question waits.
    pub(super) fn mystery_shown(&self) -> bool {
        match self.mystery {
            Mystery::Asking(_) => matches!(self.phase, Phase::Playing { .. }),
            Mystery::Empty => true,
            _ => false,
        }
    }

    /// The question is up over the game.
    pub fn mystery_asks(&self) -> bool {
        self.mystery_shown() && matches!(self.mystery, Mystery::Asking(_))
    }

    /// The screen that says no game is left to draw is up.
    pub fn mystery_empty(&self) -> bool {
        self.mystery == Mystery::Empty
    }

    pub(super) fn mystery_input(&mut self, action: Action) {
        let Action::GbaDown(btn @ (Btn::A | Btn::B)) = action else {
            return;
        };
        match self.mystery {
            Mystery::Asking(since) if self.now().saturating_sub(since) < DEAF_MS => {}
            Mystery::Asking(_) if btn == Btn::B => {
                self.mystery = Mystery::Next;
                self.eject();
            }
            _ => self.mystery = Mystery::Closed,
        }
    }

    pub fn set_mystery_faces(&mut self, faces: [Vec<Face>; 2]) {
        self.mystery_faces = faces;
    }

    pub(super) fn draw_mystery_screen(&self, out: &mut Vec<Draw>) {
        let [ask, empty] = &self.mystery_faces;
        if self.mystery_asks() {
            return self.draw_prompt(ask, out);
        }
        let [lines @ .., back, _, back_light, _] = &empty[..] else {
            return;
        };
        self.draw_question(lines, out);
        let back = if self.light() { back_light } else { back };
        self.draw_side_legend((back.0, back.1), false, self.legend_y(), out);
    }
}
