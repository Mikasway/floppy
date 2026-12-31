use slot_gfx::{Canvas, Draw, TexId, OUT_H, OUT_W};
use slot_store::{Cart, Platform};

use crate::home::{home_mould_of, HomeMould};
use crate::board::{board_in, Placed};
use crate::cart::{cart_box, label_colour, label_text, shelf_shape, CART_H, CART_W};
use crate::cd_case::{case_shade, in_case};
use crate::hud::Millis;
use crate::silhouette::GbShell;
use crate::slot_chrome::{draw_empty_slot, MOUTH_H};

const SIDE_SCALE: f32 = 0.78;
const HIDDEN_BELOW: f32 = 0.25;
const SHOWN_FROM: f32 = 0.5;

fn edge_fade(canvas: Canvas, x: f32, w: f32) -> f32 {
    if canvas.w <= OUT_W as f32 || w <= 0.0 {
        return 1.0;
    }
    let shown = ((x + w).min(canvas.w) - x.max(0.0)).max(0.0) / w;
    ((shown - HIDDEN_BELOW) / (SHOWN_FROM - HIDDEN_BELOW)).clamp(0.0, 1.0)
}
const SIDE_ALPHA: f32 = 1.0;

/// Mega Drive carts and CD cases stand on the Super Nintendo's foot. A game is known here by its
/// box's height alone, which no other console has.
fn on_snes_foot(h: f32) -> bool {
    [Platform::Md, Platform::Ps1].iter().any(|p| cart_box(*p).1 as f32 == h)
}

pub fn rest_y(canvas: Canvas, h: f32) -> f32 {
    if on_snes_foot(h) {
        return foot_y(canvas, cart_box(Platform::Snes).1 as f32) - h;
    }
    let y = canvas.inset_y()
        + if h > CART_H as f32 {
            (OUT_H as f32 - MOUTH_H - h) / 2.0
        } else {
            (OUT_H + CART_H) as f32 / 2.0 - h
        };
    // A Game Boy pak is 337px in a 422px gap, which centres at 42.5. Snap to a
    // whole pixel so the 312×337 bitmap hits the RG SP panel 1:1.
    y.round()
}

pub fn foot_y(canvas: Canvas, h: f32) -> f32 {
    rest_y(canvas, h) + h
}

pub fn box_size(platform: Platform) -> (u32, u32) {
    match platform {
        Platform::Gba | Platform::Gbav | Platform::Port => (318, 282),
        #[cfg(feature = "nds")]
        Platform::Nds => (318, 282),
        Platform::Ps1 | Platform::Dc | Platform::Snes | Platform::Nes | Platform::Psp | Platform::Md | Platform::Sms | Platform::Gg | Platform::NeoGeo => (318, 282),
        Platform::Gb | Platform::Gbc => (312, 277),
    }
}

const OMEGA: f32 = 16.0;
const PART: f32 = 130.0;

/// The row on its way to its place: how far off it is and how fast it goes, `dt` seconds later.
pub fn spring(off: f32, vel: f32, dt: f32) -> (f32, f32) {
    let pull = vel + OMEGA * off;
    let decay = (-OMEGA * dt).exp();
    ((off + pull * dt) * decay, (vel - OMEGA * pull * dt) * decay)
}

const SLOTS: i32 = 3;

/// How many games a glide scrolls past at most, however far its game is. At 2.0 a fourth cart
/// shows on a shelf of discs or DS cards, and nothing waits for a face past `SLOTS`.
const GLIDE_SHOWN: f32 = 1.5;
/// In games: about two pixels off centre.
const ARRIVED: f32 = 0.01;

pub const REPEAT_DELAY_MS: Millis = 400;

pub const HEART_SCALE: u32 = 4;
pub const CHECK_SCALE: u32 = 4;
/// How much of the check hangs past the cart's top-right corner, and of the heart past its
/// top-left one, as a share of its size.
pub(crate) const CHECK_OVERHANG: (f32, f32) = (0.2, 0.35);
pub const HEART_INK: [u8; 3] = [0xe8, 0x3a, 0x3f];
const REPEAT_MS: [Millis; 4] = [110, 85, 65, 50];

pub fn repeat_gap(fired: usize) -> Millis {
    REPEAT_MS[fired.min(REPEAT_MS.len() - 1)]
}

/// A cart's picture, and the mould it was drawn with: its label's file may be written again before
/// anyone hears of it. One that is no longer the cart's stays up until the next one lands, and
/// keeps the shell of its time: what shows behind it goes with it, not with the cart.
#[derive(Copy, Clone)]
struct Face {
    tex: TexId,
    mould: Option<HomeMould>,
    outdated: Option<OldShell>,
}

#[derive(Copy, Clone)]
struct OldShell {
    shell: Option<GbShell>,
    clear: bool,
}

impl Face {
    fn new(tex: TexId, cart: &Cart) -> Self {
        Face { tex, mould: home_mould_of(cart), outdated: None }
    }
}

/// How long a game is in front before what its case holds is drawn.
const REST_S: f32 = 0.25;

pub struct Shelf {
    pub carts: Vec<Cart>,
    pub index: usize,
    pub scroll: f32,
    faces: Vec<Option<Face>>,
    wrapped: Vec<Option<TexId>>,
    interiors: Vec<Option<TexId>>,
    shadow: Option<TexId>,
    gb_shadow: Option<TexId>,
    gbc_shadow: Option<TexId>,
    backing: Option<TexId>,
    gb_backing: Option<TexId>,
    gbc_backing: Option<TexId>,
    /// Under every CD case (`cd_case::case_shadow`).
    case_shadow: Option<TexId>,
    hearted: Vec<bool>,
    heart: Option<(TexId, f32, f32)>,
    finished: Vec<bool>,
    check: Option<(TexId, f32, f32)>,
    ride: f32,
    vel: f32,
    held: Option<(i32, Millis, usize)>,
    lead: f32,
    /// The game a glide is on its way to, until the row is there.
    glide: Option<usize>,
    /// How many games at the start are there for what was played, whatever their letter.
    played: usize,
    /// How long the game in front has been there, in seconds.
    rested: f32,
}

impl Shelf {
    pub fn new(carts: Vec<Cart>) -> Self {
        Shelf {
            faces: vec![None; carts.len()],
            wrapped: vec![None; carts.len()],
            interiors: vec![None; carts.len()],
            hearted: vec![false; carts.len()],
            heart: None,
            finished: vec![false; carts.len()],
            check: None,
            carts,
            index: 0,
            scroll: 0.0,
            shadow: None,
            gb_shadow: None,
            gbc_shadow: None,
            backing: None,
            gb_backing: None,
            gbc_backing: None,
            case_shadow: None,
            ride: 0.0,
            vel: 0.0,
            held: None,
            lead: 0.0,
            glide: None,
            played: 0,
            rested: 0.0,
        }
    }

    pub(crate) fn shell(&self, i: usize) -> Option<GbShell> {
        self.old_shell(i).map_or_else(|| self.carts.get(i).and_then(|c| shelf_shape(c).0), |s| s.shell)
    }

    fn clear(&self, i: usize) -> bool {
        self.old_shell(i).map_or_else(|| self.carts.get(i).is_some_and(|c| shelf_shape(c).1), |s| s.clear)
    }

    /// The mould a home console's cart is drawn with.
    pub(crate) fn mould(&self, i: usize) -> Option<HomeMould> {
        self.faces.get(i).copied().flatten().map_or_else(|| self.carts.get(i).and_then(home_mould_of), |f| f.mould)
    }

    fn old_shell(&self, i: usize) -> Option<OldShell> {
        self.faces.get(i).copied().flatten().and_then(|f| f.outdated)
    }

    pub fn restock(&mut self, carts: Vec<Cart>) -> Vec<TexId> {
        let mut faces = vec![None; carts.len()];
        let mut wrapped = vec![None; carts.len()];
        let mut interiors = vec![None; carts.len()];
        let mut kept = vec![false; self.carts.len()];
        for (to, cart) in carts.iter().enumerate() {
            let from =
                self.carts.iter().enumerate().position(|(k, c)| {
                    !kept[k] && c.platform == cart.platform && c.stem == cart.stem
                });
            if let Some(from) = from {
                kept[from] = true;
                faces[to] = self.faces[from].take();
                wrapped[to] = self.wrapped[from].take();
                interiors[to] = self.interiors[from].take();
            }
        }
        let old: Vec<TexId> = self
            .faces
            .drain(..)
            .map(|f| f.map(|f| f.tex))
            .chain(self.interiors.drain(..))
            .flatten()
            .collect();
        self.faces = faces;
        self.wrapped = wrapped;
        self.interiors = interiors;
        self.hearted = vec![false; carts.len()];
        self.finished = vec![false; carts.len()];
        self.carts = carts;
        self.played = 0;
        self.held = None;
        self.select(0);
        old
    }

    /// The same games in another order. The one at the centre stays there: only those around it
    /// change.
    pub fn reorder(&mut self, order: &[usize]) {
        if order.iter().enumerate().all(|(to, from)| to == *from) {
            return;
        }
        fn put<T: Clone>(list: &mut Vec<T>, order: &[usize]) {
            *list = order.iter().map(|&from| list[from].clone()).collect();
        }
        put(&mut self.carts, order);
        put(&mut self.faces, order);
        put(&mut self.wrapped, order);
        put(&mut self.interiors, order);
        put(&mut self.hearted, order);
        put(&mut self.finished, order);
        self.held = None;
        let here = order.iter().position(|&from| from == self.index);
        self.select(here.unwrap_or(0));
    }

    /// The first `played` games are one group for the jumps, whatever their letters.
    pub fn group_played(&mut self, played: usize) {
        self.played = played;
    }

    pub fn empty_like(&self) -> Shelf {
        Shelf {
            shadow: self.shadow,
            gb_shadow: self.gb_shadow,
            gbc_shadow: self.gbc_shadow,
            backing: self.backing,
            gb_backing: self.gb_backing,
            gbc_backing: self.gbc_backing,
            case_shadow: self.case_shadow,
            heart: self.heart,
            check: self.check,
            ..Shelf::new(Vec::new())
        }
    }

    pub fn carry(&mut self, by: i32) -> Option<(usize, usize)> {
        let n = self.carts.len();
        if n < 2 {
            return None;
        }
        let at = self.index;
        let to = (at as i32 + by).rem_euclid(n as i32) as usize;
        self.carts.swap(at, to);
        self.faces.swap(at, to);
        self.wrapped.swap(at, to);
        self.interiors.swap(at, to);
        self.hearted.swap(at, to);
        self.finished.swap(at, to);
        self.index = to;
        self.ride += by as f32;
        Some((at, to))
    }

    pub fn swap_carts(&mut self, at: usize, to: usize) {
        if at >= self.carts.len() || to >= self.carts.len() {
            return;
        }
        self.carts.swap(at, to);
        self.faces.swap(at, to);
        self.wrapped.swap(at, to);
        self.interiors.swap(at, to);
        self.hearted.swap(at, to);
        self.finished.swap(at, to);
        if self.index == at {
            self.ride += to as f32 - at as f32;
            self.index = to;
        }
    }

    pub fn select(&mut self, i: usize) {
        self.index = i;
        self.scroll = i as f32;
        self.ride = i as f32;
        self.vel = 0.0;
        self.glide = None;
    }

    pub fn set_heart(&mut self, face: TexId, w: u32, h: u32) {
        self.heart = Some((face, w as f32, h as f32));
    }

    pub fn mark_hearted(&mut self, hearted: impl Fn(&Cart) -> bool) {
        self.hearted = self.carts.iter().map(hearted).collect();
    }

    pub fn set_check(&mut self, face: TexId, w: u32, h: u32) {
        self.check = Some((face, w as f32, h as f32));
    }

    pub fn mark_finished(&mut self, finished: impl Fn(&Cart) -> bool) {
        self.finished = self.carts.iter().map(finished).collect();
    }

    /// Whether the game has the heart, and the check.
    pub fn marks(&self, i: usize) -> [bool; 2] {
        [&self.hearted, &self.finished].map(|list| list.get(i).copied().unwrap_or(false))
    }

    /// The pictures of the heart and of the check, and their sizes.
    pub(crate) fn mark_faces(&self) -> [Option<(TexId, f32, f32)>; 2] {
        [self.heart, self.check]
    }

    pub fn finished_count(&self) -> usize {
        self.finished.iter().filter(|f| **f).count()
    }

    pub fn set_shadow(&mut self, face: TexId) {
        self.shadow = Some(face);
    }

    pub fn set_case_shadow(&mut self, face: TexId) {
        self.case_shadow = Some(face);
    }

    pub fn set_gb_shadow(&mut self, shell: GbShell, face: TexId) {
        match shell {
            GbShell::Notched => self.gb_shadow = Some(face),
            GbShell::Rounded => self.gbc_shadow = Some(face),
        }
    }

    pub fn set_backing(&mut self, face: TexId) {
        self.backing = Some(face);
    }

    pub fn set_gb_backing(&mut self, shell: GbShell, face: TexId) {
        match shell {
            GbShell::Notched => self.gb_backing = Some(face),
            GbShell::Rounded => self.gbc_backing = Some(face),
        }
    }

    pub fn set_faces(&mut self, faces: Vec<TexId>) {
        let mut faces = faces.into_iter();
        for (face, cart) in self.faces.iter_mut().zip(&self.carts) {
            *face = faces.next().map(|tex| Face::new(tex, cart));
        }
    }

    pub fn face(&self, i: usize) -> Option<TexId> {
        self.faces.get(i).copied().flatten().map(|f| f.tex)
    }

    /// The cart's picture is to be drawn again: before the cart changes. The one there stays up
    /// until then.
    pub fn outdate_face(&mut self, i: usize) {
        let old = OldShell { shell: self.shell(i), clear: self.clear(i) };
        if let Some(Some(face)) = self.faces.get_mut(i) {
            face.outdated = Some(old);
        }
    }

    /// No picture, or one that is no longer the cart's.
    pub fn wants_face(&self, i: usize) -> bool {
        self.faces.get(i).copied().flatten().is_none_or(|f| f.outdated.is_some())
    }

    /// The game in front is in a CD case and the player stays on it: what the case holds is only for
    /// the slot, and big, so one game has it at a time and none does while they look through them.
    pub fn opens_case(&self, i: usize) -> bool {
        i == self.index && self.rested >= REST_S && self.drift().abs() < 0.3 && self.carts.get(i).is_some_and(|c| in_case(c.platform))
    }

    pub fn holds_inside(&self, i: usize) -> bool {
        self.interiors.get(i).is_some_and(Option::is_some)
    }

    pub fn set_wrapped(&mut self, i: usize, tex: Option<TexId>) {
        if let Some(slot) = self.wrapped.get_mut(i) {
            *slot = tex;
        }
    }

    pub fn wrapped(&self, i: usize) -> Option<TexId> {
        self.wrapped.get(i).copied().flatten()
    }

    pub fn set_face(&mut self, i: usize, tex: TexId) -> Option<TexId> {
        let face = Face::new(tex, self.carts.get(i)?);
        self.faces.get_mut(i)?.replace(face).map(|f| f.tex)
    }

    pub fn set_interior(&mut self, i: usize, tex: TexId) -> Option<TexId> {
        self.interiors.get_mut(i).and_then(|f| f.replace(tex))
    }

    pub fn take_interior(&mut self, i: usize) -> Option<TexId> {
        self.interiors.get_mut(i).and_then(Option::take)
    }

    pub fn take_face(&mut self, i: usize) -> Option<TexId> {
        self.faces.get_mut(i).and_then(Option::take).map(|f| f.tex)
    }

    pub fn on_screen(&self) -> Vec<usize> {
        self.around(SLOTS)
    }

    pub fn around(&self, radius: i32) -> Vec<usize> {
        let mut out = Vec::new();
        for step in 0..=radius {
            for off in [step, -step] {
                if let Some(i) = self.cart_at_offset(off) {
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
            }
        }
        out
    }

    /// What a see-through cart shows behind its front shell, back plastic first and then the board.
    /// The shelf draws these under the face. The slot has to as well, or the board vanishes
    /// as the cart goes in or comes out. A CD case gives what it holds and its shadow, for the slot alone.
    pub fn behind(&self, stem: &str) -> [Option<TexId>; 2] {
        let Some(i) = self.position(stem) else {
            return [None, None];
        };
        if in_case(self.carts[i].platform) {
            return [self.interiors.get(i).copied().flatten(), self.case_shadow];
        }
        if !self.clear(i) || self.face(i).is_none() {
            return [None, None];
        }
        let board = match self.shell(i) {
            None => self.backing,
            Some(GbShell::Notched) => self.gb_backing,
            Some(GbShell::Rounded) => self.gbc_backing,
        };
        [self.interiors.get(i).copied().flatten(), board]
    }

    /// The game in front when it has that name: another console's may have it too.
    fn position(&self, stem: &str) -> Option<usize> {
        let named = |i: &usize| self.carts.get(*i).is_some_and(|c| c.stem == stem);
        Some(self.index).filter(named).or_else(|| (0..self.carts.len()).find(named))
    }

    pub fn find(&self, stem: &str) -> Option<(&Cart, Option<TexId>)> {
        let i = self.position(stem)?;
        Some((&self.carts[i], self.face(i)))
    }

    /// The mould of the picture this game shows.
    pub fn mould_of(&self, stem: &str) -> Option<HomeMould> {
        self.mould(self.position(stem)?)
    }

    pub fn left(&mut self) {
        self.step(-1);
    }

    pub fn right(&mut self) {
        self.step(1);
    }

    pub fn jump_next_letter(&mut self) {
        self.jump(1);
    }

    pub fn jump_prev_letter(&mut self) {
        self.jump(-1);
    }

    /// What the jumps go by: the letter, none for the games that were played.
    fn letter(&self, i: usize) -> Option<char> {
        (i >= self.played).then(|| slot_store::initial(&self.carts[i].stem))
    }

    fn start_of_letter(&self, from: usize) -> usize {
        let n = self.carts.len();
        let letter = self.letter(from);
        let mut at = from;
        for _ in 0..n {
            let before = (at as i32 - 1).rem_euclid(n as i32) as usize;
            if self.letter(before) != letter {
                break;
            }
            at = before;
        }
        at
    }

    fn jump(&mut self, dir: i32) {
        let n = self.carts.len();
        if n < 2 {
            return;
        }
        let wrap = |i: i32| i.rem_euclid(n as i32) as usize;
        let here = self.letter(self.index);
        if (0..n).all(|i| self.letter(i) == here) {
            return;
        }
        let target = match dir > 0 {
            true => {
                let mut at = self.index;
                for _ in 0..n {
                    at = wrap(at as i32 + 1);
                    if self.letter(at) != here {
                        break;
                    }
                }
                at
            }
            false => {
                let start = self.start_of_letter(self.index);
                match start == self.index {
                    true => self.start_of_letter(wrap(start as i32 - 1)),
                    false => start,
                }
            }
        };
        let ahead = (target as i32 - self.index as i32).rem_euclid(n as i32);
        let delta = match dir > 0 {
            true => ahead,
            false => ahead - n as i32,
        };
        self.index = target;
        self.ride += delta as f32;
        let to = self.scroll_target();
        self.scroll = to - (to - self.scroll).clamp(-1.0, 1.0);
    }

    /// Scrolls to a game anywhere on the shelf, the short way round.
    pub fn glide_to(&mut self, to: usize) {
        let n = self.carts.len();
        if to >= n || to == self.index {
            return;
        }
        self.held = None;
        let ahead = (to as i32 - self.index as i32).rem_euclid(n as i32);
        self.ride += match ahead * 2 <= n as i32 {
            true => ahead,
            false => ahead - n as i32,
        } as f32;
        self.index = to;
        let at = self.scroll_target();
        self.scroll = at - (at - self.scroll).clamp(-GLIDE_SHOWN, GLIDE_SHOWN);
        self.glide = Some(to);
    }

    /// The cursor is on a game the row is still gliding to.
    pub fn gliding(&self) -> bool {
        self.glide == Some(self.index)
    }

    pub fn hold_left(&mut self, now: Millis) {
        self.hold(-1, now);
    }

    pub fn hold_right(&mut self, now: Millis) {
        self.hold(1, now);
    }

    fn hold(&mut self, by: i32, now: Millis) {
        self.step(by);
        self.held = Some((by, now + REPEAT_DELAY_MS, 0));
    }

    pub fn release_left(&mut self) {
        self.release(-1);
    }

    pub fn release_right(&mut self) {
        self.release(1);
    }

    fn release(&mut self, by: i32) {
        if matches!(self.held, Some((held, _, _)) if held == by) {
            self.held = None;
        }
    }

    pub fn release_hold(&mut self) {
        self.held = None;
    }

    pub fn tick(&mut self, now: Millis) {
        let Some((by, due, fired)) = self.held else {
            return;
        };
        if now < due {
            return;
        }
        self.step(by);
        self.held = Some((by, now + repeat_gap(fired), fired + 1));
    }

    fn step(&mut self, by: i32) {
        let n = self.carts.len();
        if n < 2 {
            return;
        }
        self.index = (self.index as i32 + by).rem_euclid(n as i32) as usize;
        self.ride += by as f32;
    }

    pub fn scroll_target(&self) -> f32 {
        let n = self.carts.len();
        if n == 0 {
            return 0.0;
        }
        let from = self.ride;
        let n = n as f32;
        from + (self.index as f32 - from + n / 2.0).rem_euclid(n) - n / 2.0 - self.lead
    }

    fn placed(&self) -> f32 {
        self.scroll_target() + self.lead
    }

    /// How far the row still is from its place, in games.
    pub fn drift(&self) -> f32 {
        self.scroll - self.placed()
    }

    pub fn set_lead(&mut self, lead: f32) {
        self.lead = lead;
    }

    pub fn cart_at_offset(&self, off: i32) -> Option<usize> {
        let n = self.carts.len() as i32;
        if n == 0 {
            return None;
        }
        if n == 1 {
            return (off == 0).then_some(self.index);
        }
        Some((self.index as i32 + off).rem_euclid(n) as usize)
    }

    pub fn selected_shell(&self) -> Option<GbShell> {
        self.shell(self.index)
    }

    pub fn selected_at(&self, canvas: Canvas) -> (f32, f32) {
        let (w, _) = self.slot_width(0);
        let scale = shrink(self.placed() - self.scroll);
        (self.centre(canvas, 0) - w * scale / 2.0, scale)
    }

    fn slot_width(&self, slot: i32) -> (f32, bool) {
        match self.cart_at_offset(slot).map(|i| self.carts[i].platform) {
            Some(Platform::Gba | Platform::Gbav) | None => (CART_W as f32, true),
            Some(p) => (cart_box(p).0 as f32, false),
        }
    }

    fn pitch(&self, a: i32, u: f32) -> f32 {
        let ((wa, gba_a), (wb, gba_b)) = (self.slot_width(a), self.slot_width(a + 1));
        let (sa, sb) = (shrink(a as f32 - u), shrink((a + 1) as f32 - u));
        let gap_of = if gba_a || gba_b { CART_W as f32 } else { wa };
        wa * sa / 2.0 + gap_of * (1.0 - (sa + sb) / 2.0) + wb * sb / 2.0
    }

    fn centre(&self, canvas: Canvas, slot: i32) -> f32 {
        let u = self.scroll - self.placed();
        let a = u.floor() as i32;
        let mut c = canvas.w / 2.0 - (u - a as f32) * self.pitch(a, u);
        if slot >= a {
            for s in a..slot {
                c += self.pitch(s, u);
            }
        } else {
            for s in (slot..a).rev() {
                c -= self.pitch(s, u);
            }
        }
        c
    }

    pub fn update(&mut self, dt: f32) {
        let target = self.scroll_target();
        let (off, vel) = spring(self.scroll - target, self.vel, dt);
        (self.scroll, self.vel) = (target + off, vel);
        if (self.scroll - target).abs() < ARRIVED {
            self.glide = None;
        }
        self.rested = if self.drift().abs() < 0.3 { self.rested + dt } else { 0.0 };
    }

    pub fn draw(
        &self,
        canvas: Canvas,
        shake: f32,
        slot: Option<(TexId, TexId)>,
        out: &mut Vec<Draw>,
    ) {
        self.draw_row(canvas, None, shake, 0.0, 1.0, out);
        draw_empty_slot(canvas, slot, out);
    }

    fn layers(&self, i: usize, rect: [f32; 4], alpha: f32, out: &mut Vec<Draw>) {
        let [x, y, w, h] = rect;
        if self.clear(i) && self.face(i).is_some() {
            let board = match self.shell(i) {
                None => self.backing,
                Some(GbShell::Notched) => self.gb_backing,
                Some(GbShell::Rounded) => self.gbc_backing,
            };
            let gba = self.shell(i).is_none();
            // A GBA cart's board and back shell fill the cart's box, exactly where the
            // picker lifts them from; a Game Boy pak's backing fills its box.
            let Placed {
                x: bx,
                y: by,
                w: bw,
                h: bh,
            } = if gba {
                board_in(Placed { x, y, w, h })
            } else {
                Placed { x, y, w, h }
            };
            // Back plastic, then the board, then the front shell.
            if let Some(tex) = self.interiors.get(i).copied().flatten() {
                out.push(Draw::Tex {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    tex,
                    alpha,
                });
            }
            if let Some(tex) = board {
                out.push(Draw::Tex {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    tex,
                    alpha,
                });
            }
        }
        if let Some(shadow) = self.case_shadow.filter(|_| in_case(self.carts[i].platform) && self.face(i).is_some()) {
            out.push(case_shade(shadow, rect, alpha));
        }
        out.push(match self.face(i) {
            Some(tex) => Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha,
            },
            None => {
                let c = label_colour(&label_text(&self.carts[i]));
                Draw::Rect {
                    x,
                    y,
                    w,
                    h,
                    colour: [
                        c[0] as f32 / 255.0,
                        c[1] as f32 / 255.0,
                        c[2] as f32 / 255.0,
                        alpha,
                    ],
                }
            }
        });
    }

    pub fn draw_cart_at(&self, i: usize, rect: [f32; 4], out: &mut Vec<Draw>) {
        self.layers(i, rect, 1.0, out);
    }

    pub fn draw_row_turned(
        &self,
        canvas: Canvas,
        hidden: Option<&str>,
        dim: f32,
        turn: &dyn Fn(usize) -> f32,
        shift: &dyn Fn(usize) -> (f32, f32, f32),
        out: &mut Vec<Draw>,
    ) {
        self.row(canvas, hidden, 0.0, 0.0, 0.0, dim, turn, shift, out);
    }

    pub fn draw_row_parted(
        &self,
        canvas: Canvas,
        hidden: Option<&str>,
        part: f32,
        out: &mut Vec<Draw>,
    ) {
        let spread = part.clamp(0.0, 1.0) * canvas.w;
        let still = (0.0, 0.0, 1.0);
        self.row(
            canvas,
            hidden,
            0.0,
            0.0,
            spread,
            1.0,
            &|_| 0.0,
            &|_| still,
            out,
        );
    }

    pub fn draw_row(
        &self,
        canvas: Canvas,
        hidden: Option<&str>,
        shake: f32,
        recede: f32,
        dim: f32,
        out: &mut Vec<Draw>,
    ) {
        self.row(
            canvas,
            hidden,
            shake,
            recede,
            0.0,
            dim,
            &|_| 0.0,
            &|_| (0.0, 0.0, 1.0),
            out,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        canvas: Canvas,
        hidden: Option<&str>,
        shake: f32,
        recede: f32,
        spread: f32,
        dim: f32,
        turn: &dyn Fn(usize) -> f32,
        shift: &dyn Fn(usize) -> (f32, f32, f32),
        out: &mut Vec<Draw>,
    ) {
        let recede = recede.clamp(0.0, 1.0);
        let dim = dim.clamp(0.0, 1.0);
        let target = self.placed();
        // An empty shelf has no front cart to ask about.
        let front = !self.carts.is_empty() && shift(self.index) != (0.0, 0.0, 1.0);
        let order = (-SLOTS..=SLOTS)
            .filter(|&s| !front || s != 0)
            .chain(front.then_some(0));
        for slot in order {
            let Some(i) = self.cart_at_offset(slot) else {
                continue;
            };
            let cart = &self.carts[i];
            if hidden == Some(cart.stem.as_str()) {
                continue;
            }
            let (dx, dy, grow) = shift(i);
            let offset = target + slot as f32 + dx - self.scroll;
            let t = offset.abs().min(1.0);
            let scale = shrink(offset) * grow;
            let mut alpha = (1.0 + (SIDE_ALPHA - 1.0) * t) * (1.0 - recede);
            let (cw, ch) = cart_box(cart.platform);
            let (w, h) = (cw as f32 * scale, ch as f32 * scale);
            let away = offset.signum() * (1.0 + offset.abs());
            let u = self.scroll - self.placed();
            let step = match dx < 0.0 {
                true => self.pitch(slot - 1, u),
                false => self.pitch(slot, u),
            };
            let x = self.centre(canvas, slot) + dx * step - w / 2.0
                + away * PART * recede
                + slot.signum() as f32 * spread;
            alpha *= edge_fade(canvas, x, w);
            if x + w <= 0.0 || x >= canvas.w || alpha <= 0.0 {
                continue;
            }
            let x = x + shake;
            let y = foot_y(canvas, ch as f32) - h + dy;
            let start = out.len();
            let deg = turn(i);
            let centre = [x + w / 2.0, y + h / 2.0];
            if let Some(tex) = self.wrapped(i) {
                let (bw, bh) = box_size(cart.platform);
                let (bw, bh) = (bw as f32 * scale, bh as f32 * scale);
                out.push(Draw::Tex {
                    x: x + (w - bw) / 2.0,
                    y: y + h - bh,
                    w: bw,
                    h: bh,
                    tex,
                    alpha: alpha * dim,
                });
                turn_about(&mut out[start..], centre, deg);
                continue;
            }
            if alpha < 1.0 && !is_ds(cart.platform) && !cart.platform.is_console() {
                let backing = match self.shell(i) {
                    None => self.shadow,
                    Some(GbShell::Notched) => self.gb_shadow,
                    Some(GbShell::Rounded) => self.gbc_shadow,
                };
                if let Some(tex) = backing {
                    out.push(Draw::Tex {
                        x,
                        y,
                        w,
                        h,
                        tex,
                        alpha: recede_alpha(alpha),
                    });
                }
            }
            self.layers(i, [x, y, w, h], alpha * dim, out);
            // A home console's cart stands at the foot of its face, under the transparent
            // rows a taller mould of the same console would fill.
            let mould = self.mould(i);
            if let (Some(true), Some((tex, sw, sh))) = (self.hearted.get(i), self.heart) {
                out.push(Draw::Tex {
                    x: (x - sw * CHECK_OVERHANG.0).round(),
                    y: (y + mould.map_or(0.0, |m| m.top_share()) * h - sh * CHECK_OVERHANG.1)
                        .round(),
                    w: sw,
                    h: sh,
                    tex,
                    alpha: alpha * dim,
                });
            }
            // A finished game wears a check stamped on its top-right corner, whatever its
            // shape: a favorite has its heart on the other one.
            if let (Some(true), Some((tex, sw, sh))) = (self.finished.get(i), self.check) {
                out.push(Draw::Tex {
                    x: (x + w - sw * (1.0 - CHECK_OVERHANG.0)).round(),
                    y: (y + mould.map_or(0.0, |m| m.top_share()) * h - sh * CHECK_OVERHANG.1)
                        .round(),
                    w: sw,
                    h: sh,
                    tex,
                    alpha: alpha * dim,
                });
            }
            turn_about(&mut out[start..], centre, deg);
        }
    }
}

pub fn turned(rect: [f32; 4], centre: [f32; 2], deg: f32) -> [[f32; 2]; 4] {
    let [x, y, w, h] = rect;
    let (sin, cos) = deg.to_radians().sin_cos();
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|[px, py]| {
        let (dx, dy) = (px - centre[0], py - centre[1]);
        [
            centre[0] + dx * cos - dy * sin,
            centre[1] + dx * sin + dy * cos,
        ]
    })
}

pub fn turn_about(draws: &mut [Draw], centre: [f32; 2], deg: f32) {
    if deg == 0.0 {
        return;
    }
    for draw in draws {
        *draw = match *draw {
            Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha,
            } => Draw::Quad {
                corners: turned([x, y, w, h], centre, deg),
                tex,
                uv: [0.0, 0.0, 1.0, 1.0],
                alpha,
            },
            Draw::Part {
                x,
                y,
                w,
                h,
                tex,
                alpha,
                uv,
            } => Draw::Quad {
                corners: turned([x, y, w, h], centre, deg),
                tex,
                uv,
                alpha,
            },
            other => other,
        };
    }
}

fn shrink(offset: f32) -> f32 {
    1.0 + (SIDE_SCALE - 1.0) * offset.abs().min(1.0)
}

fn recede_alpha(face_alpha: f32) -> f32 {
    (face_alpha / SIDE_ALPHA).clamp(0.0, 1.0)
}

fn is_ds(platform: slot_store::Platform) -> bool {
    #[cfg(feature = "nds")]
    {
        platform == slot_store::Platform::Nds
    }
    #[cfg(not(feature = "nds"))]
    {
        let _ = platform;
        false
    }
}
